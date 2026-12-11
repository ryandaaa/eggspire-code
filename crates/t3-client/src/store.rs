use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use t3_proto::{
    AcpRegistryAgent, ProjectShell, ServerConfigSnapshot, ShellSnapshot, SubagentSummary,
    ThreadDetailState, ThreadShell, WorkStatusGroup,
};

/// Client-side cache of the server's shell and thread streams.
/// UI-agnostic so the CLI and the GPUI app share the same logic.
/// `version()` goes up on every change, so a UI can repaint only when something moved.
#[derive(Clone, Default)]
pub struct ClientStateStore {
    inner: Arc<RwLock<StoreInner>>,
    version: Arc<AtomicU64>,
}

#[derive(Default, Clone)]
struct StoreInner {
    config: ServerConfigSnapshot,
    projects: Vec<ProjectShell>,
    /// Active thread rows, as raw JSON so `thread.patched` can merge fields we don't model.
    threads_raw: Vec<(String, Value)>,
    threads: Vec<ThreadShell>,
    archived: Vec<ThreadShell>,
    details: HashMap<String, ThreadDetailState>,
    acp_agents: Vec<AcpRegistryAgent>,
    shell_sequence: u64,
    shell_synced: bool,
    needs_resubscribe: bool,
}

/// What the caller should do after a thread stream frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadFrameOutcome {
    /// Applied in place.
    Applied,
    /// The event changes runs, requests or checkpoints: reload `getThreadProjection`.
    NeedsProjection,
    /// Nothing to do.
    Ignored,
}

impl ClientStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    fn bump(&self) {
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Drops everything (used when switching from preview data or to another server).
    pub fn reset(&self) {
        *self.inner.write().unwrap() = StoreInner::default();
        self.bump();
    }

    /// Ids of active threads that currently wait for an approval.
    pub fn threads_waiting_for_approval(&self) -> Vec<(String, String)> {
        let g = self.inner.read().unwrap();
        g.threads
            .iter()
            .filter(|t| t.has_pending_approval())
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect()
    }

    pub fn set_config(&self, config: ServerConfigSnapshot) {
        self.inner.write().unwrap().config = config;
        self.bump();
    }

    pub fn config(&self) -> ServerConfigSnapshot {
        self.inner.read().unwrap().config.clone()
    }

    pub fn set_acp_agents(&self, agents: Vec<AcpRegistryAgent>) {
        self.inner.write().unwrap().acp_agents = agents;
        self.bump();
    }

    pub fn acp_agents(&self) -> Vec<AcpRegistryAgent> {
        self.inner.read().unwrap().acp_agents.clone()
    }

    /// True once the shell stream sent its first snapshot.
    pub fn shell_synced(&self) -> bool {
        self.inner.read().unwrap().shell_synced
    }

    /// The server asked for a fresh snapshot (`snapshot-required`); resubscribe.
    pub fn take_needs_resubscribe(&self) -> bool {
        std::mem::take(&mut self.inner.write().unwrap().needs_resubscribe)
    }

