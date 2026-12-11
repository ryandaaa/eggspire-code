//! Headless GPUI UI Integration Tests for Eggspire Code.
//!
//! Renders the real `EggspireApp` inside a headless GPUI window via `#[gpui_kit::test]`,
//! dispatches real pointer clicks and keyboard shortcuts, and verifies all 5 screens
//! (Main, Thread, Split 520px, Diff, Providers, Settings), Light/Dark theme switching,
//! approval flow (Y/N/A), embedded Terminal drawer, and Ctrl K search palette.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{Focusable, TestAppContext, VisualTestContext};
use t3_client::ClientStateStore;
use t3_ui::{ActiveScreen, AppState, EggspireApp, ThemeMode};

fn mount_app(cx: &mut TestAppContext) -> (&mut VisualTestContext, gpui_kit::Entity<EggspireApp>) {
    cx.update(|cx| gpui_kit::init(cx));
    let (view, window_cx) = cx.add_window_view(|window, cx| {
        let mut state = AppState::new(ClientStateStore::new(), None);
        state.seed_realistic_workspace();
        EggspireApp::new(state, window, cx)
    });
    (window_cx, view)
}

#[gpui_kit::test]
async fn ui_e2e_full_five_screens_and_interactions(cx: &mut TestAppContext) {
    let (vcx, view) = mount_app(cx);
    vcx.update(|window, app| {
        window.render_frame(app);

        // 1. Starts on Main ("Daftar kerja") in Light theme
        assert!(window.try_find("btn-new-thread").is_some());
        assert!(window.try_find("thread-row-t-auth").is_some());

        // Running threads sit in the sidebar, the theme switch lives in Pengaturan
        assert!(window.try_find("running-t-sqlite").is_some());
        window.click("nav-settings", app);
        window.click("btn-settings-theme", app);
        assert_eq!(view.read(app).state.theme_mode, ThemeMode::Dark);
        window.click("btn-settings-theme", app);
        assert_eq!(view.read(app).state.theme_mode, ThemeMode::Light);
        window.click("nav-main", app);

        // Toggle collapsible "Sudah selesai hari ini"
        assert!(!view.read(app).state.done_today_expanded);
        window.click("toggle-done-today", app);
        assert!(view.read(app).state.done_today_expanded);
        assert!(window.try_find("thread-row-t-done").is_some());

        // 2. Open Thread screen ("Perbaiki refresh token WebSocket")
        window.click("thread-row-t-auth", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Thread);
        assert!(window.try_find("btn-allow-main").is_some());
        assert!(window.try_find("btn-always-main").is_some());
        assert!(window.try_find("btn-decline-main").is_some());

        // Approve pending request ("Izinkan Y")
        window.click("btn-allow-main", app);
        assert!(window.try_find("btn-allow-main").is_none());

        // Embedded Terminal drawer (Milestone 2), opened with T
        view.update(app, |this, _| this.state.toggle_terminal());
        window.render_frame(app);
        assert!(view.read(app).state.terminal_drawer_open);
        assert!(window.try_find("terminal-drawer").is_some());

        // 3. Open 520px Split view & close with ×
        window.click("btn-open-split", app);
        assert!(view.read(app).state.split_thread_id.is_some());
        assert!(window.try_find("btn-close-split").is_some());
        window.click("btn-close-split", app);
        assert!(view.read(app).state.split_thread_id.is_none());

        // 4. Open Diff screen, revert turn, accept & commit
        window.click("btn-open-diff", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Diff);
        assert!(window.try_find("btn-revert-turn").is_some());
        assert!(window.try_find("btn-accept-commit").is_some());
        window.click("btn-revert-turn", app);
        window.click("btn-accept-commit", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Main);

        // 5. Open Providers screen & install an ACP Registry agent
        window.click("nav-providers", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Providers);
        assert!(window.try_find("btn-acp-gemini-cli").is_some());
        window.click("btn-acp-gemini-cli", app);
        let gemini = view
            .read(app)
            .state
            .store
            .acp_agents()
            .into_iter()
            .find(|a| a.id == "gemini-cli")
            .unwrap();
        assert!(gemini.installed);
        window.click("btn-providers-back", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Main);

        // 6. Open Settings screen & trigger storage cleanup
        window.click("nav-settings", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Settings);
        assert!(window.try_find("btn-storage-cleanup").is_some());
        window.click("btn-storage-cleanup", app);
        assert_eq!(
            view.read(app).state.status_notice.as_deref(),
            Some("Pembersihan penyimpanan dijalankan")
        );
    });
}

#[gpui_kit::test]
async fn ui_e2e_keyboard_shortcuts_and_search_palette(cx: &mut TestAppContext) {
    let (vcx, view) = mount_app(cx);
    vcx.update(|window, app| {
        window.render_frame(app);
        let focus = view.read(app).focus_handle(app);
        window.focus(&focus, app);
        window.render_frame(app);

        // Ctrl K opens search palette; Esc closes it
        window.press("ctrl-k", app);
        assert!(view.read(app).state.search_palette_open);
        assert!(window.try_find("search-palette-overlay").is_some());
        window.press("escape", app);
        assert!(!view.read(app).state.search_palette_open);

        // Press 'n' on Main creates a new thread and enters Thread screen
        let before_count = view.read(app).state.store.threads().len();
        window.press("n", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Thread);
        assert_eq!(view.read(app).state.store.threads().len(), before_count + 1);

        // Press 'd' on Thread opens Diff screen; Esc returns to Thread
        window.press("d", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Diff);
        window.press("escape", app);
        assert_eq!(view.read(app).state.active_screen, ActiveScreen::Thread);
    });
}

