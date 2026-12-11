use crate::theme::ThemeMode;
use std::sync::mpsc::Sender;
use t3_client::{ClientStateStore, TerminalBuffer};
use t3_proto::{
    AcpRegistryAgent, ChangedFileStat, CheckpointEntry, MessageRole, ModelSelection,
    PendingApproval, ProjectShell, ServerConfigSnapshot, ServerProvider, SubagentSummary,
    ThreadDetailState, ThreadMessage, ThreadShell, WorkStatusGroup, parse_unified_diff,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScreen {
    Main,
    Thread,
    Diff,
    Providers,
    Settings,
}

/// Outbound UI intents sent to the background async Tokio RPC worker when connected.
#[derive(Debug, Clone)]
pub enum UiRpcIntent {
    CreateThread {
        project_id: String,
        title: String,
        provider: String,
        model: String,
        runtime_mode: String,
    },
    SendMessage {
        thread_id: String,
        text: String,
    },
    RespondApproval {
        thread_id: String,
        request_id: String,
        decision: String,
    },
    StopThread {
        thread_id: String,
    },
    ForkThread {
        source_thread_id: String,
    },
    RollbackCheckpoint {
        thread_id: String,
        scope_id: String,
        checkpoint_id: String,
    },
    CommitThread {
        thread_id: String,
        cwd: String,
    },
    TerminalWrite {
        thread_id: String,
        data: String,
    },
    SearchAcpRegistry {
        query: String,
    },
    InstallAcpAgent {
        agent_id: String,
    },
    RunStorageCleanup,
    ConnectServer {
        url: String,
        token: String,
        is_tailscale: bool,
    },
}

/// Complete client UI state for Eggspire Code (Milestone 1 + Milestone 2).
pub struct AppState {
    pub theme_mode: ThemeMode,
    pub store: ClientStateStore,
    pub active_screen: ActiveScreen,
    pub active_thread_id: Option<String>,
    pub split_thread_id: Option<String>,
    pub active_project_id: Option<String>,

    // Main screen
    pub done_today_expanded: bool,

    // Thread / Split composer
    pub main_composer: String,
    pub split_composer: String,
    pub composer_history: Vec<String>,
    pub attached_images: Vec<String>,
    pub selected_model_provider: String,
    pub selected_model_name: String,
    pub permission_mode: String,

    // Diff screen
    pub selected_diff_file: Option<String>,
    pub selected_checkpoint_id: Option<String>,

    // Milestone 2 overlays & drawers
    pub search_palette_open: bool,
    pub search_query: String,
    pub terminal_drawer_open: bool,
    pub terminal_buffer: TerminalBuffer,
    pub terminal_input: String,
    pub subagents_open: bool,

    // Providers screen
    pub acp_search_query: String,
    pub local_acp_command: String,

    // Settings / Remote / Usage / Storage / Logs
    pub server_url: String,
    pub connection_label: String,
    pub is_tailscale: bool,
    pub usage_summary: String,
    pub storage_summary: String,
    pub logs: Vec<String>,
    pub status_notice: Option<String>,

    // Optional live RPC dispatch channel
    pub rpc_tx: Option<Sender<UiRpcIntent>>,
}

impl AppState {
    pub fn new(store: ClientStateStore, rpc_tx: Option<Sender<UiRpcIntent>>) -> Self {
        let mut term = TerminalBuffer::new(96, 18);
        term.feed(b"$ git status -sb\r\n## eggspire/refactor-auth\r\n M src/auth.rs\r\n M src/session.rs\r\n");
        Self {
            theme_mode: ThemeMode::Light,
            store,
            active_screen: ActiveScreen::Main,
            active_thread_id: None,
            split_thread_id: None,
            active_project_id: None,
            done_today_expanded: false,
            main_composer: String::new(),
            split_composer: String::new(),
            composer_history: Vec::new(),
            attached_images: Vec::new(),
            selected_model_provider: "claudeAgent".to_string(),
            selected_model_name: "Claude Sonnet 4.5".to_string(),
            permission_mode: "approval-required".to_string(),
            selected_diff_file: None,
            selected_checkpoint_id: None,
            search_palette_open: false,
            search_query: String::new(),
            terminal_drawer_open: false,
            terminal_buffer: term,
            terminal_input: String::new(),
            subagents_open: false,
            acp_search_query: String::new(),
            local_acp_command: String::new(),
            server_url: "http://127.0.0.1:3773".to_string(),
            connection_label: "Lokal · terhubung".to_string(),
            is_tailscale: false,
            usage_summary: "Hari ini: 184.200 token · Claude Sonnet 4.5 (72%), Codex (28%)".to_string(),
            storage_summary: "Database SQLite: 14,8 MB · 3 worktree aktif · 0 lampiran yatim".to_string(),
            logs: vec![
                "14:02:11  server terhubung (orchestration v2)".to_string(),
                "14:02:12  provider bawaan aktif: Claude, Codex, Kiro".to_string(),
                "14:03:04  subscribeShell snapshot dimuat".to_string(),
            ],
            status_notice: None,
            rpc_tx,
        }
    }

    pub fn emit(&self, intent: UiRpcIntent) {
        if let Some(tx) = &self.rpc_tx {
            let _ = tx.send(intent);
        }
    }

    pub fn open_thread(&mut self, thread_id: &str) {
        self.active_thread_id = Some(thread_id.to_string());
        self.active_screen = ActiveScreen::Thread;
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
        }
    }

    pub fn open_split(&mut self, thread_id: &str) {
        if self.active_thread_id.as_deref() == Some(thread_id) {
            // Pick another running or available thread for split
            let alt = self
                .store
                .threads()
                .into_iter()
                .find(|t| t.id != thread_id && !t.archived)
                .map(|t| t.id);
            self.split_thread_id = alt;
        } else {
            self.split_thread_id = Some(thread_id.to_string());
        }
        if self.active_thread_id.is_none() {
            self.active_thread_id = Some(thread_id.to_string());
        }
        self.active_screen = ActiveScreen::Thread;
    }

    pub fn close_split(&mut self) {
        self.split_thread_id = None;
    }

    pub fn open_diff(&mut self) {
        if let Some(tid) = &self.active_thread_id {
            if let Some(detail) = self.store.thread_detail(tid) {
                if self.selected_diff_file.is_none() {
                    self.selected_diff_file = detail.changed_files.first().map(|f| f.path.clone());
                }
            }
            self.active_screen = ActiveScreen::Diff;
        }
    }

    pub fn create_new_thread(&mut self) -> String {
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
                project_id: project_id.clone(),
                title: title.clone(),
                status: Some("idle".to_string()),
                runtime_mode: self.permission_mode.clone(),
                interaction_mode: "default".to_string(),
                branch: Some(format!("eggspire/task-{count}")),
                worktree_path: Some(format!("/worktrees/task-{count}")),
                model_selection: ModelSelection {
                    provider: self.selected_model_provider.clone(),
                    model: self.selected_model_name.clone(),
                    provider_instance_id: None,
                },
                updated_at: Some("baru saja".to_string()),
                ..Default::default()
            },
            ..Default::default()
        };
        self.store.upsert_thread_detail(detail);
        self.emit(UiRpcIntent::CreateThread {
            project_id,
            title,
            provider: self.selected_model_provider.clone(),
            model: self.selected_model_name.clone(),
            runtime_mode: self.permission_mode.clone(),
        });
        self.open_thread(&id);
        id
    }

    pub fn send_composer(&mut self, is_split: bool) {
        let target_id = if is_split {
            self.split_thread_id.clone()
        } else {
            self.active_thread_id.clone()
        };
        let Some(tid) = target_id else { return };
        let text = if is_split {
            std::mem::take(&mut self.split_composer)
        } else {
            std::mem::take(&mut self.main_composer)
        };
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.composer_history.push(trimmed.clone());
        if let Some(mut detail) = self.store.thread_detail(&tid) {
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
        self.emit(UiRpcIntent::SendMessage {
            thread_id: tid,
            text: trimmed,
        });
    }

    pub fn respond_approval(&mut self, thread_id: &str, decision: &str) {
        if let Some(mut detail) = self.store.thread_detail(thread_id) {
            if let Some(req) = detail.pending_approval.take() {
                detail.shell.has_pending_approval = false;
                let label = match decision {
                    "accept" => "Diizinkan sekali",
                    "acceptForSession" => "Selalu diizinkan di sesi ini",
                    _ => "Ditolak",
                };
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
                self.store.upsert_thread_detail(detail);
                self.status_notice = Some(format!("{label} ({})", req.title));
                self.emit(UiRpcIntent::RespondApproval {
                    thread_id: thread_id.to_string(),
                    request_id: req.request_id,
                    decision: decision.to_string(),
                });
            }
        }
    }

    pub fn rollback_active_turn(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        if let Some(mut detail) = self.store.thread_detail(&tid) {
            let cp_id = self
                .selected_checkpoint_id
                .clone()
                .or_else(|| detail.checkpoints.last().map(|c| c.checkpoint_id.clone()))
                .unwrap_or_else(|| "cp-1".to_string());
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
            self.emit(UiRpcIntent::RollbackCheckpoint {
                thread_id: tid,
                scope_id: "workspace".to_string(),
                checkpoint_id: cp_id,
            });
        }
    }

    pub fn accept_and_commit(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        if let Some(mut detail) = self.store.thread_detail(&tid) {
            let cwd = detail
                .shell
                .worktree_path
                .clone()
                .unwrap_or_else(|| ".".to_string());
            detail.shell.status = Some("completed".to_string());
            detail.shell.settled = true;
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
            self.emit(UiRpcIntent::CommitThread {
                thread_id: tid,
                cwd,
            });
        }
    }

    pub fn fork_active_thread(&mut self) {
        let Some(source_id) = self.active_thread_id.clone() else {
            return;
        };
        if let Some(mut detail) = self.store.thread_detail(&source_id) {
            let new_id = format!("fork-{}", t3_proto::commands::new_id());
            detail.shell.id = new_id.clone();
            detail.shell.title = format!("{} (fork)", detail.shell.title);
            detail.shell.status = Some("idle".to_string());
            self.store.upsert_thread_detail(detail);
            self.status_notice = Some("Thread di-fork".to_string());
            self.emit(UiRpcIntent::ForkThread {
                source_thread_id: source_id,
            });
            self.open_thread(&new_id);
        }
    }

    pub fn stop_active_thread(&mut self) {
        let Some(tid) = self.active_thread_id.clone() else {
            return;
        };
        if let Some(mut detail) = self.store.thread_detail(&tid) {
            detail.shell.status = Some("idle".to_string());
            self.store.upsert_thread_detail(detail);
            self.status_notice = Some("Run dihentikan".to_string());
            self.emit(UiRpcIntent::StopThread { thread_id: tid });
        }
    }

    pub fn cycle_permission_mode(&mut self) {
        self.permission_mode = match self.permission_mode.as_str() {
            "approval-required" => "full-access".to_string(),
            "full-access" => "read-only".to_string(),
            _ => "approval-required".to_string(),
        };
    }

    pub fn cycle_model(&mut self) {
        let next = match (
            self.selected_model_provider.as_str(),
            self.selected_model_name.as_str(),
        ) {
            ("claudeAgent", _) => ("codex", "GPT-5.3 Codex"),
            ("codex", _) => ("kiro", "Kiro Default"),
            _ => ("claudeAgent", "Claude Sonnet 4.5"),
        };
        self.selected_model_provider = next.0.to_string();
        self.selected_model_name = next.1.to_string();
    }

    pub fn run_terminal_command(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        self.terminal_buffer
            .feed(format!("$ {trimmed}\r\n").as_bytes());
        if let Some(tid) = self.active_thread_id.clone() {
            self.emit(UiRpcIntent::TerminalWrite {
                thread_id: tid,
                data: format!("{trimmed}\n"),
            });
        }
    }

    pub fn toggle_acp_agent_install(&mut self, agent_id: &str) {
        let mut agents = self.store.acp_agents();
        for a in &mut agents {
            if a.id == agent_id {
                a.installed = !a.installed;
                self.status_notice = Some(if a.installed {
                    format!("{} dipasang dari ACP Registry", a.name)
                } else {
                    format!("{} dihapus", a.name)
                });
                if a.installed {
                    self.emit(UiRpcIntent::InstallAcpAgent {
                        agent_id: agent_id.to_string(),
                    });
                }
            }
        }
        self.store.set_acp_agents(agents);
    }

    /// Populate realistic multi-repo, multi-thread workspace data matching all 5 mockups.
    pub fn seed_realistic_workspace(&mut self) {
        self.store.set_config(ServerConfigSnapshot {
            providers: vec![
                ServerProvider {
                    instance_id: "claudeAgent".to_string(),
                    driver: "claudeAgent".to_string(),
                    display_name: Some("Claude".to_string()),
                    enabled: true,
                    installed: true,
                    status: "ready".to_string(),
                    auth: t3_proto::ProviderAuthStatus { status: "authenticated".to_string(), label: Some("Terhubung · Pro".to_string()), ..Default::default() },
                    message: None,
                    version: Some("1.0.32".to_string()),
                    models: Vec::new(),
                },
                ServerProvider {
                    instance_id: "codex".to_string(),
                    driver: "codex".to_string(),
                    display_name: Some("Codex".to_string()),
                    enabled: true,
                    installed: true,
                    status: "ready".to_string(),
                    auth: t3_proto::ProviderAuthStatus { status: "authenticated".to_string(), label: Some("Terhubung · Plus".to_string()), ..Default::default() },
                    message: None,
                    version: Some("0.98.0".to_string()),
                    models: Vec::new(),
                },
                ServerProvider {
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
        });
        self.store.upsert_project(ProjectShell {
            id: "proj-web".to_string(),
            title: "eggspire-web".to_string(),
            workspace_root: "/workspace/eggspire-web".to_string(),
            default_model_selection: None,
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
                status: Some("awaiting_approval".to_string()),
                runtime_mode: "approval-required".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/fix-ws-refresh".to_string()),
                worktree_path: Some("/worktrees/fix-ws-refresh".to_string()),
                model_selection: ModelSelection {
                    provider: "claudeAgent".to_string(),
                    model: "Claude Sonnet 4.5".to_string(),
                    provider_instance_id: None,
                },
                has_pending_approval: true,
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
            }),
            changed_files: changed_files.clone(),
            checkpoints: vec![
                CheckpointEntry {
                    checkpoint_id: "cp-1".to_string(),
                    scope_id: "workspace".to_string(),
                    turn_count: 1,
                    label: "Turn 1 · Audit token parser".to_string(),
                    relative_time: "14:04".to_string(),
                },
                CheckpointEntry {
                    checkpoint_id: "cp-2".to_string(),
                    scope_id: "workspace".to_string(),
                    turn_count: 2,
                    label: "Turn 2 · Update session.rs & ws.rs".to_string(),
                    relative_time: "14:05".to_string(),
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
                status: Some("ready".to_string()),
                runtime_mode: "approval-required".to_string(),
                interaction_mode: "default".to_string(),
                branch: Some("eggspire/shortcuts".to_string()),
                worktree_path: Some("/worktrees/shortcuts".to_string()),
                model_selection: ModelSelection {
                    provider: "codex".to_string(),
                    model: "GPT-5.3 Codex".to_string(),
                    provider_instance_id: None,
                },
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
                relative_time: "13:56".to_string(),
            }],
            diffs: review_diffs,
            diff_summary: Some("Menyamakan shortcut pencarian ke Ctrl K dan tambah shortcut N.".to_string()),
            subagents: Vec::new(),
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
                model_selection: ModelSelection {
                    provider: "claudeAgent".to_string(),
                    model: "Claude Sonnet 4.5".to_string(),
                    provider_instance_id: None,
                },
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
                model_selection: ModelSelection {
                    provider: "codex".to_string(),
                    model: "GPT-5.3 Codex".to_string(),
                    provider_instance_id: None,
                },
                settled: true,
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
