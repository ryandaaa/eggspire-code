use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use t3_proto::{
    AcpRegistryAgent, ChangedFileStat, CheckpointEntry, FileDiff, MessageRole, PendingApproval,
    ProjectShell, ServerConfigSnapshot, ShellSnapshot, SubagentSummary, ThreadDetailState,
    ThreadMessage, ThreadShell, WorkStatusGroup, parse_unified_diff,
};

/// Client-side domain state cache projecting server shell & thread streams.
/// Kept completely UI-agnostic so both CLI and GPUI share the exact same logic.
#[derive(Clone, Default)]
pub struct ClientStateStore {
    inner: Arc<RwLock<StoreInner>>,
}

#[derive(Default, Clone)]
struct StoreInner {
    pub config: ServerConfigSnapshot,
    pub shell: ShellSnapshot,
    pub threads: HashMap<String, ThreadDetailState>,
    pub acp_agents: Vec<AcpRegistryAgent>,
}

impl ClientStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_config(&self, config: ServerConfigSnapshot) {
        self.inner.write().unwrap().config = config;
    }

    pub fn config(&self) -> ServerConfigSnapshot {
        self.inner.read().unwrap().config.clone()
    }

    pub fn set_acp_agents(&self, agents: Vec<AcpRegistryAgent>) {
        self.inner.write().unwrap().acp_agents = agents;
    }

    pub fn acp_agents(&self) -> Vec<AcpRegistryAgent> {
        self.inner.read().unwrap().acp_agents.clone()
    }

    pub fn apply_shell_frame(&self, frame: &Value) {
        let kind = frame.get("kind").and_then(Value::as_str).unwrap_or("");
        let mut guard = self.inner.write().unwrap();
        if kind == "snapshot" {
            if let Some(snap) = frame.get("snapshot") {
                match serde_json::from_value::<ShellSnapshot>(snap.clone()) {
                    Err(err) => {
                        tracing::warn!("ShellSnapshot parse failed: {err}");
                    }
                    Ok(parsed) => {
                    let threads_copy = parsed.threads.clone();
                    guard.shell = parsed;
                    for t in &threads_copy {
                        guard
                            .threads
                            .entry(t.id.clone())
                            .and_modify(|d| d.shell = t.clone())
                            .or_insert_with(|| ThreadDetailState {
                                shell: t.clone(),
                                ..Default::default()
                            });
                    }
                    }
                }
            }
        } else if let Some(thread_val) = frame.get("thread") {
            if let Ok(thread) = serde_json::from_value::<ThreadShell>(thread_val.clone()) {
                if let Some(existing) = guard.shell.threads.iter_mut().find(|t| t.id == thread.id) {
                    *existing = thread.clone();
                } else {
                    guard.shell.threads.push(thread.clone());
                }
                guard
                    .threads
                    .entry(thread.id.clone())
                    .and_modify(|d| d.shell = thread.clone())
                    .or_insert_with(|| ThreadDetailState {
                        shell: thread,
                        ..Default::default()
                    });
            }
        } else if let Some(project_val) = frame.get("project") {
            if let Ok(project) = serde_json::from_value::<ProjectShell>(project_val.clone()) {
                if let Some(existing) = guard.shell.projects.iter_mut().find(|p| p.id == project.id)
                {
                    *existing = project;
                } else {
                    guard.shell.projects.push(project);
                }
            }
        }
    }

    pub fn apply_thread_frame(&self, thread_id: &str, frame: &Value) {
        let mut guard = self.inner.write().unwrap();
        let entry = guard
            .threads
            .entry(thread_id.to_string())
            .or_insert_with(|| ThreadDetailState {
                shell: ThreadShell {
                    id: thread_id.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            });

        // Handle snapshot projection items
        if let Some(projection) = frame.get("projection").or_else(|| frame.get("snapshot")) {
            if let Some(items) = projection.get("items").and_then(Value::as_array) {
                entry.messages.clear();
                for item in items {
                    if let Some(msg) = extract_message_from_item(item) {
                        entry.messages.push(msg);
                    }
                }
            }
            if let Some(pending) = projection
                .get("pendingRequests")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
            {
                entry.pending_approval = Some(PendingApproval {
                    request_id: pending
                        .get("requestId")
                        .or_else(|| pending.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("req")
                        .to_string(),
                    thread_id: thread_id.to_string(),
                    title: pending
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("Izin diperlukan")
                        .to_string(),
                    command: pending
                        .get("command")
                        .or_else(|| pending.get("description"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    detail: pending
                        .get("detail")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                });
                entry.shell.has_pending_approval = true;
            }
            if let Some(cps) = projection.get("checkpoints").and_then(Value::as_array) {
                entry.checkpoints = cps
                    .iter()
                    .enumerate()
                    .map(|(idx, cp)| CheckpointEntry {
                        checkpoint_id: cp
                            .get("checkpointId")
                            .or_else(|| cp.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        scope_id: cp
                            .get("scopeId")
                            .and_then(Value::as_str)
                            .unwrap_or("thread")
                            .to_string(),
                        label: format!("Turn {}", idx + 1),
                        relative_time: cp
                            .get("createdAt")
                            .and_then(Value::as_str)
                            .unwrap_or("baru saja")
                            .to_string(),
                        turn_count: (idx + 1) as u32,
                    })
                    .collect();
            }
        }

        // Handle streaming text deltas
        if let Some(delta) = frame.get("delta").and_then(Value::as_str) {
            if let Some(last) = entry.messages.last_mut() {
                if last.role == MessageRole::Assistant && last.streaming {
                    last.text.push_str(delta);
                    return;
                }
            }
            entry.messages.push(ThreadMessage {
                id: t3_proto::commands::new_id(),
                role: MessageRole::Assistant,
                text: delta.to_string(),
                timestamp: None,
                streaming: true,
            });
        }
    }

    pub fn set_thread_diff_from_unified(&self, thread_id: &str, raw_diff: &str, summary: Option<String>) {
        let parsed: Vec<FileDiff> = parse_unified_diff(raw_diff);
        let stats: Vec<ChangedFileStat> = parsed
            .iter()
            .map(|f| ChangedFileStat {
                path: f.path.clone(),
                additions: f.additions,
                deletions: f.deletions,
            })
            .collect();
        let mut guard = self.inner.write().unwrap();
        let entry = guard.threads.entry(thread_id.to_string()).or_default();
        entry.changed_files = stats;
        entry.diffs = parsed;
        entry.diff_summary = summary;
        entry.shell.changed_files_count = entry.changed_files.len();
    }

    pub fn shell_snapshot(&self) -> ShellSnapshot {
        self.inner.read().unwrap().shell.clone()
    }

    pub fn projects(&self) -> Vec<ProjectShell> {
        self.inner.read().unwrap().shell.projects.clone()
    }

    pub fn threads(&self) -> Vec<ThreadShell> {
        self.inner.read().unwrap().shell.threads.clone()
    }

    pub fn threads_by_group(&self, group: WorkStatusGroup) -> Vec<ThreadShell> {
        self.inner
            .read()
            .unwrap()
            .shell
            .threads
            .iter()
            .filter(|t| !t.archived && t.work_group() == group)
            .cloned()
            .collect()
    }

    pub fn thread_detail(&self, thread_id: &str) -> Option<ThreadDetailState> {
        self.inner.read().unwrap().threads.get(thread_id).cloned()
    }

    pub fn upsert_thread_detail(&self, detail: ThreadDetailState) {
        let mut guard = self.inner.write().unwrap();
        let id = detail.shell.id.clone();
        if let Some(existing) = guard.shell.threads.iter_mut().find(|t| t.id == id) {
            *existing = detail.shell.clone();
        } else {
            guard.shell.threads.push(detail.shell.clone());
        }
        guard.threads.insert(id, detail);
    }

    pub fn upsert_project(&self, project: ProjectShell) {
        let mut guard = self.inner.write().unwrap();
        if let Some(existing) = guard.shell.projects.iter_mut().find(|p| p.id == project.id) {
            *existing = project;
        } else {
            guard.shell.projects.push(project);
        }
    }

    pub fn set_subagents(&self, thread_id: &str, subagents: Vec<SubagentSummary>) {
        let mut guard = self.inner.write().unwrap();
        if let Some(entry) = guard.threads.get_mut(thread_id) {
            entry.subagents = subagents;
        }
    }
}

fn extract_message_from_item(item: &Value) -> Option<ThreadMessage> {
    let id = item
        .get("id")
        .or_else(|| item.get("itemId"))
        .and_then(Value::as_str)
        .unwrap_or("msg")
        .to_string();
    let kind = item
        .get("kind")
        .or_else(|| item.get("type"))
        .or_else(|| item.get("role"))
        .and_then(Value::as_str)
        .unwrap_or("assistant");
    let role = match kind {
        "user" | "user_message" => MessageRole::User,
        "tool" | "tool_call" | "command" => MessageRole::Tool,
        "system" => MessageRole::System,
        _ => MessageRole::Assistant,
    };
    let text = item
        .get("text")
        .or_else(|| item.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if text.is_empty() {
        return None;
    }
    Some(ThreadMessage {
        id,
        role,
        text,
        timestamp: item
            .get("createdAt")
            .and_then(Value::as_str)
            .map(str::to_string),
        streaming: false,
    })
}
