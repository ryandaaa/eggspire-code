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
    let (view, window_cx) = cx.add_window_view(|_window, cx| {
        let mut state = AppState::new(ClientStateStore::new(), None);
        state.seed_realistic_workspace();
        EggspireApp::new(state, cx)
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

        // Toggle Light -> Dark theme
        window.click("btn-theme-toggle", app);
        assert_eq!(view.read(app).state.theme_mode, ThemeMode::Dark);
        window.click("btn-theme-toggle", app);
        assert_eq!(view.read(app).state.theme_mode, ThemeMode::Light);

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

        // Toggle embedded Terminal drawer (Milestone 2)
        window.click("btn-toggle-terminal", app);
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