    /// Apply one `orchestration.subscribeShell` item.
    pub fn apply_shell_frame(&self, frame: &Value) {
        let kind = frame.get("kind").and_then(Value::as_str).unwrap_or("");
        {
            let mut g = self.inner.write().unwrap();
            if let Some(seq) = frame.get("sequence").and_then(Value::as_u64) {
                g.shell_sequence = g.shell_sequence.max(seq);
            }
            match kind {
                "snapshot" => {
                    let Some(snap) = frame.get("snapshot") else { return };
                    let parsed = match serde_json::from_value::<ShellSnapshot>(snap.clone()) {
                        Ok(p) => p,
                        Err(err) => {
                            tracing::warn!("shell snapshot did not decode: {err}");
                            return;
                        }
                    };
                    // A snapshot that carries `resolvedRepositoryIdentityRoots` refreshes project
                    // identity only; its thread lists are empty and must not wipe ours.
                    let enrichment = frame.get("resolvedRepositoryIdentityRoots").is_some()
                        && parsed.threads.is_empty()
                        && parsed.archived_threads.is_empty();
                    g.projects = parsed.projects;
                    if !enrichment {
                        let raws: Vec<(String, Value)> = snap
                            .get("threads")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(|t| Some((t.get("id")?.as_str()?.to_string(), t.clone())))
                                    .collect()
                            })
                            .unwrap_or_default();
                        g.threads_raw = raws;
                        g.threads = parsed.threads;
                        g.archived = parsed.archived_threads;
                        let inner = &mut *g;
                        for t in inner.threads.iter_mut() {
                            if let Some(d) = inner.details.get(&t.id) {
                                t.changed_files_count = d.changed_files.len();
                            }
                        }
                        g.shell_sequence = parsed.snapshot_sequence;
                        g.shell_synced = true;
                    }
                }
                "thread.updated" => {
                    let Some(raw) = frame.get("thread") else { return };
                    let Ok(thread) = serde_json::from_value::<ThreadShell>(raw.clone()) else { return };
                    let archive = frame.get("location").and_then(Value::as_str) == Some("archive");
                    upsert_thread(&mut g, thread, raw.clone(), archive);
                }
                "thread.patched" => {
                    let Some(id) = frame.get("threadId").and_then(Value::as_str) else { return };
                    let Some(patch) = frame.get("patch").and_then(Value::as_object) else { return };
                    let archive = frame.get("location").and_then(Value::as_str) == Some("archive");
                    let mut raw = g
                        .threads_raw
                        .iter()
                        .find(|(tid, _)| tid == id)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_else(|| serde_json::json!({ "id": id }));
                    if let Some(obj) = raw.as_object_mut() {
                        for (k, v) in patch {
                            obj.insert(k.clone(), v.clone());
                        }
                    }
                    if let Ok(thread) = serde_json::from_value::<ThreadShell>(raw.clone()) {
                        upsert_thread(&mut g, thread, raw, archive);
                    }
                }
                "thread.removed" => {
                    let Some(id) = frame.get("threadId").and_then(Value::as_str) else { return };
                    g.threads.retain(|t| t.id != id);
                    g.threads_raw.retain(|(t, _)| t != id);
                    g.archived.retain(|t| t.id != id);
                }
                "project.updated" => {
                    let Some(p) = frame.get("project") else { return };
                    let Ok(project) = serde_json::from_value::<ProjectShell>(p.clone()) else { return };
                    upsert_project_in(&mut g.projects, project);
                }
                "project.removed" => {
                    let Some(id) = frame.get("projectId").and_then(Value::as_str) else { return };
                    g.projects.retain(|p| p.id != id);
                }
                "synchronized" => g.shell_synced = true,
                "snapshot-required" => g.needs_resubscribe = true,
                _ => return,
            }
        }
        self.bump();
    }

    /// Apply one `orchestration.subscribeThread` item for `thread_id`.
    pub fn apply_thread_frame(&self, thread_id: &str, frame: &Value) -> ThreadFrameOutcome {
        match frame.get("kind").and_then(Value::as_str) {
            Some("snapshot") => {
                if let Some(projection) = frame.get("projection") {
                    self.set_thread_projection(projection);
                    ThreadFrameOutcome::Applied
                } else {
                    ThreadFrameOutcome::NeedsProjection
                }
            }
            Some("event") => {
                let event = frame.get("event").unwrap_or(&Value::Null);
                let ty = event.get("type").and_then(Value::as_str).unwrap_or("");
                match ty {
                    "turn-item.updated" => {
                        let item = event.get("payload").unwrap_or(&Value::Null);
                        let item = item.get("item").unwrap_or(item);
                        let applied = {
                            let mut g = self.inner.write().unwrap();
                            match g.details.get_mut(thread_id) {
                                Some(d) if d.loaded => d.apply_turn_item(item),
                                _ => false,
                            }
                        };
                        if applied {
                            self.bump();
                        }
                        // Approval items and file changes come with request/checkpoint state too.
                        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
                        if applied && !matches!(kind, "approval_request" | "file_change" | "checkpoint") {
                            ThreadFrameOutcome::Applied
                        } else {
                            ThreadFrameOutcome::NeedsProjection
                        }
                    }
                    "" => ThreadFrameOutcome::Ignored,
                    t if t.starts_with("provider-") || t == "thread.visit-recorded" => {
                        ThreadFrameOutcome::Ignored
                    }
                    _ => ThreadFrameOutcome::NeedsProjection,
                }
            }
            _ => ThreadFrameOutcome::Ignored,
        }
    }

    /// Replace a thread's detail from `getThreadProjection` (or a stream snapshot).
    /// Keeps the loaded diff when the latest checkpoint did not move.
    pub fn set_thread_projection(&self, projection: &Value) {
        let id = projection
            .pointer("/thread/id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            return;
        }
        {
            let mut g = self.inner.write().unwrap();
            let shell = g.threads.iter().chain(g.archived.iter()).find(|t| t.id == id).cloned();
            let mut detail = ThreadDetailState::from_projection(projection, shell);
            if let Some(old) = g.details.get(&id) {
                if old.latest_turn_count == detail.latest_turn_count && !old.diffs.is_empty() {
                    detail.diffs = old.diffs.clone();
                    detail.diff_summary = old.diff_summary.clone();
                }
            }
            let count = detail.changed_files.len();
            if let Some(t) = g.threads.iter_mut().find(|t| t.id == id) {
                t.changed_files_count = count;
            }
            g.details.insert(id, detail);
        }
        self.bump();
    }

    pub fn set_thread_diff_from_unified(&self, thread_id: &str, raw_diff: &str) {
        {
            let mut g = self.inner.write().unwrap();
            let entry = g.details.entry(thread_id.to_string()).or_default();
            entry.set_unified_diff(raw_diff);
        }
        self.bump();
    }

    pub fn clear_thread_diff(&self, thread_id: &str) {
        {
            let mut g = self.inner.write().unwrap();
            if let Some(d) = g.details.get_mut(thread_id) {
                d.diffs.clear();
                d.diff_summary = Some("Belum ada perubahan".to_string());
            }
        }
        self.bump();
    }

    pub fn shell_snapshot(&self) -> ShellSnapshot {
        let g = self.inner.read().unwrap();
        ShellSnapshot {
            schema_version: 2,
            snapshot_sequence: g.shell_sequence,
            projects: g.projects.clone(),
            threads: g.threads.clone(),
            archived_threads: g.archived.clone(),
        }
    }

    pub fn projects(&self) -> Vec<ProjectShell> {
        self.inner.read().unwrap().projects.clone()
    }

    pub fn threads(&self) -> Vec<ThreadShell> {
        self.inner.read().unwrap().threads.clone()
    }

    pub fn thread_shell(&self, thread_id: &str) -> Option<ThreadShell> {
        let g = self.inner.read().unwrap();
        g.threads.iter().chain(g.archived.iter()).find(|t| t.id == thread_id).cloned()
    }

    /// Live (not archived) threads in one work group, newest first.
    pub fn threads_by_group(&self, group: WorkStatusGroup) -> Vec<ThreadShell> {
        let mut rows: Vec<ThreadShell> = self
            .inner
            .read()
            .unwrap()
            .threads
            .iter()
            .filter(|t| !t.is_archived() && t.work_group() == group)
            .cloned()
            .collect();
        rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        rows
    }

    /// Thread detail with the newest shell row folded in.
    pub fn thread_detail(&self, thread_id: &str) -> Option<ThreadDetailState> {
        let g = self.inner.read().unwrap();
        let shell = g.threads.iter().chain(g.archived.iter()).find(|t| t.id == thread_id).cloned();
        match (g.details.get(thread_id).cloned(), shell) {
            (Some(mut d), Some(mut s)) => {
                s.changed_files_count = d.changed_files.len();
                d.shell = s;
                Some(d)
            }
            (Some(d), None) => Some(d),
            (None, Some(s)) => Some(ThreadDetailState { shell: s, ..Default::default() }),
            (None, None) => None,
        }
    }

    /// Local write used by demo mode and tests.
    pub fn upsert_thread_detail(&self, detail: ThreadDetailState) {
        {
            let mut g = self.inner.write().unwrap();
            let id = detail.shell.id.clone();
            let raw = serde_json::to_value(&detail.shell).unwrap_or(Value::Null);
            let archived = detail.shell.is_archived();
            upsert_thread(&mut g, detail.shell.clone(), raw, archived);
            g.details.insert(id, detail);
        }
        self.bump();
    }

    pub fn upsert_project(&self, project: ProjectShell) {
        upsert_project_in(&mut self.inner.write().unwrap().projects, project);
        self.bump();
    }

    pub fn set_subagents(&self, thread_id: &str, subagents: Vec<SubagentSummary>) {
        if let Some(entry) = self.inner.write().unwrap().details.get_mut(thread_id) {
            entry.subagents = subagents;
        }
        self.bump();
    }
}

