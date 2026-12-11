use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

/// `GET /.well-known/t3/environment`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDescriptor {
    pub environment_id: String,
    pub label: String,
    pub server_version: String,
    pub orchestration_protocol_version: u32,
    #[serde(default)]
    pub database_migration: Option<u32>,
    #[serde(default)]
    pub capabilities: Value,
}

/// `POST /api/auth/websocket-ticket/rpc`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSocketTicketResult {
    pub ticket: String,
    pub expires_at: String,
}

/// `POST /oauth/token` response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessTokenResult {
    pub access_token: String,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scope: Option<String>,
}

/// `server.probe`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerProbeResult {
    pub server_time: String,
}

/// Provider entry returned by `server.getConfig`
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerProvider {
    pub instance_id: String,
    pub driver: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub auth: ProviderAuthStatus,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAuthStatus {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModel {
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfigSnapshot {
    #[serde(default)]
    pub environment: Option<EnvironmentDescriptor>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub providers: Vec<ServerProvider>,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub server_time: Option<String>,
}

/// Project shell entry in `orchestration.subscribeShell`
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectShell {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub workspace_root: String,
    #[serde(default)]
    pub default_model_selection: Option<ModelSelection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelSelection {
    #[serde(default, alias = "instanceId")]
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_instance_id: Option<String>,
}

/// Status grouping matching the Eggspire Code Main ("Daftar kerja") mockup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkStatusGroup {
    /// "Perlu kamu" — pending approval or error
    NeedsYou,
    /// "Siap direview" — finished turn with changes waiting for review
    ReadyToReview,
    /// "Sedang berjalan" — active running turn
    Running,
    /// "Sudah selesai hari ini" — settled / idle without pending action
    Done,
}

impl WorkStatusGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Perlu kamu",
            Self::ReadyToReview => "Siap direview",
            Self::Running => "Sedang berjalan",
            Self::Done => "Sudah selesai hari ini",
        }
    }
}

/// Thread summary entry in `orchestration.subscribeShell`
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThreadShell {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub model_selection: ModelSelection,
    #[serde(default)]
    pub runtime_mode: String,
    #[serde(default)]
    pub interaction_mode: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub active_run_id: Option<String>,
    #[serde(default)]
    pub has_pending_approval: bool,
    #[serde(default)]
    pub has_error: bool,
    #[serde(default)]
    pub last_activity_summary: Option<String>,
    #[serde(default)]
    pub changed_files_count: usize,
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub updated_at: Option<String>,
}

impl ThreadShell {
    pub fn work_group(&self) -> WorkStatusGroup {
        if self.has_pending_approval || self.has_error {
            WorkStatusGroup::NeedsYou
        } else if self.active_run_id.is_some()
            || matches!(self.status.as_deref(), Some("running" | "in_progress" | "starting"))
        {
            WorkStatusGroup::Running
        } else if !self.settled && self.changed_files_count > 0 {
            WorkStatusGroup::ReadyToReview
        } else if matches!(self.status.as_deref(), Some("ready" | "needs_review")) {
            WorkStatusGroup::ReadyToReview
        } else {
            WorkStatusGroup::Done
        }
    }

