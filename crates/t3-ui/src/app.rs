use crate::state::{ActiveScreen, AppState};
use crate::theme::{EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{
    diff_screen::render_diff_screen,
    main_screen::render_main_screen,
    providers_screen::render_providers_screen,
    settings_screen::{render_search_palette, render_settings_screen},
    thread_screen::render_thread_screen,
};
use gpui_kit::{
    Context, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Styled, TestSupportExt, Window, div, px,
};

pub struct EggspireApp {
    pub state: AppState,
    focus_handle: FocusHandle,
}

impl EggspireApp {
    pub fn new(state: AppState, cx: &mut Context<Self>) -> Self {
        Self {
            state,
            focus_handle: cx.focus_handle(),
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;

        // Global Ctrl/Cmd + K opens search palette
        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("k") {
            self.state.search_palette_open = !self.state.search_palette_open;
            cx.notify();
            return;
        }

        // Escape closes search palette, split panel, or returns to Main
        if key == "escape" {
            if self.state.search_palette_open {
                self.state.search_palette_open = false;
            } else if self.state.split_thread_id.is_some() {
                self.state.close_split();
            } else if self.state.active_screen == ActiveScreen::Diff {
                self.state.active_screen = ActiveScreen::Thread;
            } else {
                self.state.active_screen = ActiveScreen::Main;
            }
            cx.notify();
            return;
        }

        // Ctrl/Cmd + Enter dispatches composer message
        if (mods.control || mods.platform) && key == "enter" {
            self.state.send_composer(false);
            cx.notify();
            return;
        }

        if mods.control || mods.platform || mods.alt {
            return;
        }

        // Screen-scoped single-key shortcuts matching mockups
        match self.state.active_screen {
            ActiveScreen::Main => {
                if key.eq_ignore_ascii_case("n") {
                    self.state.create_new_thread();
                    cx.notify();
                }
            }
            ActiveScreen::Thread => {
                if key.eq_ignore_ascii_case("d") {
                    self.state.open_diff();
                    cx.notify();
                } else if key.eq_ignore_ascii_case("y") {
                    if let Some(tid) = self.state.active_thread_id.clone() {
                        self.state.respond_approval(&tid, "accept");
                        cx.notify();
                    }
                } else if key.eq_ignore_ascii_case("a") {
                    if let Some(tid) = self.state.active_thread_id.clone() {
                        self.state.respond_approval(&tid, "acceptForSession");
                        cx.notify();
                    }
                } else if key.eq_ignore_ascii_case("n") {
                    if let Some(tid) = self.state.active_thread_id.clone() {
                        self.state.respond_approval(&tid, "decline");
                        cx.notify();
                    }
                } else if key.eq_ignore_ascii_case("t") {
                    self.state.terminal_drawer_open = !self.state.terminal_drawer_open;
                    cx.notify();
                }
            }
            ActiveScreen::Diff => {
                if key.eq_ignore_ascii_case("u") {
                    self.state.rollback_active_turn();
                    cx.notify();
                } else if key.eq_ignore_ascii_case("c") {
                    self.state.accept_and_commit();
                    cx.notify();
                }
            }
            ActiveScreen::Providers | ActiveScreen::Settings => {}
        }
    }
}

impl Focusable for EggspireApp {
    fn focus_handle(&self, _cx: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EggspireApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = EggspireTheme::for_mode(self.state.theme_mode);

        let body = match self.state.active_screen {
            ActiveScreen::Main => render_main_screen(self, &theme, cx),
            ActiveScreen::Thread => render_thread_screen(self, &theme, cx),
            ActiveScreen::Diff => render_diff_screen(self, &theme, cx),
            ActiveScreen::Providers => render_providers_screen(self, &theme, cx),
            ActiveScreen::Settings => render_settings_screen(self, &theme, cx),
        };

        let mut root = div()
            .id("eggspire-root")
            .relative()
            .size_full()
            .p(px(PANEL_GAP))
            .bg(theme.canvas_bg)
            .text_color(theme.text)
            .font_family(FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(body);

        if self.state.search_palette_open {
            root = root.child(render_search_palette(self, &theme, cx));
        }

        root.test_support()
    }
}
