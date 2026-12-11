use crate::state::{ActiveScreen, AppState};
use crate::theme::{EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{
    diff_screen::render_diff_screen,
    main_screen::render_main_screen,
    providers_screen::render_providers_screen,
    settings_screen::{render_search_palette, render_settings_screen},
    thread_screen::render_thread_screen,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, TestSupportExt, Window, div, px,
};
use std::time::Duration;

/// Which text field an input entity feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    MainComposer,
    SplitComposer,
    Search,
    Terminal,
    AcpSearch,
    Pairing,
    ProjectPath,
    Branch,
}

pub struct EggspireApp {
    pub state: AppState,
    focus_handle: FocusHandle,
    pub main_input: Entity<TextareaState>,
    pub split_input: Entity<TextareaState>,
    pub search_input: Entity<InputState>,
    pub terminal_input: Entity<InputState>,
    pub acp_search_input: Entity<InputState>,
    pub pairing_input: Entity<InputState>,
    pub project_path_input: Entity<InputState>,
    pub branch_input: Entity<InputState>,
    pub main_scroll: ScrollHandle,
    pub split_scroll: ScrollHandle,
    last_message_counts: (usize, usize),
    last_notice: (Option<String>, std::time::Instant),
    _subscriptions: Vec<Subscription>,
    main_hint_short: bool,
}