fn upsert_project_in(projects: &mut Vec<ProjectShell>, project: ProjectShell) {
    if let Some(existing) = projects.iter_mut().find(|p| p.id == project.id) {
        *existing = project;
    } else {
        projects.push(project);
    }
}

fn upsert_thread(g: &mut StoreInner, mut thread: ThreadShell, raw: Value, archive: bool) {
    let id = thread.id.clone();
    if let Some(d) = g.details.get(&id) {
        thread.changed_files_count = d.changed_files.len();
    }
    g.threads.retain(|t| t.id != id);
    g.archived.retain(|t| t.id != id);
    g.threads_raw.retain(|(t, _)| *t != id);
    if archive {
        g.archived.push(thread);
    } else {
        g.threads.push(thread);
        g.threads_raw.push((id, raw));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, status: &str) -> Value {
        json!({"id": id, "projectId": "p", "title": id, "status": status,
               "modelSelection": {"instanceId": "kiro", "model": "default"},
               "updatedAt": "2026-12-11T10:00:00Z"})
    }

    #[test]
    fn shell_stream_snapshot_patch_and_enrichment() {
        let store = ClientStateStore::new();
        let v0 = store.version();
        store.apply_shell_frame(&json!({"kind": "snapshot", "snapshot": {
            "schemaVersion": 2, "snapshotSequence": 3,
            "projects": [{"id": "p", "title": "Repo", "workspaceRoot": "/r"}],
            "threads": [row("a", "running"), row("b", "completed")], "archivedThreads": []}}));
        assert!(store.version() > v0);
        assert!(store.shell_synced());
        assert_eq!(store.threads_by_group(WorkStatusGroup::Running).len(), 1);
        assert_eq!(store.threads_by_group(WorkStatusGroup::ReadyToReview).len(), 1);

        // A patch merges fields into the raw row.
        store.apply_shell_frame(&json!({"kind": "thread.patched", "sequence": 4, "location": "active",
            "threadId": "a", "patch": {"pendingRuntimeRequest": {"id": "r1", "kind": "file-change"}}}));
        let a = store.thread_shell("a").unwrap();
        assert!(a.has_pending_approval());
        assert_eq!(a.title, "a");
        assert_eq!(store.threads_by_group(WorkStatusGroup::NeedsYou).len(), 1);

        // Enrichment snapshot keeps threads.
        store.apply_shell_frame(&json!({"kind": "snapshot", "resolvedRepositoryIdentityRoots": ["/r"],
            "snapshot": {"schemaVersion": 2, "snapshotSequence": 4,
            "projects": [{"id": "p", "title": "Repo 2", "workspaceRoot": "/r"}],
            "threads": [], "archivedThreads": []}}));
        assert_eq!(store.threads().len(), 2);
        assert_eq!(store.projects()[0].title, "Repo 2");

        // Archive moves the row out of the work list.
        store.apply_shell_frame(&json!({"kind": "thread.updated", "sequence": 5, "location": "archive",
            "thread": row("b", "completed")}));
        assert_eq!(store.threads().len(), 1);
        store.apply_shell_frame(&json!({"kind": "thread.removed", "sequence": 6, "location": "active", "threadId": "a"}));
        assert!(store.threads().is_empty());

        store.apply_shell_frame(&json!({"kind": "snapshot-required"}));
        assert!(store.take_needs_resubscribe());
        assert!(!store.take_needs_resubscribe());
    }

    #[test]
    fn thread_events_upsert_messages_or_ask_for_projection() {
        let store = ClientStateStore::new();
        let projection = json!({
            "thread": row("t", "running"), "runs": [{"id": "run1", "status": "running", "ordinal": 1}],
            "runtimeRequests": [], "checkpointScopes": [], "checkpoints": [],
            "visibleTurnItems": [{"position": 0, "item": {"id": "i1", "type": "user_message", "text": "halo"}}]
        });
        assert_eq!(
            store.apply_thread_frame("t", &json!({"kind": "snapshot", "snapshotSequence": 1, "projection": projection})),
            ThreadFrameOutcome::Applied
        );
        let out = store.apply_thread_frame("t", &json!({"kind": "event", "sequence": 2, "event": {
            "type": "turn-item.updated", "payload": {"id": "i2", "type": "assistant_message", "text": "Siap", "status": "running"}}}));
        assert_eq!(out, ThreadFrameOutcome::Applied);
        let d = store.thread_detail("t").unwrap();
        assert_eq!(d.messages.len(), 2);
        assert!(d.messages[1].streaming);
        let out = store.apply_thread_frame("t", &json!({"kind": "event", "sequence": 3, "event": {
            "type": "runtime-request.updated", "payload": {}}}));
        assert_eq!(out, ThreadFrameOutcome::NeedsProjection);
    }
}
