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
    #[serde(default)]
    pub slash_commands: Vec<ProviderSlashCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderSlashCommand {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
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
    #[serde(default)]
    pub capabilities: Option<Value>,
}

/// One value of a model's reasoning-effort option.
#[derive(Debug, Clone, PartialEq)]
pub struct EffortChoice {
    pub id: String,
    pub label: String,
    pub is_default: bool,
}

/// A model's reasoning-effort option (`optionDescriptors` entry with id `effort`/`reasoningEffort`).
#[derive(Debug, Clone, PartialEq)]
pub struct EffortOption {
    pub option_id: String,
    pub choices: Vec<EffortChoice>,
}

impl ProviderModel {
    pub fn effort_option(&self) -> Option<EffortOption> {
        let descriptors = self.capabilities.as_ref()?.get("optionDescriptors")?.as_array()?;
        let d = descriptors.iter().find(|d| {
            matches!(d.get("id").and_then(Value::as_str), Some("effort" | "reasoningEffort"))
        })?;
        let choices: Vec<EffortChoice> = d
            .get("options")?
            .as_array()?
            .iter()
            .filter_map(|o| {
                let id = o.get("id")?.as_str()?.to_string();
                let label = o.get("label").and_then(Value::as_str).unwrap_or(&id).to_string();
                Some(EffortChoice {
                    id,
                    label,
                    is_default: o.get("isDefault").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect();
        (!choices.is_empty()).then(|| EffortOption {
            option_id: d.get("id").and_then(Value::as_str).unwrap_or("effort").to_string(),
            choices,
        })
    }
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
    #[serde(default)]
    pub archived_at: Option<String>,
}

/// `ModelSelection` as the server encodes it: `{ instanceId, model, options? }`.
/// The Rust field keeps the name `provider`; older payloads that say `provider` still decode.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ModelSelection {
    #[serde(rename = "instanceId", alias = "provider", default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Value>,
}

impl ModelSelection {
    pub fn new(instance_id: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: instance_id.into(),
            model: model.into(),
            options: None,
        }
    }

    pub fn with_option(mut self, id: &str, value: &str) -> Self {
        self.options = Some(serde_json::json!([{ "id": id, "value": value }]));
        self
    }
}

/// Runtime modes the server accepts (`RuntimeMode` in contracts).
pub const RUNTIME_MODES: [&str; 4] = ["approval-required", "auto-accept-edits", "auto", "full-access"];

/// Indonesian label for a runtime mode, as shown in the composer.
pub fn runtime_mode_label(mode: &str) -> &'static str {
    match mode {
        "approval-required" => "Minta izin",
        "auto-accept-edits" => "Edit otomatis",
        "auto" => "Otomatis",
        "full-access" => "Akses penuh",
        _ => "Mode tidak dikenal",
    }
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

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingRuntimeRequestSummary {
    pub id: String,
    #[serde(default)]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LatestVisibleMessage {
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub text: String,
}

/// Statuses of a live run (`OrchestrationV2RunStatus` minus the finished ones).
pub fn is_live_run_status(status: &str) -> bool {
    matches!(status, "preparing" | "queued" | "starting" | "running" | "waiting")
}

/// Thread summary entry in `orchestration.subscribeShell` (`OrchestrationV2ThreadShell`).
/// The same struct decodes `projection.thread`, which carries a subset of these fields.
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
    /// `idle` or a run status (`running`, `waiting`, `completed`, `failed`, ...).
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub active_run_id: Option<String>,
    #[serde(default)]
    pub latest_run_id: Option<String>,
    #[serde(default)]
    pub pending_runtime_request: Option<PendingRuntimeRequestSummary>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub latest_visible_message: Option<LatestVisibleMessage>,
    #[serde(default)]
    pub settled_at: Option<String>,
    #[serde(default)]
    pub settled_override: Option<String>,
    #[serde(default)]
    pub archived_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Client-side: files changed in the latest checkpoint, filled in once the thread is loaded.
    #[serde(skip)]
    pub changed_files_count: usize,
}

impl ThreadShell {
    pub fn has_pending_approval(&self) -> bool {
        self.pending_runtime_request.is_some()
    }