    pub fn model_display_name(&self) -> String {
        if !self.model_selection.model.is_empty() {
            self.model_selection.model.clone()
        } else if !self.model_selection.provider.is_empty() {
            self.model_selection.provider.clone()
        } else {
            "Default".to_string()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShellSnapshot {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub snapshot_sequence: u64,
    #[serde(default)]
    pub projects: Vec<ProjectShell>,
    #[serde(default)]
    pub threads: Vec<ThreadShell>,
    #[serde(default)]
    pub archived_threads: Vec<ThreadShell>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
    Tool,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadMessage {
    pub id: String,
    pub role: MessageRole,
    pub text: String,
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default)]
    pub streaming: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingApproval {
    pub request_id: String,
    pub thread_id: String,
    pub title: String,
    pub command: String,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangedFileStat {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointEntry {
    pub checkpoint_id: String,
    pub scope_id: String,
    pub label: String,
    pub relative_time: String,
    #[serde(default)]
    pub turn_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub kind: DiffLineKind,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
    Hunk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubagentSummary {
    pub id: String,
    pub title: String,
    pub status: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThreadDetailState {
    pub shell: ThreadShell,
    pub messages: Vec<ThreadMessage>,
    pub pending_approval: Option<PendingApproval>,
    pub changed_files: Vec<ChangedFileStat>,
    pub checkpoints: Vec<CheckpointEntry>,
    pub diffs: Vec<FileDiff>,
    pub diff_summary: Option<String>,
    pub subagents: Vec<SubagentSummary>,
}

/// ACP Registry agent entry for the Providers screen.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AcpRegistryAgent {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub enabled: bool,
}

/// Usage summary for Settings / Usage view.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    #[serde(default)]
    pub total_input_tokens: u64,
    #[serde(default)]
    pub total_output_tokens: u64,
    #[serde(default)]
    pub total_cost_usd: f64,
    #[serde(default)]
    pub raw: Value,
}

/// Storage cleanup report for Settings / Maintenance view.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StorageCleanupReport {
    #[serde(default)]
    pub reclaimable_bytes: u64,
    #[serde(default)]
    pub database_bytes: u64,
    #[serde(default)]
    pub raw: Value,
}

/// Builder helpers for V2 orchestration commands (`orchestration.dispatchCommand`).
pub mod commands {
    use super::*;

    pub fn new_id() -> String {
        Uuid::new_v4().to_string()
    }

    pub fn thread_create(
        thread_id: &str,
        project_id: &str,
        title: &str,
        model_selection: &ModelSelection,
        runtime_mode: &str,
        interaction_mode: &str,
        branch: Option<&str>,
        worktree_path: Option<&str>,
    ) -> Value {
        json!({
            "type": "thread.create",
            "createdBy": "user",
            "creationSource": "web",
            "commandId": new_id(),
            "threadId": thread_id,
            "projectId": project_id,
            "title": title,
            "modelSelection": model_selection,
            "runtimeMode": runtime_mode,
            "interactionMode": interaction_mode,
            "branch": branch,
            "worktreePath": worktree_path,
        })
    }

    pub fn message_dispatch(
        thread_id: &str,
        message_id: &str,
        text: &str,
        attachments: Vec<Value>,
        dispatch_mode: &str,
    ) -> Value {
        json!({
            "type": "message.dispatch",
            "createdBy": "user",
            "creationSource": "web",
            "commandId": new_id(),
            "threadId": thread_id,
            "messageId": message_id,
            "text": text,
            "attachments": attachments,
            "dispatchMode": dispatch_mode,
        })
    }

    pub fn runtime_request_respond(
        thread_id: &str,
        request_id: &str,
        decision: &str,
    ) -> Value {
        json!({
            "type": "runtime-request.respond",
            "commandId": new_id(),
            "threadId": thread_id,
            "requestId": request_id,
            "response": {
                "kind": "approval",
                "decision": decision,
            },
        })
    }

    pub fn run_interrupt(thread_id: &str, run_id: &str) -> Value {
        json!({
            "type": "run.interrupt",
            "commandId": new_id(),
            "threadId": thread_id,
            "runId": run_id,
        })
    }

    pub fn thread_stop(thread_id: &str) -> Value {
        json!({
            "type": "thread.stop",
            "commandId": new_id(),
            "threadId": thread_id,
        })
    }

    pub fn checkpoint_rollback(
        thread_id: &str,
        scope_id: &str,
        checkpoint_id: &str,
    ) -> Value {
        json!({
            "type": "checkpoint.rollback",
            "commandId": new_id(),
            "threadId": thread_id,
            "scopeId": scope_id,
            "checkpointId": checkpoint_id,
        })
    }

    pub fn thread_fork(
        source_thread_id: &str,
        target_thread_id: &str,
        source_point: Value,
    ) -> Value {
        json!({
            "type": "thread.fork",
            "createdBy": "user",
            "creationSource": "web",
            "commandId": new_id(),
            "sourceThreadId": source_thread_id,
            "targetThreadId": target_thread_id,
            "sourcePoint": source_point,
        })
    }

    pub fn thread_archive(thread_id: &str) -> Value {
        json!({
            "type": "thread.archive",
            "commandId": new_id(),
            "threadId": thread_id,
        })
    }

    pub fn thread_delete(thread_id: &str) -> Value {
        json!({
            "type": "thread.delete",
            "commandId": new_id(),
            "threadId": thread_id,
        })
    }

    pub fn thread_runtime_mode_set(thread_id: &str, runtime_mode: &str) -> Value {
        json!({
            "type": "thread.runtime-mode.set",
            "commandId": new_id(),
            "threadId": thread_id,
            "runtimeMode": runtime_mode,
        })
    }

    pub fn provider_switch(thread_id: &str, model_selection: &ModelSelection) -> Value {
        json!({
            "type": "provider.switch",
            "commandId": new_id(),
            "threadId": thread_id,
            "modelSelection": model_selection,
        })
    }
}

/// Parse a unified diff string into structured `FileDiff` entries.
pub fn parse_unified_diff(raw: &str) -> Vec<FileDiff> {
    let mut files = Vec::new();
    let mut current: Option<FileDiff> = None;
    let mut old_line: u32 = 0;
    let mut new_line: u32 = 0;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(f) = current.take() {
                files.push(f);
            }
            let path = rest
                .split_whitespace()
                .nth(1)
                .unwrap_or(rest)
                .trim_start_matches("b/")
                .to_string();
            current = Some(FileDiff {
                path,
                additions: 0,
                deletions: 0,
                lines: Vec::new(),
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ b/") {
            if current.is_none() {
                current = Some(FileDiff {
                    path: rest.to_string(),
                    additions: 0,
                    deletions: 0,
                    lines: Vec::new(),
                });
            }
            continue;
        }
        if line.starts_with("--- ") || line.starts_with("index ") {
            continue;
        }
        let Some(file) = current.as_mut() else {
            continue;
        };
        if line.starts_with("@@ ") {
            // Parse @@ -a,b +c,d @@
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(o) = parts.get(1) {
                old_line = o
                    .trim_start_matches('-')
                    .split(',')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
            }
            if let Some(n) = parts.get(2) {
                new_line = n
                    .trim_start_matches('+')
                    .split(',')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
            }
            file.lines.push(DiffLine {
                old_line: None,
                new_line: None,
                kind: DiffLineKind::Hunk,
                content: line.to_string(),
            });
        } else if let Some(body) = line.strip_prefix('+') {
            file.additions += 1;
            file.lines.push(DiffLine {
                old_line: None,
                new_line: Some(new_line),
                kind: DiffLineKind::Added,
                content: body.to_string(),
            });
            new_line += 1;
        } else if let Some(body) = line.strip_prefix('-') {
            file.deletions += 1;
            file.lines.push(DiffLine {
                old_line: Some(old_line),
                new_line: None,
                kind: DiffLineKind::Removed,
                content: body.to_string(),
            });
            old_line += 1;
        } else {
            let body = line.strip_prefix(' ').unwrap_or(line);
            file.lines.push(DiffLine {
                old_line: Some(old_line),
                new_line: Some(new_line),
                kind: DiffLineKind::Context,
                content: body.to_string(),
            });
            old_line += 1;
            new_line += 1;
        }
    }

    if let Some(f) = current {
        files.push(f);
    }
    files
}
