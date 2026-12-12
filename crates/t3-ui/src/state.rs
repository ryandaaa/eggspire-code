use crate::theme::ThemeMode;
use std::sync::mpsc::{Receiver, Sender};
use t3_client::{ClientStateStore, TerminalBuffer};
use t3_proto::{
    AcpRegistryAgent, ChangedFileStat, CheckpointEntry, MessageRole, ModelSelection,
    PendingApproval, PendingRuntimeRequestSummary, ProjectShell, ProviderModel,
    ServerConfigSnapshot, ServerProvider, SubagentSummary, ThreadDetailState,
    ThreadMessage, ThreadShell, WorkStatusGroup, parse_unified_diff, runtime_mode_label,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScreen {
    Main,
    Thread,
    Diff,
    Providers,
    Settings,
}

/// Work the UI hands to the background RPC bridge. Every intent maps to one or more real
/// server calls; nothing here is answered locally while connected.
#[derive(Debug, Clone)]
pub enum UiRpcIntent {
    /// Pair with a server from a pairing URL (or `server + token`), save it and connect.
    Pair { input: String },
    /// Create a thread (worktree on a new branch) and start its first run with `text`.
    LaunchThread {
        project_id: String,
        title: String,
        selection: ModelSelection,
        runtime_mode: String,
        branch: Option<String>,
        base_ref: String,
        text: String,
    },
    CreateProject { title: String, workspace_root: String },
    /// Keep a live `subscribeThread` for this thread (opened in the UI).
    WatchThread { thread_id: String },
    SendMessage { thread_id: String, text: String, active_run_id: Option<String> },
    RespondApproval { thread_id: String, request_id: String, decision: String },
    StopThread { thread_id: String, run_id: Option<String> },
    ForkThread { source_thread_id: String, target_thread_id: String, title: String },
    RollbackCheckpoint { thread_id: String, scope_id: String, checkpoint_id: String },
    CommitThread { thread_id: String, worktree_path: String, message: String },
    SetRuntimeMode { thread_id: String, runtime_mode: String },
    SetModel { thread_id: String, selection: ModelSelection },
    SearchFiles { cwd: String, query: String },
    TerminalOpen { thread_id: String, cwd: String },
    TerminalWrite { thread_id: String, data: String },
    SearchAcpRegistry { query: String },
    InstallAcpAgent { agent_id: String, display_name: String },
    SetProviderEnabled { instance_id: String, driver: String, enabled: bool },
    RefreshProviders,
    RunStorageCleanup,
}

/// What the bridge reports back to the window (applied on the UI thread).
#[derive(Debug, Clone)]
pub enum UiEvent {
    /// Connected (or reconnected) to a server; the store now holds live data.
    Connected { server_url: String, label: String, is_tailscale: bool },
    /// Connection label changes such as "Menyambung ulang…".
    ConnectionLabel(String),
    Notice(String),
    /// A launched thread got its server id; open it.
    ThreadLaunched { thread_id: String },
    /// Raw terminal bytes for the thread's terminal.
    TerminalOutput { thread_id: String, data: String },
    TerminalReset { thread_id: String },
    FileResults(Vec<String>),
    Usage(String),
    Storage(String),
    Log(String),
}

/// Which composer dropdown is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Model,
    Effort,
    Perm,
}

/// An open `@` (files) or `/` (commands) helper under the composer.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub trigger: char,
    pub query: String,
    /// Byte offset where the trigger character starts.
    pub start: usize,
}

/// One choosable model: provider instance, model slug and a display label.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelChoice {
    pub provider: String,
    pub model: String,
    pub label: String,
}

/// Complete client UI state for Eggspire Code (Milestone 1 + Milestone 2).
pub struct AppState {
    pub theme_mode: ThemeMode,
    pub store: ClientStateStore,
    pub active_screen: ActiveScreen,
    pub active_thread_id: Option<String>,
    pub split_thread_id: Option<String>,
    pub active_project_id: Option<String>,
    /// True once a server is connected: actions go to the server instead of local preview data.
    pub live: bool,
    /// Thread screen shows the "new task" form (no thread yet) until the first message is sent.
    pub drafting_new_task: bool,
    /// A launch was sent and the server has not answered with the thread id yet.
    pub launch_pending: bool,

    // Main screen
    pub done_today_expanded: bool,

    // Thread / Split composer (mirrors of the text inputs)
    pub main_composer: String,
    pub split_composer: String,
    pub composer_history: Vec<String>,
    pub attached_images: Vec<String>,
    pub selected_model_provider: String,
    /// Model slug (`claude-sonnet-4-5`, `default`, ...).
    pub selected_model_name: String,
    pub permission_mode: String,
    /// Chosen reasoning-effort choice id; `None` means the model's default.
    pub selected_effort: Option<String>,
    pub menu: Option<Menu>,
    /// Provider whose models the model menu is listing (defaults to the selected one).
    pub menu_provider: Option<String>,
    /// Set when a click outside just closed a menu, so its own trigger does not reopen it.
    pub menu_dismissed: Option<(Menu, std::time::Instant)>,
    pub sidebar_collapsed: bool,
    pub inspector_collapsed: bool,
    pub sidebar_width: f32,
    pub inspector_width: f32,
    /// Result of the last `@` file search on the server.
    pub file_results: Vec<String>,
    pub completion_sel: usize,
    /// Branch name for the next new task (empty: derived from the title).
    pub new_task_branch: String,

    // Diff screen
    pub selected_diff_file: Option<String>,
    pub selected_checkpoint_id: Option<String>,

    // Milestone 2 overlays & drawers
    pub search_palette_open: bool,
    pub search_query: String,
    pub terminal_drawer_open: bool,
    pub terminal_buffer: TerminalBuffer,
    pub terminal_thread_id: Option<String>,
    pub terminal_input: String,
    pub subagents_open: bool,

    // Providers screen
    pub acp_search_query: String,
    pub local_acp_command: String,

    // Settings / Remote / Usage / Storage / Logs
    pub server_url: String,
    pub pairing_input: String,
    pub new_project_path: String,
    pub connection_label: String,
    pub is_tailscale: bool,
    pub usage_summary: String,
    pub storage_summary: String,
    pub logs: Vec<String>,
    pub status_notice: Option<String>,

    /// Live RPC dispatch channel (None in tests and pure preview).
    pub rpc_tx: Option<Sender<UiRpcIntent>>,
    /// Events from the bridge, drained by the window's refresh loop.
    pub ui_rx: Option<Receiver<UiEvent>>,
    /// Last store version the window rendered.
    pub seen_store_version: u64,
}

fn demo_model(slug: &str, name: &str) -> ProviderModel {
    ProviderModel {
        capabilities: None,
        slug: slug.to_string(),
        name: name.to_string(),
        is_custom: false,
    }
}

/// `eggspire/<slug-of-title>` (ASCII, at most 40 characters after the prefix).
pub fn branch_for_title(title: &str) -> String {
    let mut slug = String::new();
    for ch in title.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let suffix = &t3_proto::commands::new_id()[..6];
    if slug.is_empty() {
        format!("eggspire/task-{suffix}")
    } else {
        format!("eggspire/{slug}-{suffix}")
    }
}