    pub fn has_error(&self) -> bool {
        self.status.as_deref() == Some("failed")
            || self.last_error.as_deref().is_some_and(|e| !e.trim().is_empty())
    }

    pub fn is_running(&self) -> bool {
        self.status.as_deref().is_some_and(is_live_run_status)
    }

    pub fn is_settled(&self) -> bool {
        match self.settled_override.as_deref() {
            Some("settled") => true,
            Some("active") => false,
            _ => self.settled_at.is_some(),
        }
    }

    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    pub fn work_group(&self) -> WorkStatusGroup {
        if self.has_pending_approval() || self.has_error() {
            WorkStatusGroup::NeedsYou
        } else if self.is_running() {
            WorkStatusGroup::Running
        } else if self.is_settled() {
            WorkStatusGroup::Done
        } else if matches!(
            self.status.as_deref(),
            Some("completed" | "interrupted" | "cancelled")
        ) {
            WorkStatusGroup::ReadyToReview
        } else {
            WorkStatusGroup::Done
        }
    }

    /// One line for the work list: the latest visible message or the error.
    pub fn last_activity_summary(&self) -> Option<String> {
        if let Some(err) = self.last_error.as_deref().filter(|e| !e.trim().is_empty()) {
            return Some(first_line(err));
        }
        self.latest_visible_message
            .as_ref()
            .map(|m| first_line(&m.text))
            .filter(|s| !s.is_empty())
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

fn first_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut out: String = line.chars().take(140).collect();
    if line.chars().count() > 140 {
        out.push('…');
    }
    out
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApprovalOption {
    pub decision: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingApproval {
    pub request_id: String,
    pub thread_id: String,
    pub title: String,
    pub command: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<ApprovalOption>,
}

impl PendingApproval {
    /// Whether the agent offered this decision; an empty list accepts the defaults.
    pub fn offers(&self, decision: &str) -> bool {
        self.options.is_empty() || self.options.iter().any(|o| o.decision == decision)
    }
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
    /// Status of the latest run, from the projection.
    #[serde(default)]
    pub run_status: Option<String>,
    /// The run a stop or a steer targets.
    #[serde(default)]
    pub active_run_id: Option<String>,
    /// Highest ready checkpoint ordinal: `toTurnCount` for `getFullThreadDiff`.
    #[serde(default)]
    pub latest_turn_count: u32,
    /// True once a server projection was applied (false for a shell-only stub).
    #[serde(default)]
    pub loaded: bool,
}

impl ThreadDetailState {
    pub fn is_running(&self) -> bool {
        self.run_status.as_deref().is_some_and(is_live_run_status) || self.shell.is_running()
    }

    /// The checkpoint a "revert this turn" goes back to: the one before the latest.
    pub fn revert_target(&self) -> Option<&CheckpointEntry> {
        let latest = self.checkpoints.iter().map(|c| c.turn_count).max()?;
        if latest == 0 {
            return None;
        }
        self.checkpoints
            .iter()
            .filter(|c| c.turn_count < latest)
            .max_by_key(|c| c.turn_count)
    }

    /// Build the thread view from an `OrchestrationV2ThreadProjection`.
    /// `shell` is the live shell row when the client has one; otherwise the projection's thread.
    pub fn from_projection(projection: &Value, shell: Option<ThreadShell>) -> Self {
        let thread_id = projection
            .pointer("/thread/id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut shell = shell.unwrap_or_else(|| {
            projection
                .get("thread")
                .cloned()
                .and_then(|t| serde_json::from_value::<ThreadShell>(t).ok())
                .unwrap_or_default()
        });
        if shell.id.is_empty() {
            shell.id = thread_id.clone();
        }

        let runs = projection.get("runs").and_then(Value::as_array).cloned().unwrap_or_default();
        let latest_run = runs
            .iter()
            .max_by_key(|r| r.get("ordinal").and_then(Value::as_u64).unwrap_or(0));
        let run_status = latest_run
            .and_then(|r| r.get("status"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let active_run_id = runs
            .iter()
            .find(|r| r.get("status").and_then(Value::as_str).is_some_and(is_live_run_status))
            .and_then(|r| r.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string);

        // Turn items, in display order.
        let mut visible: Vec<(i64, Value)> = projection
            .get("visibleTurnItems")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| {
                        let pos = v.get("position").and_then(Value::as_i64).unwrap_or(0);
                        v.get("item").cloned().map(|it| (pos, it))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if visible.is_empty() {
            if let Some(items) = projection.get("turnItems").and_then(Value::as_array) {
                visible = items
                    .iter()
                    .filter(|it| it.get("parentItemId").is_none_or(Value::is_null))
                    .map(|it| (it.get("ordinal").and_then(Value::as_i64).unwrap_or(0), it.clone()))
                    .collect();
            }
        }
        visible.sort_by_key(|(pos, _)| *pos);
        let items: Vec<Value> = visible.into_iter().map(|(_, it)| it).collect();
        let messages = items.iter().filter_map(turn_item_to_message).collect();

        // Pending approval: a pending runtime request, described by its approval item.
        let pending_approval = projection
            .get("runtimeRequests")
            .and_then(Value::as_array)
            .and_then(|reqs| {
                reqs.iter()
                    .find(|r| r.get("status").and_then(Value::as_str) == Some("pending"))
            })
            .map(|req| {
                let request_id = str_field(req, "id");
                let kind = str_field(req, "kind");
                let item = items.iter().find(|it| {
                    it.get("requestId").and_then(Value::as_str) == Some(request_id.as_str())
                });
                let prompt = item.map(|it| str_field(it, "prompt")).unwrap_or_default();
                let options = item
                    .and_then(|it| it.get("options"))
                    .and_then(Value::as_array)
                    .map(|opts| {
                        opts.iter()
                            .filter_map(|o| {
                                Some(ApprovalOption {
                                    decision: o.get("decision")?.as_str()?.to_string(),
                                    label: o
                                        .get("label")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                PendingApproval {
                    request_id,
                    thread_id: thread_id.clone(),
                    title: approval_title(&kind).to_string(),
                    command: prompt,
                    detail: item.and_then(|it| it.get("title")).and_then(Value::as_str).map(str::to_string),
                    kind,
                    options,
                }
            });

        // Checkpoints: ready ones of the root scope, oldest first.
        let root_scopes: Vec<String> = projection
            .get("checkpointScopes")
            .and_then(Value::as_array)
            .map(|scopes| {
                scopes
                    .iter()
                    .filter(|s| s.get("parentScopeId").is_none_or(Value::is_null))
                    .map(|s| str_field(s, "id"))
                    .collect()
            })
            .unwrap_or_default();
        let mut ready: Vec<&Value> = projection
            .get("checkpoints")
            .and_then(Value::as_array)
            .map(|cps| {
                cps.iter()
                    .filter(|c| c.get("status").and_then(Value::as_str) == Some("ready"))
                    .filter(|c| {
                        root_scopes.is_empty()
                            || root_scopes.iter().any(|s| s == c.get("scopeId").and_then(Value::as_str).unwrap_or(""))
                    })
                    .collect()
            })
            .unwrap_or_default();
        ready.sort_by_key(|c| c.get("ordinalWithinScope").and_then(Value::as_u64).unwrap_or(0));
        let checkpoints: Vec<CheckpointEntry> = ready
            .iter()
            .map(|c| {
                let ordinal = c.get("ordinalWithinScope").and_then(Value::as_u64).unwrap_or(0) as u32;
                CheckpointEntry {
                    checkpoint_id: str_field(c, "id"),
                    scope_id: str_field(c, "scopeId"),
                    label: if ordinal == 0 {
                        "Awal (sebelum agen)".to_string()
                    } else {
                        format!("Setelah turn {ordinal}")
                    },
                    relative_time: str_field(c, "capturedAt"),
                    turn_count: ordinal,
                }
            })
            .collect();
        let latest_turn_count = checkpoints.iter().map(|c| c.turn_count).max().unwrap_or(0);
        let changed_files: Vec<ChangedFileStat> = ready
            .last()
            .and_then(|c| c.get("files"))
            .and_then(Value::as_array)
            .map(|files| {
                files
                    .iter()
                    .map(|f| ChangedFileStat {
                        path: str_field(f, "path"),
                        additions: f.get("additions").and_then(Value::as_u64).unwrap_or(0) as usize,
                        deletions: f.get("deletions").and_then(Value::as_u64).unwrap_or(0) as usize,
                    })
                    .collect()
            })
            .unwrap_or_default();
        shell.changed_files_count = changed_files.len();

        let subagents = projection
            .get("subagents")
            .and_then(Value::as_array)
            .map(|subs| {
                subs.iter()
                    .map(|s| SubagentSummary {
                        id: str_field(s, "id"),
                        title: s
                            .get("title")
                            .or_else(|| s.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or("Subagent")
                            .to_string(),
                        status: str_field(s, "status"),
                        model: s
                            .pointer("/modelSelection/model")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Self {
            shell,
            messages,
            pending_approval,
            changed_files,
            checkpoints,
            diffs: Vec::new(),
            diff_summary: None,
            subagents,
            run_status,
            active_run_id,
            latest_turn_count,
            loaded: true,
        }
    }

    /// Replace one turn item (from a `turn-item.updated` event) without a full reload.
    /// Returns false when the item is not a plain message, so the caller should refetch.
    pub fn apply_turn_item(&mut self, item: &Value) -> bool {
        let Some(msg) = turn_item_to_message(item) else {
            return item.get("type").and_then(Value::as_str) == Some("checkpoint");
        };
        if let Some(existing) = self.messages.iter_mut().find(|m| m.id == msg.id) {
            *existing = msg;
        } else {
            self.messages.push(msg);
        }
        true
    }

    pub fn set_unified_diff(&mut self, raw: &str) {
        self.diffs = parse_unified_diff(raw);
        let adds: usize = self.diffs.iter().map(|d| d.additions).sum();
        let dels: usize = self.diffs.iter().map(|d| d.deletions).sum();
        self.diff_summary = Some(format!("{} file · +{adds} −{dels}", self.diffs.len()));
        if self.changed_files.is_empty() {
            self.changed_files = self
                .diffs
                .iter()
                .map(|d| ChangedFileStat {
                    path: d.path.clone(),
                    additions: d.additions,
                    deletions: d.deletions,
                })
                .collect();
            self.shell.changed_files_count = self.changed_files.len();
        }
    }
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn approval_title(kind: &str) -> &'static str {
    match kind {
        "file-change" => "Agen minta izin mengubah file",
        "command" | "command-execution" => "Agen minta izin menjalankan perintah",
        "permission" => "Agen minta izin",
        _ => "Agen butuh persetujuanmu",
    }
}

/// Map one turn item to a chat line. Approval items are shown by the approval strip instead.
pub fn turn_item_to_message(item: &Value) -> Option<ThreadMessage> {
    let kind = item.get("type").and_then(Value::as_str)?;
    let id = str_field(item, "id");
    let status = item.get("status").and_then(Value::as_str).unwrap_or_default();
    let streaming = matches!(status, "running" | "in_progress" | "pending" | "streaming");
    let timestamp = item
        .get("updatedAt")
        .or_else(|| item.get("startedAt"))
        .and_then(Value::as_str)
        .map(short_time);
    let title = item.get("title").and_then(Value::as_str).unwrap_or_default();
    let (role, text) = match kind {
        "user_message" => (MessageRole::User, str_field(item, "text")),
        "assistant_message" => (MessageRole::Assistant, str_field(item, "text")),
        "reasoning" => (MessageRole::System, format!("Berpikir: {}", first_line(&str_field(item, "text")))),
        "command_execution" => {
            let input = str_field(item, "input");
            let label = if title.is_empty() { input.clone() } else { format!("{title} · {input}") };
            (MessageRole::Tool, format!("$ {label}"))
        }
        "file_change" => {
            let file = str_field(item, "fileName");
            let name = file.rsplit('/').next().unwrap_or(&file).to_string();
            (MessageRole::Tool, format!("Mengubah {name} ({})", status_label(status)))
        }
        "web_search" | "file_search" | "dynamic_tool" => {
            let what = if title.is_empty() { kind.replace('_', " ") } else { title.to_string() };
            (MessageRole::Tool, what)
        }
        "error" => (
            MessageRole::System,
            format!("Error: {}", item.get("message").or_else(|| item.get("text")).and_then(Value::as_str).unwrap_or(title)),
        ),
        "system_notice" | "notification" => (
            MessageRole::System,
            item.get("text").or_else(|| item.get("message")).and_then(Value::as_str).unwrap_or(title).to_string(),
        ),
        "proposed_plan" | "todo_list" => (MessageRole::Assistant, {
            let t = str_field(item, "text");
            if t.is_empty() { "Rencana diperbarui".to_string() } else { t }
        }),
        _ => return None,
    };
    if text.trim().is_empty() {
        return None;
    }
    Some(ThreadMessage {
        id,
        role,
        text,
        timestamp,
        streaming,
    })
}

fn status_label(status: &str) -> &'static str {
    match status {
        "completed" => "selesai",
        "failed" => "gagal",
        "declined" | "cancelled" => "dibatalkan",
        "pending" | "waiting" => "menunggu izin",
        _ => "berjalan",
    }
}

/// `2026-12-11T16:09:33.613Z` -> `16:09` (UTC clock time; good enough for a chat line).
fn short_time(ts: &str) -> String {
    ts.get(11..16).unwrap_or(ts).to_string()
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

/// Builders for V2 orchestration commands (`orchestration.dispatchCommand`) and launches,
/// matching `OrchestrationV2Command` in packages/contracts.
pub mod commands {
    use super::*;

    pub fn new_id() -> String {
        Uuid::new_v4().to_string()
    }

    /// Where a launched thread runs: a fresh git worktree on a new branch.
    pub fn worktree_strategy(base_ref: &str, branch: &str) -> Value {
        json!({ "type": "worktree", "baseRef": base_ref, "branch": branch })
    }

    /// Run in the project folder itself.
    pub fn root_strategy() -> Value {
        json!({ "type": "root" })
    }

    /// Payload for `orchestration.launchThread`: creates the thread (and worktree) and starts
    /// the first run with `text`. The server picks the thread id.
    #[allow(clippy::too_many_arguments)]
    pub fn launch_thread(
        project_id: &str,
        title: &str,
        model_selection: &ModelSelection,
        runtime_mode: &str,
        interaction_mode: &str,
        workspace_strategy: Value,
        text: &str,
    ) -> Value {
        json!({
            "commandId": new_id(),
            "projectId": project_id,
            "title": title,
            "modelSelection": model_selection,
            "runtimeMode": runtime_mode,
            "interactionMode": interaction_mode,
            "workspaceStrategy": workspace_strategy,
            "initialMessage": { "text": text, "attachments": [] },
        })
    }

    /// Send a message. With no live run it starts one; with a live run it queues after it.
    pub fn message_dispatch(thread_id: &str, text: &str, active_run_id: Option<&str>) -> Value {
        let dispatch_mode = match active_run_id {
            Some(_) => json!({ "type": "queue_after_active" }),
            None => json!({ "type": "start_immediately" }),
        };
        json!({
            "type": "message.dispatch",
            "createdBy": "user",
            "creationSource": "web",
            "commandId": new_id(),
            "threadId": thread_id,
            "messageId": new_id(),
            "text": text,
            "attachments": [],
            "dispatchMode": dispatch_mode,
        })
    }

    /// Answer an approval. `decision`: accept, acceptForSession, acceptAlways, decline, cancel.
    pub fn runtime_request_respond(thread_id: &str, request_id: &str, decision: &str) -> Value {
        json!({
            "type": "runtime-request.respond",
            "commandId": new_id(),
            "threadId": thread_id,
            "requestId": request_id,
            "decision": decision,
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

    /// Roll the thread back to `checkpoint_id` and restore the files in its worktree.
    pub fn checkpoint_rollback(thread_id: &str, scope_id: &str, checkpoint_id: &str) -> Value {
        json!({
            "type": "checkpoint.rollback",
            "commandId": new_id(),
            "threadId": thread_id,
            "scopeId": scope_id,
            "checkpointId": checkpoint_id,
            "restoreFiles": true,
        })
    }

    pub fn thread_fork(source_thread_id: &str, target_thread_id: &str, title: Option<&str>) -> Value {
        let mut cmd = json!({
            "type": "thread.fork",
            "createdBy": "user",
            "creationSource": "web",
            "commandId": new_id(),
            "sourceThreadId": source_thread_id,
            "targetThreadId": target_thread_id,
            "sourcePoint": { "type": "latest_stable" },
        });
        if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
            cmd["title"] = json!(t);
        }
        cmd
    }

    pub fn thread_archive(thread_id: &str) -> Value {
        json!({ "type": "thread.archive", "commandId": new_id(), "threadId": thread_id })
    }

    pub fn thread_settle(thread_id: &str) -> Value {
        json!({ "type": "thread.settle", "commandId": new_id(), "threadId": thread_id })
    }

    pub fn thread_delete(thread_id: &str) -> Value {
        json!({ "type": "thread.delete", "commandId": new_id(), "threadId": thread_id })
    }

    pub fn thread_runtime_mode_set(thread_id: &str, runtime_mode: &str) -> Value {
        json!({
            "type": "thread.runtime-mode.set",
            "commandId": new_id(),
            "threadId": thread_id,
            "runtimeMode": runtime_mode,
        })
    }

    pub fn thread_model_selection_set(thread_id: &str, model_selection: &ModelSelection) -> Value {
        json!({
            "type": "thread.model-selection.set",
            "commandId": new_id(),
            "threadId": thread_id,
            "modelSelection": model_selection,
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

    /// `projects.mutate` payload that registers a folder as a project.
    pub fn project_create(project_id: &str, title: &str, workspace_root: &str) -> Value {
        json!({
            "type": "project.create",
            "commandId": new_id(),
            "projectId": project_id,
            "title": title,
            "workspaceRoot": workspace_root,
        })
    }
}

/// Parse a unified diff string (as `getFullThreadDiff` returns it) into `FileDiff` entries.
pub fn parse_unified_diff(raw: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut current: Option<FileDiff> = None;
    // True between a file header and its first hunk: `---`/`+++`/mode lines are headers there.
    let mut in_header = false;
    let mut old_line: u32 = 0;
    let mut new_line: u32 = 0;

    fn start(files: &mut Vec<FileDiff>, current: &mut Option<FileDiff>, path: String) {
        if let Some(f) = current.take() {
            files.push(f);
        }
        *current = Some(FileDiff { path, additions: 0, deletions: 0, lines: Vec::new() });
    }

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let path = rest
                .rsplit_once(" b/")
                .map(|(_, p)| p.to_string())
                .unwrap_or_else(|| rest.split_whitespace().last().unwrap_or(rest).to_string());
            start(&mut files, &mut current, path);
            in_header = true;
            continue;
        }
        if in_header || current.is_none() {
            if let Some(rest) = line.strip_prefix("+++ ") {
                let path = rest.trim_start_matches("b/").to_string();
                match current.as_mut() {
                    Some(f) if path != "/dev/null" => f.path = path,
                    Some(_) => {}
                    None => start(&mut files, &mut current, path),
                }
                in_header = true;
                continue;
            }
            if let Some(rest) = line.strip_prefix("--- ") {
                if current.is_none() && rest != "/dev/null" {
                    start(&mut files, &mut current, rest.trim_start_matches("a/").to_string());
                    in_header = true;
                }
                continue;
            }
            if !line.starts_with("@@") {
                // index, new/deleted file mode, similarity, rename from/to, Binary files ...
                continue;
            }
        }
        let Some(file) = current.as_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_header = false;
            let parts: Vec<&str> = line.split_whitespace().collect();
            let parse = |s: Option<&&str>, sign: char| {
                s.map(|p| p.trim_start_matches(sign))
                    .and_then(|p| p.split(',').next())
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1)
            };
            old_line = parse(parts.get(1), '-');
            new_line = parse(parts.get(2), '+');
            file.lines.push(DiffLine {
                old_line: None,
                new_line: None,
                kind: DiffLineKind::Hunk,
                content: line.to_string(),
            });
        } else if line.starts_with('\\') {
            // "\ No newline at end of file"
            continue;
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