/// Connected mode: a thread from the server, a fake bridge channel. Typing into the real
/// composer and pressing Enter sends `message.dispatch`; the approval buttons answer the
/// server's request; the new-task form launches a thread on its own branch.
#[gpui_kit::test]
async fn ui_e2e_live_composer_approval_and_new_task(cx: &mut TestAppContext) {
    use t3_proto::{ApprovalOption, ModelSelection, PendingApproval, ProjectShell, ThreadDetailState, ThreadShell};
    use t3_ui::UiRpcIntent;

    cx.update(|cx| gpui_kit::init(cx));
    let (tx, rx) = std::sync::mpsc::channel::<UiRpcIntent>();
    let store = ClientStateStore::new();
    store.upsert_project(ProjectShell {
        id: "project:repo".to_string(),
        title: "repo".to_string(),
        workspace_root: "/srv/repo".to_string(),
        ..Default::default()
    });
    let tid = "thread:project:repo:abc".to_string();
    store.upsert_thread_detail(ThreadDetailState {
        shell: ThreadShell {
            id: tid.clone(),
            project_id: "project:repo".to_string(),
            title: "Perbaiki login".to_string(),
            status: Some("waiting".to_string()),
            runtime_mode: "approval-required".to_string(),
            interaction_mode: "default".to_string(),
            branch: Some("eggspire/login".to_string()),
            worktree_path: Some("/srv/repo/.t3/worktrees/login".to_string()),
            model_selection: ModelSelection::new("kiro", "default"),
            ..Default::default()
        },
        pending_approval: Some(PendingApproval {
            request_id: "req-1".to_string(),
            title: "Write src/login.rs".to_string(),
            kind: "file-change".to_string(),
            thread_id: tid.clone(),
            command: String::new(),
            detail: None,
            options: vec![
                ApprovalOption { decision: "accept".to_string(), label: "Izinkan".to_string() },
                ApprovalOption { decision: "decline".to_string(), label: "Tolak".to_string() },
            ],
        }),
        loaded: true,
        ..Default::default()
    });

    let (view, vcx) = cx.add_window_view(|window, cx| {
        let mut state = AppState::new(store.clone(), Some(tx));
        state.live = true;
        EggspireApp::new(state, window, cx)
    });

    // Open the thread and type into the composer.
    vcx.update(|window, app| {
        window.render_frame(app);
        // A running thread is opened from the sidebar.
        window.click(gpui_kit::SharedString::from(format!("running-{tid}")), app);
        window.render_frame(app);
        assert_eq!(view.read(app).state.active_thread_id.as_deref(), Some(tid.as_str()));
    });
    let drained: Vec<_> = rx.try_iter().collect();
    assert!(drained.iter().any(|i| matches!(i, UiRpcIntent::WatchThread { thread_id } if thread_id == &tid)));

    vcx.update(|window, app| {
        view.update(app, |this, cx| this.main_input.update(cx, |s, cx| s.focus(window, cx)));
        window.render_frame(app);
        window.input("tolong cek tesnya juga", app);
        window.render_frame(app);
    });
    vcx.update(|window, app| {
        let typed = view.read(app).main_input.read(app).value().to_string();
        assert_eq!(typed, "tolong cek tesnya juga", "textarea value");
        assert_eq!(view.read(app).state.main_composer, "tolong cek tesnya juga");
        window.press("enter", app);
        window.render_frame(app);
    });
    vcx.update(|_window, app| {
        assert!(view.read(app).state.main_composer.is_empty());
        assert!(view.read(app).main_input.read(app).value().is_empty(), "composer cleared");
    });
    let sent: Vec<_> = rx.try_iter().collect();
    assert!(
        sent.iter().any(|i| matches!(i, UiRpcIntent::SendMessage { thread_id, text, .. }
            if thread_id == &tid && text == "tolong cek tesnya juga")),
        "{sent:?}"
    );

    // Allow answers the server's request; nothing local is faked.
    vcx.update(|window, app| {
        window.render_frame(app);
        window.click("btn-allow-main", app);
        window.render_frame(app);
    });
    let answered: Vec<_> = rx.try_iter().collect();
    assert!(answered.iter().any(|i| matches!(i, UiRpcIntent::RespondApproval { request_id, decision, .. }
        if request_id == "req-1" && decision == "accept")), "{answered:?}");

    // New task: the form opens, the first message launches the thread on a branch.
    vcx.update(|window, app| {
        window.click("nav-main", app);
        window.render_frame(app);
        window.click("btn-new-thread", app);
        window.render_frame(app);
        assert!(view.read(app).state.drafting_new_task);
        assert!(window.try_find("input-branch").is_some());
        view.update(app, |this, cx| this.main_input.update(cx, |s, cx| s.focus(window, cx)));
        window.input("tambah halaman profil", app);
    });
    vcx.update(|window, app| {
        window.press("enter", app);
        window.render_frame(app);
    });
    vcx.update(|_window, app| {
        assert!(view.read(app).state.launch_pending);
    });
    let launched: Vec<_> = rx.try_iter().collect();
    assert!(launched.iter().any(|i| matches!(i, UiRpcIntent::LaunchThread { project_id, text, branch: Some(b), provider, .. }
        if project_id == "project:repo" && text == "tambah halaman profil" && b.starts_with("eggspire/") && provider == "kiro")),
        "{launched:?}");
}