/// Seconds since the Unix epoch for an RFC 3339 UTC time like `2026-12-11T06:10:00.123Z`.
fn parse_rfc3339_utc(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[10] != b'T' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| iso.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hh, mm, ss) = (num(11..13)?, num(14..16)?, num(17..19)?);
    // Days from civil (Howard Hinnant).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    // Offset like +07:00 after the seconds/fraction.
    if let Some(pos) = iso[19..].find(['+', '-']) {
        let off = &iso[19 + pos..];
        let sign = if off.starts_with('-') { -1 } else { 1 };
        let oh = off.get(1..3)?.parse::<i64>().ok()?;
        let om = off.get(4..6).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        secs -= sign * (oh * 3600 + om * 60);
    }
    Some(secs)
}

/// "sekarang", "5 menit lalu", "3 jam lalu", "2 hari lalu"; other text passes through.
pub fn relative_time(iso: &str) -> String {
    let Some(then) = parse_rfc3339_utc(iso) else {
        return iso.to_string();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(then);
    let diff = (now - then).max(0);
    match diff {
        0..=59 => "sekarang".to_string(),
        60..=3599 => format!("{} menit lalu", diff / 60),
        3600..=86_399 => format!("{} jam lalu", diff / 3600),
        _ => format!("{} hari lalu", diff / 86_400),
    }
}

/// Thread title from the first line of the instruction (at most 60 characters).
pub fn title_from_text(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Tugas baru");
    if line.chars().count() > 60 {
        let mut t: String = line.chars().take(59).collect();
        t.push('…');
        t
    } else {
        line.to_string()
    }
}

impl AppState {
    pub fn new(store: ClientStateStore, rpc_tx: Option<Sender<UiRpcIntent>>) -> Self {
        Self {
            theme_mode: ThemeMode::Light,
            store,
            active_screen: ActiveScreen::Main,
            active_thread_id: None,
            split_thread_id: None,
            active_project_id: None,
            live: false,
            drafting_new_task: false,
            launch_pending: false,
            done_today_expanded: false,
            main_composer: String::new(),
            split_composer: String::new(),
            composer_history: Vec::new(),
            attached_images: Vec::new(),
            selected_model_provider: "claudeAgent".to_string(),
            selected_model_name: "default".to_string(),
            permission_mode: "approval-required".to_string(),
            selected_effort: None,
            menu: None,
            menu_provider: None,
            menu_dismissed: None,
            sidebar_collapsed: false,
            inspector_collapsed: false,
            sidebar_width: crate::theme::SIDEBAR_WIDTH,
            inspector_width: crate::theme::SPLIT_PANEL_WIDTH.min(380.0),
            file_results: Vec::new(),
            completion_sel: 0,
            new_task_branch: String::new(),
            selected_diff_file: None,
            selected_checkpoint_id: None,
            search_palette_open: false,
            search_query: String::new(),
            terminal_drawer_open: false,
            terminal_buffer: TerminalBuffer::new(96, 18),
            terminal_thread_id: None,
            terminal_input: String::new(),
            subagents_open: false,
            acp_search_query: String::new(),
            local_acp_command: String::new(),
            server_url: "http://127.0.0.1:3773".to_string(),
            pairing_input: String::new(),
            new_project_path: String::new(),
            connection_label: "Belum terhubung · tempel Pairing URL di Pengaturan".to_string(),
            is_tailscale: false,
            usage_summary: "Belum dimuat".to_string(),
            storage_summary: "Belum dimuat".to_string(),
            logs: Vec::new(),
            status_notice: None,
            rpc_tx,
            ui_rx: None,
            seen_store_version: 0,
        }
    }

    pub fn emit(&self, intent: UiRpcIntent) {
        if let Some(tx) = &self.rpc_tx {
            let _ = tx.send(intent);
        }
    }

    fn log(&mut self, line: impl Into<String>) {
        self.logs.push(line.into());
        if self.logs.len() > 200 {
            self.logs.remove(0);
        }
    }

    /// Applies one bridge event. Returns true when the window should repaint.
    pub fn apply_ui_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Connected { server_url, label, is_tailscale } => {
                if !self.live {
                    // Leaving the local preview: drop anything that pointed at demo data.
                    self.active_thread_id = None;
                    self.split_thread_id = None;
                    self.active_project_id = None;
                    self.terminal_thread_id = None;
                    self.drafting_new_task = false;
                    self.active_screen = ActiveScreen::Main;
                }
                self.live = true;
                self.server_url = server_url;
                self.connection_label = label;
                self.is_tailscale = is_tailscale;
                self.status_notice = Some("Terhubung ke server".to_string());
                if self.active_project_id.is_none() {
                    self.active_project_id = self.store.projects().first().map(|p| p.id.clone());
                }
                self.ensure_model_choice();
            }
            UiEvent::ConnectionLabel(label) => self.connection_label = label,
            UiEvent::Notice(text) => {
                self.log(text.clone());
                self.status_notice = Some(text);
            }
            UiEvent::ThreadLaunched { thread_id } => {
                self.launch_pending = false;
                if thread_id.is_empty() {
                    return true;
                }
                if self.drafting_new_task || self.active_thread_id.is_none() {
                    self.drafting_new_task = false;
                    self.open_thread(&thread_id);
                }
            }
            UiEvent::TerminalOutput { thread_id, data } => {
                if self.terminal_thread_id.as_deref() == Some(thread_id.as_str()) {
                    self.terminal_buffer.feed(data.as_bytes());
                }
            }
            UiEvent::TerminalReset { thread_id } => {
                if self.terminal_thread_id.as_deref() == Some(thread_id.as_str()) {
                    self.terminal_buffer.clear();
                }
            }
            UiEvent::FileResults(files) => self.file_results = files,
            UiEvent::Usage(text) => self.usage_summary = text,
            UiEvent::Storage(text) => self.storage_summary = text,
            UiEvent::Log(line) => self.log(line),
        }
        true
    }

    /// Models the connected server offers (enabled, installed providers), in provider order.
    pub fn model_choices(&self) -> Vec<ModelChoice> {
        let config = self.store.config();
        let mut out = Vec::new();
        for p in config.providers.iter().filter(|p| p.enabled && p.installed) {
            let provider_label = p.display_name.clone().unwrap_or_else(|| p.instance_id.clone());
            if p.models.is_empty() {
                out.push(ModelChoice {
                    provider: p.instance_id.clone(),
                    model: "default".to_string(),
                    label: format!("{provider_label} · bawaan"),
                });
            }
            for m in &p.models {
                out.push(ModelChoice {
                    provider: p.instance_id.clone(),
                    model: m.slug.clone(),
                    label: if m.name.is_empty() { m.slug.clone() } else { m.name.clone() },
                });
            }
        }
        out
    }

    /// Display label for a provider + model slug.
    pub fn model_label(&self, provider: &str, model: &str) -> String {
        self.model_choices()
            .into_iter()
            .find(|c| c.provider == provider && c.model == model)
            .map(|c| c.label)
            .unwrap_or_else(|| {
                if model.is_empty() || model == "default" {
                    format!("{provider} · bawaan")
                } else {
                    model.to_string()
                }
            })
    }

    /// The agent's display name for a provider id, e.g. "codex" -> "Codex".
    pub fn agent_name(&self, provider: &str) -> String {
        let config = self.store.config();
        if let Some(name) = config
            .providers
            .iter()
            .find(|p| p.instance_id == provider || p.driver == provider)
            .and_then(|p| p.display_name.clone())
        {
            return name;
        }
        let mut chars = provider.chars();
        match chars.next() {
            Some(c) => c.to_uppercase().chain(chars).collect(),
            None => "Agent".to_string(),
        }
    }

    pub fn selected_model_label(&self) -> String {
        self.model_label(&self.selected_model_provider, &self.selected_model_name)
    }

    pub fn permission_label(&self) -> &'static str {
        runtime_mode_label(&self.permission_mode)
    }

    /// Keeps the selected model valid for the connected server.
    pub fn ensure_model_choice(&mut self) {
        let choices = self.model_choices();
        if choices.is_empty() {
            return;
        }
        let valid = choices
            .iter()
            .any(|c| c.provider == self.selected_model_provider && c.model == self.selected_model_name);
        if !valid {
            self.selected_model_provider = choices[0].provider.clone();
            self.selected_model_name = choices[0].model.clone();
        }
    }

    fn thread_is_real(&self, thread_id: &str) -> bool {
        self.store.thread_shell(thread_id).is_some() || self.store.thread_detail(thread_id).is_some()
    }

    pub fn open_thread(&mut self, thread_id: &str) {
        self.drafting_new_task = false;
        self.active_thread_id = Some(thread_id.to_string());
        self.active_screen = ActiveScreen::Thread;
        self.selected_diff_file = None;
        self.selected_checkpoint_id = None;
        if let Some(detail) = self.store.thread_detail(thread_id) {
            self.selected_diff_file = detail.changed_files.first().map(|f| f.path.clone());
            self.selected_checkpoint_id = detail.checkpoints.last().map(|c| c.checkpoint_id.clone());
            if !detail.shell.model_selection.provider.is_empty() {
                self.selected_model_provider = detail.shell.model_selection.provider.clone();
            }
            if !detail.shell.model_selection.model.is_empty() {
                self.selected_model_name = detail.shell.model_selection.model.clone();
            }
            if !detail.shell.runtime_mode.is_empty() {
                self.permission_mode = detail.shell.runtime_mode.clone();
            }
            if !detail.shell.project_id.is_empty() {
                self.active_project_id = Some(detail.shell.project_id.clone());
            }
        }
        self.emit(UiRpcIntent::WatchThread {
            thread_id: thread_id.to_string(),
        });
        if self.terminal_drawer_open {
            self.open_terminal_for_active();
        }
    }

    pub fn open_split(&mut self, thread_id: &str) {
        if self.active_thread_id.as_deref() == Some(thread_id) {
            let alt = self
                .store
                .threads()
                .into_iter()
                .find(|t| t.id != thread_id && !t.is_archived())
                .map(|t| t.id);
            self.split_thread_id = alt;
        } else {
            self.split_thread_id = Some(thread_id.to_string());
        }
        if self.active_thread_id.is_none() {
            self.active_thread_id = Some(thread_id.to_string());
        }
        if let Some(split) = self.split_thread_id.clone() {
            self.emit(UiRpcIntent::WatchThread { thread_id: split });
        }
        if self.split_thread_id.is_none() {
            self.status_notice = Some("Belum ada thread lain untuk split".to_string());
        }
        self.active_screen = ActiveScreen::Thread;
    }

    pub fn close_split(&mut self) {
        self.split_thread_id = None;
    }

    pub fn open_diff(&mut self) {
        if let Some(tid) = &self.active_thread_id {
            if let Some(detail) = self.store.thread_detail(tid) {
                let still_there = self
                    .selected_diff_file
                    .as_ref()
                    .is_some_and(|f| detail.changed_files.iter().any(|c| &c.path == f));
                if !still_there {
                    self.selected_diff_file = detail.changed_files.first().map(|f| f.path.clone());
                }
            }
            self.active_screen = ActiveScreen::Diff;
        }
    }

    /// Starts a new task. Connected: opens the new-task form (the thread is created on the
    /// server when the first instruction is sent). Preview: creates a local thread.
    pub fn create_new_thread(&mut self) -> Option<String> {
        if self.live {
            self.drafting_new_task = true;
            self.active_thread_id = None;
            self.split_thread_id = None;
            self.new_task_branch.clear();
            self.active_screen = ActiveScreen::Thread;
            if self.active_project_id.is_none() {
                self.active_project_id = self.store.projects().first().map(|p| p.id.clone());
            }
            self.ensure_model_choice();
            return None;
        }
        let project_id = self
            .active_project_id
            .clone()
            .or_else(|| self.store.projects().first().map(|p| p.id.clone()))
            .unwrap_or_else(|| "proj-default".to_string());
        let id = format!("thread-{}", t3_proto::commands::new_id());
        let count = self.store.threads().len() + 1;
        let title = format!("Tugas baru #{count}");
        let detail = ThreadDetailState {
            shell: ThreadShell {
                id: id.clone(),
                project_id,
                title,
                status: Some("idle".to_string()),
                runtime_mode: self.permission_mode.clone(),
                interaction_mode: "default".to_string(),
                branch: Some(format!("eggspire/task-{count}")),
                worktree_path: Some(format!("/worktrees/task-{count}")),
                model_selection: ModelSelection::new(
                    &self.selected_model_provider,
                    &self.selected_model_name,
                ),
                updated_at: Some("baru saja".to_string()),
                ..Default::default()
            },
            loaded: true,
            ..Default::default()
        };
        self.store.upsert_thread_detail(detail);
        self.open_thread(&id);
        Some(id)
    }

    /// Sends the composer text. With no thread yet (new-task form) it launches the thread.
    pub fn send_composer(&mut self, is_split: bool) {
        let text = if is_split {
            std::mem::take(&mut self.split_composer)
        } else {
            std::mem::take(&mut self.main_composer)
        };
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }

        if !is_split && self.drafting_new_task {
            self.launch_from_draft(trimmed);
            return;
        }

        let target_id = if is_split {
            self.split_thread_id.clone()
        } else {
            self.active_thread_id.clone()
        };
        let Some(tid) = target_id else { return };
        self.composer_history.push(trimmed.clone());
        let detail = self.store.thread_detail(&tid);
        let active_run_id = detail
            .as_ref()
            .and_then(|d| d.active_run_id.clone().or_else(|| d.shell.active_run_id.clone()))
            .filter(|_| detail.as_ref().is_some_and(|d| d.is_running()));

        if !self.live {
            if let Some(mut detail) = detail {
                detail.messages.push(ThreadMessage {
                    id: t3_proto::commands::new_id(),
                    role: MessageRole::User,
                    text: trimmed.clone(),
                    timestamp: Some("baru saja".to_string()),
                    streaming: false,
                });
                detail.shell.status = Some("running".to_string());
                self.store.upsert_thread_detail(detail);
            }
        } else {
            self.status_notice = Some(if active_run_id.is_some() {
                "Pesan diantrikan setelah run yang berjalan".to_string()
            } else {
                "Pesan terkirim".to_string()
            });
        }
        self.emit(UiRpcIntent::SendMessage {
            thread_id: tid,
            text: trimmed,
            active_run_id,
        });
    }

    fn launch_from_draft(&mut self, text: String) {
        if self.launch_pending {
            self.main_composer = text;
            return;
        }
        let Some(project_id) = self
            .active_project_id
            .clone()
            .or_else(|| self.store.projects().first().map(|p| p.id.clone()))
        else {
            self.main_composer = text;
            self.status_notice =
                Some("Tambahkan proyek dulu di Pengaturan (path folder repo di server)".to_string());
            return;
        };
        let title = title_from_text(&text);
        let branch = if self.new_task_branch.trim().is_empty() {
            branch_for_title(&title)
        } else {
            self.new_task_branch.trim().to_string()
        };
        self.composer_history.push(text.clone());
        self.launch_pending = true;
        self.status_notice = Some(format!("Membuat worktree {branch} dan memulai agen…"));
        self.emit(UiRpcIntent::LaunchThread {
            project_id,
            title,
            selection: self.model_selection(),
            runtime_mode: self.permission_mode.clone(),
            branch: Some(branch),
            base_ref: "HEAD".to_string(),
            text,
        });
    }

    pub fn respond_approval(&mut self, thread_id: &str, decision: &str) {
        let Some(mut detail) = self.store.thread_detail(thread_id) else {
            return;
        };
        let Some(req) = detail.pending_approval.take() else {
            return;
        };
        if !req.offers(decision) {
            detail.pending_approval = Some(req);
            self.status_notice = Some("Agen tidak menawarkan pilihan itu untuk permintaan ini".to_string());
            return;
        }
        detail.shell.pending_runtime_request = None;
        let label = match decision {
            "accept" => "Diizinkan sekali",
            "acceptForSession" => "Selalu diizinkan di sesi ini",
            "cancel" => "Dibatalkan",
            _ => "Ditolak",
        };
        if !self.live {
            detail.messages.push(ThreadMessage {
                id: t3_proto::commands::new_id(),
                role: MessageRole::System,
                text: format!("{label}: {}", req.title),
                timestamp: Some("baru saja".to_string()),
                streaming: false,
            });
            detail.shell.status = if decision == "decline" {
                Some("idle".to_string())
            } else {
                Some("running".to_string())
            };
        }
        self.store.upsert_thread_detail(detail);
        self.status_notice = Some(format!("{label} ({})", req.title));
        self.emit(UiRpcIntent::RespondApproval {
            thread_id: thread_id.to_string(),
            request_id: req.request_id,
            decision: decision.to_string(),
        });
    }

    /// Approval keys act on the thread that is waiting: the main thread, else the split one.
    pub fn respond_approval_shortcut(&mut self, decision: &str) {
        let candidates = [self.active_thread_id.clone(), self.split_thread_id.clone()];
        for tid in candidates.into_iter().flatten() {
            if self
                .store
                .thread_detail(&tid)
                .is_some_and(|d| d.pending_approval.is_some())
            {
                self.respond_approval(&tid, decision);
                return;
            }
        }
    }

    /// Reverts the latest turn: restores files to the checkpoint before it.
    pub fn rollback_active_turn(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        let Some(mut detail) = self.store.thread_detail(&tid) else {
            return;
        };
        if self.live {
            if detail.is_running() {
                self.status_notice = Some("Hentikan run dulu sebelum membatalkan turn".to_string());
                return;
            }
            let Some(target) = detail.revert_target().cloned() else {
                self.status_notice = Some("Belum ada checkpoint untuk dibatalkan".to_string());
                return;
            };
            self.status_notice = Some(format!("Membatalkan ke {}…", target.label));
            self.emit(UiRpcIntent::RollbackCheckpoint {
                thread_id: tid,
                scope_id: target.scope_id,
                checkpoint_id: target.checkpoint_id,
            });
            return;
        }
        let cp_id = detail
            .revert_target()
            .map(|c| c.checkpoint_id.clone())
            .unwrap_or_else(|| "cp-0".to_string());
        detail.changed_files.clear();
        detail.diffs.clear();
        detail.shell.changed_files_count = 0;
        detail.messages.push(ThreadMessage {
            id: t3_proto::commands::new_id(),
            role: MessageRole::System,
            text: format!("Turn dibatalkan ke checkpoint {cp_id}."),
            timestamp: Some("baru saja".to_string()),
            streaming: false,
        });
        self.store.upsert_thread_detail(detail);
        self.status_notice = Some("Turn dibatalkan".to_string());
    }

    /// Accepts the thread's changes: commits its worktree and marks the thread settled.
    pub fn accept_and_commit(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        let Some(mut detail) = self.store.thread_detail(&tid) else {
            return;
        };
        if self.live {
            if detail.is_running() {
                self.status_notice = Some("Tunggu run selesai sebelum commit".to_string());
                return;
            }
            let Some(worktree_path) = detail.shell.worktree_path.clone() else {
                self.status_notice =
                    Some("Thread ini tidak punya worktree, commit dari folder proyek".to_string());
                return;
            };
            self.status_notice = Some("Meng-commit perubahan…".to_string());
            self.emit(UiRpcIntent::CommitThread {
                thread_id: tid,
                worktree_path,
                message: detail.shell.title.clone(),
            });
            self.active_screen = ActiveScreen::Main;
            return;
        }
        detail.shell.status = Some("completed".to_string());
        detail.shell.settled_at = Some("baru saja".to_string());
        detail.shell.changed_files_count = 0;
        detail.messages.push(ThreadMessage {
            id: t3_proto::commands::new_id(),
            role: MessageRole::System,
            text: "Perubahan diterima dan di-commit.".to_string(),
            timestamp: Some("baru saja".to_string()),
            streaming: false,
        });
        self.store.upsert_thread_detail(detail);
        self.status_notice = Some("Perubahan diterima dan di-commit".to_string());
        self.active_screen = ActiveScreen::Main;
    }

    pub fn fork_active_thread(&mut self) {
        let Some(source_id) = self.active_thread_id.clone() else {
            return;
        };
        let Some(mut detail) = self.store.thread_detail(&source_id) else {
            return;
        };
        let new_id = t3_proto::commands::new_id();
        let title = format!("{} (fork)", detail.shell.title);
        if self.live {
            self.status_notice = Some("Mem-fork thread…".to_string());
            self.emit(UiRpcIntent::ForkThread {
                source_thread_id: source_id,
                target_thread_id: new_id.clone(),
                title,
            });
            self.open_thread(&new_id);
            return;
        }
        detail.shell.id = new_id.clone();
        detail.shell.title = title;
        detail.shell.status = Some("idle".to_string());
        self.store.upsert_thread_detail(detail);
        self.status_notice = Some("Thread di-fork".to_string());
        self.open_thread(&new_id);
    }

    pub fn stop_thread(&mut self, thread_id: &str) {
        let Some(mut detail) = self.store.thread_detail(thread_id) else {
            return;
        };
        let run_id = detail.active_run_id.clone().or_else(|| detail.shell.active_run_id.clone());
        if !self.live {
            detail.shell.status = Some("idle".to_string());
            self.store.upsert_thread_detail(detail);
        }
        self.status_notice = Some("Run dihentikan".to_string());
        self.emit(UiRpcIntent::StopThread {
            thread_id: thread_id.to_string(),
            run_id,
        });
    }

    pub fn stop_active_thread(&mut self) {
        if let Some(tid) = self.active_thread_id.clone() {
            self.stop_thread(&tid);
        }
    }

    pub fn set_permission_mode(&mut self, mode: &str) {
        self.permission_mode = mode.to_string();
        self.menu = None;
        if let Some(tid) = self.active_thread_id.clone().filter(|_| !self.drafting_new_task) {
            if let Some(mut detail) = self.store.thread_detail(&tid) {
                detail.shell.runtime_mode = self.permission_mode.clone();
                self.store.upsert_thread_detail(detail);
            }
            self.emit(UiRpcIntent::SetRuntimeMode {
                thread_id: tid,
                runtime_mode: self.permission_mode.clone(),
            });
        }
    }

    pub fn model_selection(&self) -> ModelSelection {
        let sel = ModelSelection::new(&self.selected_model_provider, &self.selected_model_name);
        match (self.effort_option(), &self.selected_effort) {
            (Some(opt), Some(id)) if opt.choices.iter().any(|c| &c.id == id) => {
                sel.with_option(&opt.option_id, id)
            }
            _ => sel,
        }
    }

    fn push_selection(&mut self) {
        if let Some(tid) = self.active_thread_id.clone().filter(|_| !self.drafting_new_task) {
            let selection = self.model_selection();
            if let Some(mut detail) = self.store.thread_detail(&tid) {
                detail.shell.model_selection = selection.clone();
                self.store.upsert_thread_detail(detail);
            }
            self.emit(UiRpcIntent::SetModel { thread_id: tid, selection });
        }
    }

    pub fn set_model(&mut self, provider: &str, model: &str) {
        self.selected_model_provider = provider.to_string();
        self.selected_model_name = model.to_string();
        self.selected_effort = None;
        self.menu = None;
        self.menu_provider = None;
        self.push_selection();
    }

    pub fn set_effort(&mut self, choice_id: &str) {
        self.selected_effort = Some(choice_id.to_string());
        self.menu = None;
        self.push_selection();
    }

    /// Reasoning options of the selected model, when it has any.
    pub fn effort_option(&self) -> Option<t3_proto::EffortOption> {
        self.store
            .config()
            .providers
            .iter()
            .find(|p| p.instance_id == self.selected_model_provider)?
            .models
            .iter()
            .find(|m| m.slug == self.selected_model_name)?
            .effort_option()
    }

    /// Label of the active reasoning choice (explicit pick, else the model default).
    pub fn effort_label(&self) -> Option<String> {
        let opt = self.effort_option()?;
        let pick = self
            .selected_effort
            .as_ref()
            .and_then(|id| opt.choices.iter().find(|c| &c.id == id))
            .or_else(|| opt.choices.iter().find(|c| c.is_default))
            .or_else(|| opt.choices.first())?;
        Some(pick.label.clone())
    }

    pub fn dismiss_menu(&mut self) {
        self.menu_provider = None;
        if let Some(m) = self.menu.take() {
            self.menu_dismissed = Some((m, std::time::Instant::now()));
        }
    }

    pub fn toggle_menu(&mut self, menu: Menu) {
        let just_closed = self.menu_dismissed.take().is_some_and(|(m, at)| {
            m == menu && at.elapsed() < std::time::Duration::from_millis(300)
        });
        if just_closed {
            return;
        }
        self.menu = if self.menu == Some(menu) { None } else { Some(menu) };
    }

    pub fn slash_commands(&self) -> Vec<(String, String)> {
        self.store
            .config()
            .providers
            .iter()
            .find(|p| p.instance_id == self.selected_model_provider)
            .map(|p| {
                p.slash_commands
                    .iter()
                    .map(|c| (c.name.clone(), c.description.clone().unwrap_or_default()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The `@`/`/` token being typed at the end of the main composer, if any.
    pub fn completion(&self) -> Option<Completion> {
        let text = &self.main_composer;
        let start = text.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
        let token = &text[start..];
        let trigger = token.chars().next()?;
        let ok = trigger == '@' || (trigger == '/' && start == 0);
        ok.then(|| Completion { trigger, query: token[1..].to_string(), start })
    }

    /// Rows for the open helper: `(insert text, hint)`.
    pub fn completion_items(&self) -> Vec<(String, String)> {
        let Some(c) = self.completion() else { return Vec::new() };
        if c.trigger == '@' {
            return self.file_results.iter().take(8).map(|f| (f.clone(), String::new())).collect();
        }
        let q = c.query.to_lowercase();
        self.slash_commands()
            .into_iter()
            .filter(|(n, _)| n.to_lowercase().contains(&q))
            .take(8)
            .collect()
    }

    /// Text of the composer after picking helper row `idx`.
    pub fn apply_completion(&self, idx: usize) -> Option<String> {
        let c = self.completion()?;
        let (insert, _) = self.completion_items().into_iter().nth(idx)?;
        Some(format!("{}{}{} ", &self.main_composer[..c.start], c.trigger, insert))
    }

    pub fn request_file_search(&self) {
        let Some(c) = self.completion().filter(|c| c.trigger == '@') else { return };
        let cwd = self
            .active_project_id
            .as_ref()
            .and_then(|id| self.store.projects().into_iter().find(|p| &p.id == id))
            .or_else(|| self.store.projects().into_iter().next())
            .map(|p| p.workspace_root);
        if let Some(cwd) = cwd {
            self.emit(UiRpcIntent::SearchFiles { cwd, query: c.query });
        }
    }

    pub fn toggle_terminal(&mut self) {
        self.terminal_drawer_open = !self.terminal_drawer_open;
        if self.terminal_drawer_open {
            self.open_terminal_for_active();
        }
    }

    fn open_terminal_for_active(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        if self.terminal_thread_id.as_deref() == Some(tid.as_str()) {
            return;
        }
        self.terminal_thread_id = Some(tid.clone());
        self.terminal_buffer = TerminalBuffer::new(96, 18);
        let cwd = self
            .store
            .thread_detail(&tid)
            .and_then(|d| d.shell.worktree_path.clone())
            .or_else(|| {
                let pid = self.active_project_id.clone()?;
                self.store
                    .projects()
                    .into_iter()
                    .find(|p| p.id == pid)
                    .map(|p| p.workspace_root)
            })
            .unwrap_or_else(|| ".".to_string());
        if self.live {
            self.emit(UiRpcIntent::TerminalOpen { thread_id: tid, cwd });
        } else {
            self.terminal_buffer
                .feed(b"$ git status -sb\r\n## eggspire/fix-ws-refresh\r\n M src/auth/session.rs\r\n");
        }
    }

    pub fn run_terminal_command(&mut self, cmd: &str) {
        let trimmed = cmd.trim_end();
        if trimmed.is_empty() {
            return;
        }
        let Some(tid) = self.terminal_thread_id.clone().or_else(|| self.active_thread_id.clone()) else {
            return;
        };
        if self.live {
            self.emit(UiRpcIntent::TerminalWrite {
                thread_id: tid,
                data: format!("{trimmed}\r"),
            });
        } else {
            self.terminal_buffer.feed(format!("$ {trimmed}\r\n").as_bytes());
        }
    }

    pub fn toggle_acp_agent_install(&mut self, agent_id: &str) {
        let mut agents = self.store.acp_agents();
        let Some(agent) = agents.iter_mut().find(|a| a.id == agent_id) else {
            return;
        };
        if self.live {
            if agent.installed {
                self.status_notice = Some(format!("{} sudah terpasang", agent.name));
            } else {
                self.status_notice = Some(format!("Memasang {} dari ACP Registry…", agent.name));
                self.emit(UiRpcIntent::InstallAcpAgent {
                    agent_id: agent.id.clone(),
                    display_name: agent.name.clone(),
                });
            }
            return;
        }
        agent.installed = !agent.installed;
        self.status_notice = Some(if agent.installed {
            format!("{} dipasang dari ACP Registry", agent.name)
        } else {
            format!("{} dihapus", agent.name)
        });
        self.store.set_acp_agents(agents);
    }

    pub fn toggle_provider(&mut self, instance_id: &str) {
        let config = self.store.config();
        let Some(p) = config.providers.iter().find(|p| p.instance_id == instance_id) else {
            return;
        };
        let enabled = !p.enabled;
        if self.live {
            self.status_notice = Some(format!(
                "{} {}…",
                if enabled { "Mengaktifkan" } else { "Menonaktifkan" },
                p.display_name.clone().unwrap_or_else(|| p.instance_id.clone())
            ));
            self.emit(UiRpcIntent::SetProviderEnabled {
                instance_id: p.instance_id.clone(),
                driver: p.driver.clone(),
                enabled,
            });
        } else {
            let mut config = config.clone();
            if let Some(p) = config.providers.iter_mut().find(|p| p.instance_id == instance_id) {
                p.enabled = enabled;
            }
            self.store.set_config(config);
        }
    }

    pub fn search_acp(&mut self) {
        let q = self.acp_search_query.trim().to_string();
        self.status_notice = Some(if q.is_empty() {
            "Memuat ACP Registry…".to_string()
        } else {
            format!("Mencari \"{q}\" di ACP Registry…")
        });
        self.emit(UiRpcIntent::SearchAcpRegistry { query: q });
    }

    pub fn pair_from_input(&mut self) {
        let input = self.pairing_input.trim().to_string();
        if input.is_empty() {
            self.status_notice = Some("Tempel Pairing URL dari output `t3 serve` dulu".to_string());
            return;
        }
        self.status_notice = Some("Menghubungkan…".to_string());
        self.emit(UiRpcIntent::Pair { input });
    }

    pub fn add_project_from_input(&mut self) {
        let path = self.new_project_path.trim().trim_end_matches('/').to_string();
        if path.is_empty() {
            self.status_notice = Some("Isi path folder repo di mesin server".to_string());
            return;
        }
        let title = path.rsplit('/').next().unwrap_or(&path).to_string();
        self.status_notice = Some(format!("Menambahkan proyek {title}…"));
        self.emit(UiRpcIntent::CreateProject {
            title,
            workspace_root: path,
        });
    }

    /// Threads whose titles match the search palette query (all threads when empty).
    pub fn search_results(&self) -> Vec<ThreadShell> {
        let q = self.search_query.trim().to_lowercase();
        let mut threads: Vec<ThreadShell> = self
            .store
            .threads()
            .into_iter()
            .filter(|t| !t.is_archived())
            .filter(|t| {
                q.is_empty()
                    || t.title.to_lowercase().contains(&q)
                    || t.branch.as_deref().unwrap_or("").to_lowercase().contains(&q)
            })
            .collect();
        threads.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        threads.truncate(12);
        threads
    }

    /// Whether the thread id names a thread the store knows (used before acting on it).
    pub fn knows_thread(&self, thread_id: &str) -> bool {
        self.thread_is_real(thread_id)
    }

    /// Populate realistic multi-repo, multi-thread workspace data matching all 5 mockups.
    pub fn seed_realistic_workspace(&mut self) {
        self.store.set_config(ServerConfigSnapshot {
            providers: vec![
                ServerProvider {
                    slash_commands: vec![],
                    instance_id: "claudeAgent".to_string(),
                    driver: "claudeAgent".to_string(),
                    display_name: Some("Claude".to_string()),
                    enabled: true,
                    installed: true,
                    status: "ready".to_string(),
                    auth: t3_proto::ProviderAuthStatus { status: "authenticated".to_string(), label: Some("Terhubung · Pro".to_string()), ..Default::default() },
                    message: None,
                    version: Some("1.0.32".to_string()),
                    models: vec![demo_model("claude-sonnet-4-5", "Claude Sonnet 4.5"), demo_model("claude-opus-4-1", "Claude Opus 4.1")],
                },
                ServerProvider {
                    slash_commands: vec![],
                    instance_id: "codex".to_string(),
                    driver: "codex".to_string(),
                    display_name: Some("Codex".to_string()),
                    enabled: true,
                    installed: true,
                    status: "ready".to_string(),
                    auth: t3_proto::ProviderAuthStatus { status: "authenticated".to_string(), label: Some("Terhubung · Plus".to_string()), ..Default::default() },
                    message: None,
                    version: Some("0.98.0".to_string()),
                    models: vec![demo_model("gpt-5.3-codex", "GPT-5.3 Codex")],
                },
                ServerProvider {
                    slash_commands: vec![],
                    instance_id: "kiro".to_string(),
                    driver: "kiro".to_string(),
                    display_name: Some("Kiro".to_string()),
                    enabled: true,
                    installed: false,
                    status: "not_installed".to_string(),
                    auth: t3_proto::ProviderAuthStatus { status: "unauthenticated".to_string(), label: Some("Belum terpasang".to_string()), ..Default::default() },
                    message: None,
                    version: None,
                    models: Vec::new(),
                },
            ],
            cwd: Some("/workspace/eggspire-app".to_string()),
            ..Default::default()
        });

        self.store.set_acp_agents(vec![
            AcpRegistryAgent {
                id: "gemini-cli".to_string(),
                name: "Gemini CLI".to_string(),
                description: Some("Agent coding berbasis ACP dari Google".to_string()),
                version: Some("0.9.1".to_string()),
                installed: false,
                enabled: false,
            },
            AcpRegistryAgent {
                id: "goose-acp".to_string(),
                name: "Goose".to_string(),
                description: Some("Agent lokal open-source dengan ekstensi tool".to_string()),
                version: Some("1.2.0".to_string()),
                installed: true,
                enabled: true,
            },
            AcpRegistryAgent {
                id: "aider-acp".to_string(),
                name: "Aider ACP".to_string(),
                description: Some("Pair programming git-aware lewat ACP".to_string()),
                version: Some("0.82.0".to_string()),
                installed: false,
                enabled: false,
            },
        ]);

        self.store.upsert_project(ProjectShell {
            id: "proj-api".to_string(),
            title: "eggspire-api".to_string(),
            workspace_root: "/workspace/eggspire-api".to_string(),
            default_model_selection: None,
            archived_at: None,
        });
        self.store.upsert_project(ProjectShell {
            id: "proj-web".to_string(),
            title: "eggspire-web".to_string(),
            workspace_root: "/workspace/eggspire-web".to_string(),
            default_model_selection: None,
            archived_at: None,
        });
        self.active_project_id = Some("proj-api".to_string());

        let sample_diff = "\
diff --git a/src/auth/session.rs b/src/auth/session.rs
--- a/src/auth/session.rs
+++ b/src/auth/session.rs
@@ -14,7 +14,10 @@ pub fn verify_session(token: &str) -> Result<Session> {
-    let parsed = parse_legacy(token)?;
+    let parsed = parse_v2_token(token)?;
+    if parsed.is_expired() {
+        return Err(AuthError::Expired);
+    }
     Ok(parsed)
 }
diff --git a/src/routes/ws.rs b/src/routes/ws.rs
--- a/src/routes/ws.rs
+++ b/src/routes/ws.rs
@@ -42,4 +42,6 @@ pub async fn upgrade_ws(ticket: &str) -> Result<WsSocket> {
-    validate_ticket(ticket)?;
+    let claims = validate_ticket(ticket)?;
+    tracing::debug!(sid = %claims.session_id, \"ws upgraded\");
     Ok(open_socket())
 }
";
        let diffs = parse_unified_diff(sample_diff);
        let changed_files: Vec<ChangedFileStat> = diffs
            .iter()
            .map(|d| ChangedFileStat {
                path: d.path.clone(),
                additions: d.additions,
                deletions: d.deletions,
            })
            .collect();

        // 1. Thread needing approval ("Perlu kamu")
        self.store.upsert_thread_detail(ThreadDetailState {
            shell: ThreadShell {
                id: "t-auth".to_string(),
                project_id: "proj-api".to_string(),
                title: "Perbaiki refresh token WebSocket".to_string(),
                status: Some("waiting".to_string()),
                runtime_mode: "approval-required".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/fix-ws-refresh".to_string()),
                worktree_path: Some("/worktrees/fix-ws-refresh".to_string()),
                model_selection: ModelSelection::new("claudeAgent", "claude-sonnet-4-5"),
                pending_runtime_request: Some(PendingRuntimeRequestSummary {
                    id: "req-cargo-test".to_string(),
                    kind: "command".to_string(),
                }),
                changed_files_count: changed_files.len(),
                updated_at: Some("2 mnt lalu".to_string()),
                ..Default::default()
            },
            messages: vec![
                ThreadMessage {
                    id: "m1".to_string(),
                    role: MessageRole::User,
                    text: "Perbaiki refresh token WebSocket saat session habis di tengah stream.".to_string(),
                    timestamp: Some("14:04".to_string()),
                    streaming: false,
                },
                ThreadMessage {
                    id: "m2".to_string(),
                    role: MessageRole::Assistant,
                    text: "Sudah saya perbarui verifikasi token v2 di `src/auth/session.rs` dan logging upgrade di `src/routes/ws.rs`. Selanjutnya saya perlu izin menjalankan unit test auth.".to_string(),
                    timestamp: Some("14:05".to_string()),
                    streaming: false,
                },
            ],
            pending_approval: Some(PendingApproval {
                request_id: "req-cargo-test".to_string(),
                thread_id: "t-auth".to_string(),
                title: "Jalankan cargo test -p auth".to_string(),
                command: "cargo test -p auth -- --nocapture".to_string(),
                detail: Some("Diperlukan untuk verifikasi expiry token sebelum commit.".to_string()),
                kind: "command".to_string(),
                options: Vec::new(),
            }),
            changed_files: changed_files.clone(),
            checkpoints: vec![
                CheckpointEntry {
                    checkpoint_id: "cp-1".to_string(),
                    scope_id: "workspace".to_string(),
                    turn_count: 1,
                    label: "Turn 1 · Audit token parser".to_string(),
                    relative_time: "6 menit lalu".to_string(),
                },
                CheckpointEntry {
                    checkpoint_id: "cp-2".to_string(),
                    scope_id: "workspace".to_string(),
                    turn_count: 2,
                    label: "Turn 2 · Update session.rs & ws.rs".to_string(),
                    relative_time: "sekarang".to_string(),
                },
            ],
            diffs,
            diff_summary: Some("2 file diubah: validasi expiry token v2 dan logging session ID saat WebSocket upgrade.".to_string()),
            subagents: vec![SubagentSummary {
                id: "sub-1".to_string(),
                title: "Cek kompatibilitas klien lama".to_string(),
                status: "selesai".to_string(),
                model: "Claude Haiku 4.5".to_string(),
            }],
            ..Default::default()
        });

        // 2. Thread ready for review ("Siap direview")
        let review_diff = "\
diff --git a/src/ui/shortcuts.rs b/src/ui/shortcuts.rs
--- a/src/ui/shortcuts.rs
+++ b/src/ui/shortcuts.rs
@@ -1,4 +1,6 @@
-pub const SEARCH_KEY: &str = \"ctrl-p\";
+pub const SEARCH_KEY: &str = \"ctrl-k\";
+pub const NEW_THREAD_KEY: &str = \"n\";
";
        let review_diffs = parse_unified_diff(review_diff);
        self.store.upsert_thread_detail(ThreadDetailState {
            shell: ThreadShell {
                id: "t-shortcuts".to_string(),
                project_id: "proj-web".to_string(),
                title: "Rapikan shortcut keyboard Ctrl K".to_string(),
                status: Some("completed".to_string()),
                runtime_mode: "approval-required".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/shortcuts".to_string()),
                worktree_path: Some("/worktrees/shortcuts".to_string()),
                model_selection: ModelSelection::new("codex", "gpt-5.3-codex"),
                changed_files_count: 1,
                updated_at: Some("11 mnt lalu".to_string()),
                ..Default::default()
            },
            messages: vec![ThreadMessage {
                id: "m-rev-1".to_string(),
                role: MessageRole::Assistant,
                text: "Shortcut `Ctrl K` dan `N` sudah diseragamkan. Siap direview di halaman Diff.".to_string(),
                timestamp: Some("13:56".to_string()),
                streaming: false,
            }],
            pending_approval: None,
            changed_files: vec![ChangedFileStat {
                path: "src/ui/shortcuts.rs".to_string(),
                additions: 2,
                deletions: 1,
            }],
            checkpoints: vec![CheckpointEntry {
                checkpoint_id: "cp-rev-1".to_string(),
                scope_id: "workspace".to_string(),
                turn_count: 1,
                label: "Turn 1 · Update keymap".to_string(),
                relative_time: "sekarang".to_string(),
            }],
            diffs: review_diffs,
            diff_summary: Some("Menyamakan shortcut pencarian ke Ctrl K dan tambah shortcut N.".to_string()),
            subagents: Vec::new(),
            ..Default::default()
        });

        // 3. Running thread ("Sedang berjalan")
        self.store.upsert_thread_detail(ThreadDetailState {
            shell: ThreadShell {
                id: "t-sqlite".to_string(),
                project_id: "proj-api".to_string(),
                title: "Optimasi query indeks SQLite".to_string(),
                status: Some("running".to_string()),
                runtime_mode: "full-access".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/sqlite-index".to_string()),
                worktree_path: Some("/worktrees/sqlite-index".to_string()),
                model_selection: ModelSelection::new("claudeAgent", "claude-sonnet-4-5"),
                updated_at: Some("sedang berjalan".to_string()),
                ..Default::default()
            },
            messages: vec![ThreadMessage {
                id: "m-run-1".to_string(),
                role: MessageRole::Assistant,
                text: "Menganalisis rencana eksekusi EXPLAIN QUERY PLAN untuk tabel `threads` dan `events`...".to_string(),
                timestamp: Some("14:06".to_string()),
                streaming: true,
            }],
            ..Default::default()
        });

        // 4. Done today ("Sudah selesai hari ini")
        self.store.upsert_thread_detail(ThreadDetailState {
            shell: ThreadShell {
                id: "t-done".to_string(),
                project_id: "proj-web".to_string(),
                title: "Hapus telemetri PostHog dari server".to_string(),
                status: Some("completed".to_string()),
                runtime_mode: "approval-required".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/thin-server".to_string()),
                worktree_path: None,
                model_selection: ModelSelection::new("codex", "gpt-5.3-codex"),
                settled_at: Some("2026-12-11T06:10:00Z".to_string()),
                updated_at: Some("1 jam lalu".to_string()),
                ..Default::default()
            },
            messages: vec![ThreadMessage {
                id: "m-done-1".to_string(),
                role: MessageRole::Assistant,
                text: "AnalyticsService sudah dijadikan no-op dan seluruh test server lulus.".to_string(),
                timestamp: Some("13:10".to_string()),
                streaming: false,
            }],
            ..Default::default()
        });

        self.active_thread_id = Some("t-auth".to_string());
    }

    pub fn grouped_threads(&self) -> (Vec<ThreadShell>, Vec<ThreadShell>, Vec<ThreadShell>, Vec<ThreadShell>) {
        (
            self.store.threads_by_group(WorkStatusGroup::NeedsYou),
            self.store.threads_by_group(WorkStatusGroup::ReadyToReview),
            self.store.threads_by_group(WorkStatusGroup::Running),
            self.store.threads_by_group(WorkStatusGroup::Done),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        assert_eq!(parse_rfc3339_utc("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(parse_rfc3339_utc("2026-12-11T13:00:00+07:00"), parse_rfc3339_utc("2026-12-11T06:00:00.250Z"));
        assert_eq!(relative_time("kemarin"), "kemarin");
    }

    #[test]
    fn branch_and_title_helpers() {
        let b = branch_for_title("Perbaiki refresh token WebSocket!");
        assert!(b.starts_with("eggspire/perbaiki-refresh-token-websocket-"), "{b}");
        assert_eq!(title_from_text("\n  Tambah tes login \nlalu jalankan"), "Tambah tes login");
    }

    #[test]
    fn live_mode_sends_intents_instead_of_local_changes() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut state = AppState::new(ClientStateStore::new(), Some(tx));
        state.seed_realistic_workspace();
        state.live = true;
        state.open_thread("t-auth");
        let before = state.store.thread_detail("t-auth").unwrap().messages.len();
        state.main_composer = "lanjutkan".to_string();
        state.send_composer(false);
        assert_eq!(state.store.thread_detail("t-auth").unwrap().messages.len(), before);
        state.respond_approval("t-auth", "accept");
        state.set_permission_mode("auto-accept-edits");
        let intents: Vec<UiRpcIntent> = rx.try_iter().collect();
        assert!(intents.iter().any(|i| matches!(i, UiRpcIntent::WatchThread { thread_id } if thread_id == "t-auth")));
        assert!(intents.iter().any(|i| matches!(i, UiRpcIntent::SendMessage { text, .. } if text == "lanjutkan")));
        assert!(intents.iter().any(|i| matches!(i, UiRpcIntent::RespondApproval { request_id, decision, .. } if request_id == "req-cargo-test" && decision == "accept")));
        assert!(intents.iter().any(|i| matches!(i, UiRpcIntent::SetRuntimeMode { runtime_mode, .. } if runtime_mode == "auto-accept-edits")));

        // New task in live mode: form first, launch on send.
        assert!(state.create_new_thread().is_none());
        assert!(state.drafting_new_task);
        state.main_composer = "Tambah tes untuk parser token".to_string();
        state.send_composer(false);
        let intents: Vec<UiRpcIntent> = rx.try_iter().collect();
        let launch = intents.iter().find_map(|i| match i {
            UiRpcIntent::LaunchThread { title, branch, selection, .. } => Some((title.clone(), branch.clone(), selection.provider.clone())),
            _ => None,
        });
        let (title, branch, provider) = launch.expect("launch intent");
        assert_eq!(title, "Tambah tes untuk parser token");
        assert!(branch.unwrap().starts_with("eggspire/tambah-tes-untuk-parser-token-"));
        assert_eq!(provider, "claudeAgent");
        assert!(state.launch_pending);
        state.apply_ui_event(UiEvent::ThreadLaunched { thread_id: "t-sqlite".into() });
        assert_eq!(state.active_thread_id.as_deref(), Some("t-sqlite"));
        assert!(!state.drafting_new_task);
    }

    #[test]
    fn model_choices_come_from_server_providers() {
        let mut state = AppState::new(ClientStateStore::new(), None);
        state.seed_realistic_workspace();
        let choices = state.model_choices();
        assert!(choices.iter().any(|c| c.provider == "codex" && c.model == "gpt-5.3-codex"));
        // Kiro is not installed in the seed, so it is not offered.
        assert!(!choices.iter().any(|c| c.provider == "kiro"));
        state.selected_model_provider = "nope".into();
        state.ensure_model_choice();
        assert_eq!(state.selected_model_provider, choices[0].provider);
    }
}
