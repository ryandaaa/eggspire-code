use crate::theme::zpx;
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
    Animation, AnimationExt, AppContext, SharedString, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, TestSupportExt, Window, div, px,
};
use std::time::Duration;

/// A panel edge being dragged to resize it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    Sidebar,
    Inspector,
}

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
    pub drag: Option<Drag>,
    /// Sidebar width actually drawn this frame; eases toward the target on collapse/expand.
    sidebar_visual: f32,
    /// Same for the right panel; read by the thread and diff screens.
    pub inspector_visual: f32,
    inspector_frame: Option<std::time::Instant>,
    sidebar_frame: Option<std::time::Instant>,
    applied_theme: Option<crate::theme::ThemeMode>,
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
            drag: None,
            sidebar_visual: crate::theme::SIDEBAR_WIDTH,
            inspector_visual: 360.0,
            inspector_frame: None,
            sidebar_frame: None,
            applied_theme: None,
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
                        self.state.main_composer = self.main_input.read(cx).value().to_string();
                        self.state.completion_sel = 0;
                        self.state.request_file_search();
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
                    Field::MainComposer => {
                        if self.state.completion_items().is_empty() {
                            self.send(false, window, cx)
                        } else {
                            let sel = self.state.completion_sel;
                            self.pick_completion(sel, window, cx)
                        }
                    }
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
        // From the work list the first message starts a new task.
        if !is_split
            && self.state.active_screen == ActiveScreen::Main
            && !self.state.main_composer.trim().is_empty()
        {
            self.state.create_new_thread();
        }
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

    pub fn pick_completion(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.state.apply_completion(idx) {
            self.state.main_composer = text.clone();
            self.state.completion_sel = 0;
            self.main_input.update(cx, |s, cx| {
                s.set_value(text, window, cx);
                s.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// The "+" button: starts an `@` file mention in the prompt.
    pub fn start_file_mention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = self.state.main_composer.clone();
        if !text.is_empty() && !text.ends_with(char::is_whitespace) {
            text.push(' ');
        }
        text.push('@');
        self.state.main_composer = text.clone();
        self.state.request_file_search();
        self.main_input.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.focus(window, cx);
        });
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

        if mods.control || mods.platform {
            let z = crate::theme::zoom();
            match key {
                "=" | "+" => {
                    crate::theme::set_zoom(z + 0.1);
                    cx.notify();
                    return;
                }
                "-" => {
                    crate::theme::set_zoom(z - 0.1);
                    cx.notify();
                    return;
                }
                "0" => {
                    crate::theme::set_zoom(1.0);
                    cx.notify();
                    return;
                }
                "b" => {
                    if mods.shift {
                        self.state.inspector_collapsed = !self.state.inspector_collapsed;
                    } else {
                        self.state.sidebar_collapsed = !self.state.sidebar_collapsed;
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        let items = self.state.completion_items().len();
        if typing && items > 0 && self.state.active_screen != ActiveScreen::Main || (typing && items > 0) {
            match key {
                "down" => {
                    self.state.completion_sel = (self.state.completion_sel + 1) % items;
                    cx.notify();
                    return;
                }
                "up" => {
                    self.state.completion_sel = (self.state.completion_sel + items - 1) % items;
                    cx.notify();
                    return;
                }
                "tab" => {
                    let sel = self.state.completion_sel;
                    self.pick_completion(sel, window, cx);
                    return;
                }
                _ => {}
            }
        }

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
        if self.applied_theme != Some(self.state.theme_mode) {
            // The input components read the kit's own theme, so it must follow ours.
            let mode = match self.state.theme_mode {
                crate::theme::ThemeMode::Light => gpui_kit::component::ThemeMode::Light,
                crate::theme::ThemeMode::Dark => gpui_kit::component::ThemeMode::Dark,
            };
            gpui_kit::component::Theme::change(mode, None, cx);
            self.applied_theme = Some(self.state.theme_mode);
        }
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

        let inspector_target =
            if self.state.inspector_collapsed { 56.0 } else { self.state.inspector_width };
        let now = std::time::Instant::now();
        let dt = self.inspector_frame.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.0).min(0.05);
        if self.drag == Some(Drag::Inspector) || (self.inspector_visual - inspector_target).abs() < 0.5 {
            self.inspector_visual = inspector_target;
            self.inspector_frame = None;
        } else {
            self.inspector_visual += (inspector_target - self.inspector_visual) * (1.0 - (-dt / 0.055).exp());
            self.inspector_frame = Some(now);
            window.request_animation_frame();
        }

        let body = match self.state.active_screen {
            ActiveScreen::Main => render_main_screen(self, &theme, cx),
            ActiveScreen::Thread => render_thread_screen(self, &theme, cx),
            ActiveScreen::Diff => render_diff_screen(self, &theme, cx),
            ActiveScreen::Providers => render_providers_screen(self, &theme, cx),
            ActiveScreen::Settings => render_settings_screen(self, &theme, cx),
        };

        let target = if self.state.sidebar_collapsed { 56.0 } else { self.state.sidebar_width };
        let now = std::time::Instant::now();
        let dt = self.sidebar_frame.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.0).min(0.05);
        if self.drag == Some(Drag::Sidebar) || (self.sidebar_visual - target).abs() < 0.5 {
            self.sidebar_visual = target;
            self.sidebar_frame = None;
        } else {
            self.sidebar_visual += (target - self.sidebar_visual) * (1.0 - (-dt / 0.055).exp());
            self.sidebar_frame = Some(now);
            window.request_animation_frame();
        }
        let show_full = !self.state.sidebar_collapsed || self.sidebar_visual > 120.0;
        let sidebar_inner = if show_full {
            crate::views::kit::sidebar(self, &theme, cx).into_any_element()
        } else {
            crate::views::chrome::sidebar_strip(self, &theme, cx).into_any_element()
        };
        let sidebar = div()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .w(zpx(self.sidebar_visual))
            .child(sidebar_inner);
        let mut content = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_row()
            .px(zpx(PANEL_GAP))
            .pb(zpx(PANEL_GAP))
            .child(sidebar);
        if !self.state.sidebar_collapsed {
            content = content.child(crate::views::chrome::resize_handle("resize-sidebar", Drag::Sidebar, cx));
        }
        let screen_key = format!(
            "screen-{:?}-{}-{}",
            self.state.active_screen,
            self.state.active_thread_id.as_deref().unwrap_or(""),
            self.state.drafting_new_task
        );
        let content = content.child(
            div()
                .id(SharedString::from(screen_key.clone()))
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .child(body)
                .with_animation(
                    SharedString::from(screen_key),
                    Animation::new(Duration::from_millis(160)).with_easing(gpui_kit::ease_out_quint()),
                    |this, d| this.opacity(d),
                ),
        );

        let mut root = div()
            .id("eggspire-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.canvas_bg)
            .text_color(theme.text)
            .font_family(FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let Some(drag) = this.drag else { return };
                if !ev.dragging() {
                    this.drag = None;
                    return;
                }
                let z = crate::theme::zoom();
                let x = f32::from(ev.position.x);
                match drag {
                    Drag::Sidebar => {
                        this.state.sidebar_width = ((x - PANEL_GAP * z) / z).clamp(180.0, 480.0)
                    }
                    Drag::Inspector => {
                        let w = f32::from(window.viewport_size().width);
                        this.state.inspector_width =
                            ((w - x - PANEL_GAP * z) / z).clamp(260.0, 640.0)
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(crate::views::chrome::titlebar(&theme))
            .child(content);
        if !cfg!(target_os = "windows") {
            root = root.children(crate::views::chrome::edge_grips());
        }

        if let Some(notice) = self.state.status_notice.clone() {
            root = root.child(
                div()
                    .id("status-toast")
                    .absolute()
                    .bottom(zpx(PANEL_GAP + 10.0))
                    .right(zpx(PANEL_GAP + 14.0))
                    .px(zpx(12.0))
                    .py(zpx(6.0))
                    .rounded(zpx(8.0))
                    .bg(theme.btn_primary_bg)
                    .text_color(theme.btn_primary_fg)
                    .text_size(zpx(12.0))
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