impl EggspireApp {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let main_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Lanjutkan perintah. @ untuk file, / untuk command")
                .submit_on_enter(true)
        });
        let split_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Lanjutkan perintah")
                .submit_on_enter(true)
        });
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Cari thread, branch…"));
        let terminal_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Perintah terminal, Enter jalankan"));
        let acp_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Cari agen di ACP Registry"));
        let pairing_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Tempel Pairing URL dari t3 serve")
                .masked(true)
        });
        let project_path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("/home/kamu/proyek/repo"));
        let branch_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Branch baru (kosong: dari judul)")
        });

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&main_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::MainComposer, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&split_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::SplitComposer, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&search_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::Search, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&terminal_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::Terminal, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&acp_search_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::AcpSearch, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&pairing_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::Pairing, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&project_path_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::ProjectPath, ev, window, cx)
        }));
        subs.push(cx.subscribe_in(&branch_input, window, |this, _, ev, window, cx| {
            this.on_input(Field::Branch, ev, window, cx)
        }));

        // Live mode: repaint when the store changes and apply bridge events.
        if state.rpc_tx.is_some() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(120)).await;
                    if this.update(cx, |app, cx| app.poll(cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        Self {
            state,
            focus_handle: cx.focus_handle(),
            main_input,
            main_hint_short: false,
            split_input,
            search_input,
            terminal_input,
            acp_search_input,
            pairing_input,
            project_path_input,
            branch_input,
            main_scroll: ScrollHandle::new(),
            split_scroll: ScrollHandle::new(),
            last_message_counts: (0, 0),
            last_notice: (None, std::time::Instant::now()),
            _subscriptions: subs,
        }
    }

    /// Drains bridge events and repaints when the store moved on.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;
        let events: Vec<_> = match &self.state.ui_rx {
            Some(rx) => rx.try_iter().collect(),
            None => Vec::new(),
        };
        for ev in events {
            dirty |= self.state.apply_ui_event(ev);
        }
        let version = self.state.store.version();
        if version != self.state.seen_store_version {
            self.state.seen_store_version = version;
            if self.state.live {
                self.state.ensure_model_choice();
                if self.state.active_project_id.is_none() {
                    self.state.active_project_id =
                        self.state.store.projects().first().map(|p| p.id.clone());
                }
            }
            dirty = true;
        }
        // Notices fade after a few seconds.
        if self.state.status_notice != self.last_notice.0 {
            self.last_notice = (self.state.status_notice.clone(), std::time::Instant::now());
        } else if self.state.status_notice.is_some()
            && self.last_notice.1.elapsed() > Duration::from_secs(7)
        {
            self.state.status_notice = None;
            self.last_notice.0 = None;
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    fn on_input(&mut self, field: Field, ev: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            InputEvent::Change => {
                match field {
                    Field::MainComposer => {
                        self.state.main_composer = self.main_input.read(cx).value().to_string()
                    }
                    Field::SplitComposer => {
                        self.state.split_composer = self.split_input.read(cx).value().to_string()
                    }
                    Field::Search => {
                        self.state.search_query = self.search_input.read(cx).value().to_string()
                    }
                    Field::Terminal => {
                        self.state.terminal_input = self.terminal_input.read(cx).value().to_string()
                    }
                    Field::AcpSearch => {
                        self.state.acp_search_query =
                            self.acp_search_input.read(cx).value().to_string()
                    }
                    Field::Pairing => {
                        self.state.pairing_input = self.pairing_input.read(cx).value().to_string()
                    }
                    Field::ProjectPath => {
                        self.state.new_project_path =
                            self.project_path_input.read(cx).value().to_string()
                    }
                    Field::Branch => {
                        self.state.new_task_branch = self.branch_input.read(cx).value().to_string()
                    }
                }
                cx.notify();
            }
            InputEvent::PressEnter { shift, .. } => {
                if *shift && matches!(field, Field::MainComposer | Field::SplitComposer) {
                    return;
                }
                match field {
                    Field::MainComposer => self.send(false, window, cx),
                    Field::SplitComposer => self.send(true, window, cx),
                    Field::Search => {
                        if let Some(first) = self.state.search_results().first().cloned() {
                            self.open_from_search(&first.id, window, cx);
                        }
                    }
                    Field::Terminal => {
                        let cmd = std::mem::take(&mut self.state.terminal_input);
                        self.state.run_terminal_command(&cmd);
                        self.terminal_input.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    Field::AcpSearch => self.state.search_acp(),
                    Field::Pairing => self.pair(window, cx),
                    Field::ProjectPath => self.add_project(window, cx),
                    Field::Branch => {
                        self.main_input.update(cx, |s, cx| s.focus(window, cx));
                    }
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Sends the main or split composer and clears the field once the text was taken.
    pub fn send(&mut self, is_split: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.state.send_composer(is_split);
        if is_split {
            if self.state.split_composer.is_empty() {
                self.split_input.update(cx, |s, cx| s.set_value("", window, cx));
            }
        } else if self.state.main_composer.is_empty() {
            self.main_input.update(cx, |s, cx| s.set_value("", window, cx));
            self.branch_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.pair_from_input();
        if !self.state.pairing_input.is_empty() {
            self.state.pairing_input.clear();
            self.pairing_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn add_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.add_project_from_input();
        if !self.state.new_project_path.trim().is_empty() {
            self.state.new_project_path.clear();
            self.project_path_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn open_from_search(&mut self, thread_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.search_palette_open = false;
        self.state.search_query.clear();
        self.search_input.update(cx, |s, cx| s.set_value("", window, cx));
        self.state.open_thread(thread_id);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.create_new_thread();
        if self.state.drafting_new_task {
            self.main_input.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    pub fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.search_palette_open = !self.state.search_palette_open;
        if self.state.search_palette_open {
            self.search_input.update(cx, |s, cx| s.focus(window, cx));
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        // A text field has focus when the root itself is not focused.
        let typing = !self.focus_handle.is_focused(window);

        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("k") {
            self.toggle_search(window, cx);
            return;
        }

        if key == "escape" {
            if self.state.search_palette_open {
                self.state.search_palette_open = false;
            } else if typing {
                // First Escape leaves the text field so single-key shortcuts work again.
            } else if self.state.split_thread_id.is_some() {
                self.state.close_split();
            } else if self.state.active_screen == ActiveScreen::Diff {
                self.state.active_screen = ActiveScreen::Thread;
            } else {
                self.state.drafting_new_task = false;
                self.state.active_screen = ActiveScreen::Main;
            }
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }

        if (mods.control || mods.platform) && key == "enter" {
            self.send(false, window, cx);
            return;
        }

        if typing || mods.control || mods.platform || mods.alt {
            return;
        }

        match self.state.active_screen {
            ActiveScreen::Main => {
                if key.eq_ignore_ascii_case("n") {
                    self.new_task(window, cx);
                }
            }
            ActiveScreen::Thread => {
                if key.eq_ignore_ascii_case("d") {
                    self.state.open_diff();
                } else if key.eq_ignore_ascii_case("y") {
                    self.state.respond_approval_shortcut("accept");
                } else if key.eq_ignore_ascii_case("a") {
                    self.state.respond_approval_shortcut("acceptForSession");
                } else if key.eq_ignore_ascii_case("n") {
                    self.state.respond_approval_shortcut("decline");
                } else if key.eq_ignore_ascii_case("t") {
                    self.state.toggle_terminal();
                } else if key == "enter" || key.eq_ignore_ascii_case("i") {
                    self.main_input.update(cx, |s, cx| s.focus(window, cx));
                }
                cx.notify();
            }
            ActiveScreen::Diff => {
                if key.eq_ignore_ascii_case("u") {
                    self.state.rollback_active_turn();
                } else if key.eq_ignore_ascii_case("c") {
                    self.state.accept_and_commit();
                }
                cx.notify();
            }
            ActiveScreen::Providers | ActiveScreen::Settings => {}
        }
    }

    /// Keeps the message lists pinned to the newest message when new ones arrive.
    fn follow_new_messages(&mut self) {
        let count = |id: &Option<String>| {
            id.as_ref()
                .and_then(|t| self.state.store.thread_detail(t))
                .map(|d| d.messages.len() + usize::from(d.pending_approval.is_some()))
                .unwrap_or(0)
        };
        let main = count(&self.state.active_thread_id);
        let split = count(&self.state.split_thread_id);
        if main != self.last_message_counts.0 {
            self.main_scroll.scroll_to_bottom();
        }
        if split != self.last_message_counts.1 {
            self.split_scroll.scroll_to_bottom();
        }
        self.last_message_counts = (main, split);
    }
}

impl Focusable for EggspireApp {
    fn focus_handle(&self, _cx: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EggspireApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = EggspireTheme::for_mode(self.state.theme_mode);
        self.follow_new_messages();

        // With a split open the left composer is narrow, so its hint is short.
        let short = self.state.split_thread_id.is_some();
        if short != self.main_hint_short {
            self.main_hint_short = short;
            let hint = if short {
                "Lanjutkan perintah"
            } else {
                "Lanjutkan perintah. @ untuk file, / untuk command"
            };
            self.main_input.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        }

        let body = match self.state.active_screen {
            ActiveScreen::Main => render_main_screen(self, &theme, cx),
            ActiveScreen::Thread => render_thread_screen(self, &theme, cx),
            ActiveScreen::Diff => render_diff_screen(self, &theme, cx),
            ActiveScreen::Providers => render_providers_screen(self, &theme, cx),
            ActiveScreen::Settings => render_settings_screen(self, &theme, cx),
        };

        let sidebar = crate::views::kit::sidebar(self, &theme, cx);
        let mut root = div()
            .id("eggspire-root")
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .p(px(PANEL_GAP))
            .bg(theme.canvas_bg)
            .text_color(theme.text)
            .font_family(FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(sidebar)
            .child(div().flex_1().min_w(px(0.0)).h_full().child(body));

        if let Some(notice) = self.state.status_notice.clone() {
            root = root.child(
                div()
                    .id("status-toast")
                    .absolute()
                    .bottom(px(PANEL_GAP + 10.0))
                    .right(px(PANEL_GAP + 14.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .bg(theme.btn_primary_bg)
                    .text_color(theme.btn_primary_fg)
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.status_notice = None;
                        cx.notify();
                    }))
                    .child(notice)
                    .test_support(),
            );
        }

        if self.state.search_palette_open {
            root = root.child(render_search_palette(self, &theme, cx));
        }

        root.test_support()
    }
}
