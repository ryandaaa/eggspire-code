//! Thread screen from the target images: the conversation in the center
//! panel, "Perlu kamu" (approval, changed files, checkpoints) on the right,
//! or a second thread in a 520px split pane.

use crate::app::EggspireApp;
use crate::assets::icon;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP, PANEL_RADIUS, SPLIT_PANEL_WIDTH};
use crate::views::kit::{
    add_del, block_title, bubble, btn_outline, btn_solid, card, header, kbd, kv, line, panel_body,
    rich, side_panel,
};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, div, px, svg,
};
use t3_proto::{MessageRole, PendingApproval, ThreadDetailState};

pub fn render_thread_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let active_id = match app.state.active_thread_id.clone() {
        Some(id) if !app.state.drafting_new_task => id,
        _ => return render_new_task(app, theme, cx),
    };
    let detail = load(app, &active_id);
    let split_id = app.state.split_thread_id.clone();

    let tid_split = active_id.clone();
    let actions = vec![
        btn_outline(theme, "btn-open-split", "Split", None)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.open_split(&tid_split);
                cx.notify();
            }))
            .test_support()
            .into_any_element(),
        btn_outline(theme, "btn-open-diff", "Diff", Some("D"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.open_diff();
                cx.notify();
            }))
            .test_support()
            .into_any_element(),
    ];
    // With a split pane open the header keeps only the title, as in the target.
    let actions = if split_id.is_some() { vec![] } else { actions };

    let model = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    // The approval sits in the right panel; with a split open it moves inline.
    let inline_approval = split_id.is_some();
    let main = card(theme)
        .child(header(theme, detail.shell.title.clone(), Some(model), actions))
        .child(stream(app, &detail, &active_id, false, inline_approval, &app.main_scroll, theme, cx))
        .child(composer(app, false, &active_id, detail.is_running(), theme, cx));

    let right = match split_id {
        Some(id) => split_pane(app, &id, theme, cx),
        None => inspector(app, &detail, &active_id, theme, cx),
    };

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(main)
        .child(right)
}

fn load(app: &EggspireApp, id: &str) -> ThreadDetailState {
    app.state.store.thread_detail(id).unwrap_or_else(|| {
        let mut d = ThreadDetailState::default();
        d.shell.id = id.to_string();
        d.shell.title = "Memuat thread…".to_string();
        d
    })
}

/// "Claude mau menjalankan **npm test**", or the request's own title.
fn approval_text(agent: &str, a: &PendingApproval) -> gpui_kit::StyledText {
    if !a.command.is_empty() {
        rich(&format!("{agent} mau menjalankan "), &a.command, "")
    } else {
        let what = if a.title.is_empty() {
            a.detail.clone().unwrap_or_default()
        } else {
            a.title.clone()
        };
        rich(&what, "", "")
    }
}

fn approval_buttons(
    a: &PendingApproval,
    thread_id: &str,
    prefix: &str,
    with_always: bool,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let mut row = div().flex().items_center().gap(px(8.0));
    if a.offers("decline") {
        let tid = thread_id.to_string();
        row = row.child(
            btn_outline(theme, SharedString::from(format!("btn-decline-{prefix}")), "Tolak", Some("N"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.respond_approval(&tid, "decline");
                    cx.notify();
                }))
                .test_support(),
        );
    }
    if with_always && a.offers("acceptForSession") {
        let tid = thread_id.to_string();
        row = row.child(
            btn_outline(theme, SharedString::from(format!("btn-always-{prefix}")), "Selalu", Some("A"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.respond_approval(&tid, "acceptForSession");
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let tid = thread_id.to_string();
    row.child(
        btn_solid(theme, SharedString::from(format!("btn-allow-{prefix}")), "Izinkan", Some("Y"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.respond_approval(&tid, "accept");
                cx.notify();
            }))
            .test_support(),
    )
}

#[allow(clippy::too_many_arguments)]
fn stream(
    app: &EggspireApp,
    detail: &ThreadDetailState,
    thread_id: &str,
    is_split: bool,
    inline_approval: bool,
    scroll: &ScrollHandle,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> gpui_kit::Stateful<Div> {
    let pad = if is_split { 24.0 } else { 32.0 };
    let bubble_bg = if is_split { theme.active_bg } else { theme.tile_bg };
    let mut chat = div()
        .flex()
        .flex_col()
        .gap(px(if is_split { 18.0 } else { 22.0 }))
        .max_w(px(760.0));

    if !detail.loaded && detail.messages.is_empty() {
        chat = chat.child(
            line("Memuat percakapan dari server…")
                .text_size(px(15.0))
                .text_color(theme.text_secondary),
        );
    }

    for msg in &detail.messages {
        chat = chat.child(match msg.role {
            MessageRole::User => bubble(theme, msg.text.clone(), bubble_bg, if is_split { 400.0 } else { 520.0 }),
            MessageRole::Assistant => div()
                .text_size(px(16.0))
                .line_height(px(26.4))
                .child(msg.text.clone()),
            MessageRole::Tool | MessageRole::System => div()
                .text_size(px(15.0))
                .line_height(px(24.75))
                .text_color(theme.text_secondary)
                .child(msg.text.clone()),
        });
    }

    let agent = app.state.agent_name(&detail.shell.model_selection.provider);
    if let Some(a) = detail.pending_approval.as_ref().filter(|_| inline_approval) {
        let prefix = if is_split { "split" } else { "main" };
        let question = if a.command.is_empty() {
            rich("Izinkan ", if a.title.is_empty() { "langkah ini" } else { &a.title }, "?")
        } else {
            rich("Izinkan ", &a.command, "?")
        };
        chat = chat.child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(15.0)).line_height(px(22.5)).child(question))
                .child(approval_buttons(a, thread_id, prefix, false, theme, cx)),
        );
    }

    if let Some(err) = detail.shell.last_error.clone().filter(|e| !e.is_empty()) {
        chat = chat.child(
            div()
                .text_size(px(15.0))
                .line_height(px(24.75))
                .text_color(theme.text_secondary)
                .child(format!("{agent} berhenti: {err}")),
        );
    } else if detail.is_running() && detail.pending_approval.is_none() {
        let status = detail
            .shell
            .last_activity_summary()
            .filter(|_| false)
            .unwrap_or_else(|| format!("{agent} sedang bekerja…"));
        chat = chat.child(line(status).text_size(px(15.0)).text_color(theme.text_secondary));
    }

    div()
        .id(SharedString::from(if is_split { "messages-split" } else { "messages-main" }))
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .pt(px(24.0))
        .px(px(pad))
        .pb(px(24.0))
        .child(chat)
}

fn composer(
    app: &EggspireApp,
    is_split: bool,
    thread_id: &str,
    is_running: bool,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let prefix = if is_split { "split" } else { "main" };
    let input = if is_split { &app.split_input } else { &app.main_input };
    let bg = if is_split { theme.child_composer_bg } else { theme.child_panel_bg };

    let mut right = div().flex().items_center().gap(px(8.0)).flex_shrink_0();
    let waiting = app
        .state
        .store
        .thread_detail(thread_id)
        .is_some_and(|d| d.pending_approval.is_some());
    if is_running && !waiting {
        // Stopping an agent has no other control, so it shows while one runs.
        let tid = thread_id.to_string();
        right = right.child(
            btn_outline(theme, SharedString::from(format!("btn-stop-{prefix}")), "Hentikan", None)
                .h(px(36.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.stop_thread(&tid);
                    cx.notify();
                }))
                .test_support(),
        );
    }
    right = right.child(
        div()
            .id(SharedString::from(format!("btn-send-{prefix}")))
            .flex()
            .items_center()
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(BUTTON_RADIUS))
            .bg(theme.btn_primary_bg)
            .text_color(theme.btn_primary_fg)
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.send(is_split, window, cx)))
            .child(line("Kirim"))
            .child(kbd("Ctrl \u{21b5}"))
            .test_support(),
    );

    div()
        .flex_shrink_0()
        .bg(bg)
        // The text box has its own 10px inset, so the text lines up with the page.
        .pl(px(22.0))
        .pr(px(32.0))
        .py(px(18.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(15.0))
                .child(Textarea::new(input).appearance(false).h(px(36.0))),
        )
        .child(right)
}

fn inspector(
    app: &EggspireApp,
    detail: &ThreadDetailState,
    thread_id: &str,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let approval = detail.pending_approval.clone();
    let title = if approval.is_some() { "Perlu kamu" } else { "Perubahan" };
    let mut body = panel_body("inspector");

    if let Some(a) = &approval {
        let agent = app.state.agent_name(&detail.shell.model_selection.provider);
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(div().text_size(px(15.0)).line_height(px(22.5)).child(approval_text(&agent, a)))
                .child(approval_buttons(a, thread_id, "main", true, theme, cx)),
        );
    }

    let mut files = div().flex().flex_col().gap(px(10.0)).child(block_title(theme, "File diubah"));
    if detail.changed_files.is_empty() {
        files = files.child(line("Belum ada").text_size(px(14.0)).text_color(theme.text_tertiary));
    }
    for f in &detail.changed_files {
        let path = f.path.clone();
        files = files.child(
            div()
                .id(SharedString::from(format!("insp-file-{}", f.path)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.selected_diff_file = Some(path.clone());
                    this.state.active_screen = ActiveScreen::Diff;
                    cx.notify();
                }))
                .child(kv(theme, f.path.clone(), add_del(theme, f.additions, f.deletions), false))
                .test_support(),
        );
    }
    body = body.child(files);

    if !detail.checkpoints.is_empty() {
        let mut cps = div().flex().flex_col().gap(px(10.0)).child(block_title(theme, "Checkpoint"));
        // Newest first; older turns are dimmed.
        for (i, cp) in detail.checkpoints.iter().rev().enumerate() {
            let label = if cp.turn_count > 0 {
                format!("Turn {}", cp.turn_count)
            } else {
                cp.label.split(" \u{b7} ").next().unwrap_or_default().to_string()
            };
            cps = cps.child(kv(
                theme,
                label,
                line(cp.relative_time.clone()).text_color(theme.text_tertiary),
                i > 0,
            ));
        }
        body = body.child(cps);
    }

    if !detail.subagents.is_empty() {
        let mut subs = div().flex().flex_col().gap(px(10.0)).child(block_title(theme, "Subagent"));
        for s in &detail.subagents {
            subs = subs.child(kv(
                theme,
                s.title.clone(),
                line(s.status.clone()).text_color(theme.text_tertiary),
                false,
            ));
        }
        body = body.child(subs);
    }

    // Terminal drawer, opened with T.
    if app.state.terminal_drawer_open {
        let mut lines: Vec<String> = app
            .state
            .terminal_buffer
            .lines()
            .into_iter()
            .map(|l| l.trim_end().to_string())
            .collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let start = lines.len().saturating_sub(10);
        let mut term = div()
            .id("terminal-drawer")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(block_title(theme, "Terminal"));
        for l in lines.into_iter().skip(start) {
            term = term.child(
                div()
                    .text_size(px(13.0))
                    .font_family("monospace")
                    .text_color(theme.text_secondary)
                    .child(if l.is_empty() { " ".to_string() } else { l }),
            );
        }
        body = body.child(term.child(Input::new(&app.terminal_input).id("input-terminal")).test_support());
    }

    side_panel(theme, 360.0, title).child(body)
}

fn split_pane(
    app: &EggspireApp,
    split_id: &str,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let detail = load(app, split_id);
    let model = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    let close = div()
        .id("btn-close-split")
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(BUTTON_RADIUS))
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.close_split();
            cx.notify();
        }))
        .child(svg().path(icon("close")).size(px(18.0)).text_color(theme.text_secondary))
        .test_support()
        .into_any_element();
    let head = header(theme, detail.shell.title.clone(), Some(model), vec![close]).px(px(24.0));

    div()
        .w(px(SPLIT_PANEL_WIDTH))
        .h_full()
        .flex_shrink_0()
        .bg(theme.child_panel_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(px(PANEL_RADIUS))
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(head)
        .child(stream(app, &detail, split_id, true, true, &app.split_scroll, theme, cx))
        .child(composer(app, true, split_id, detail.is_running(), theme, cx))
}


/// The "new task" form: pick a project, model, mode and branch, then write the first
/// instruction. Sending creates the worktree and starts the agent on the server.
fn render_new_task(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Div {
    let projects = app.state.store.projects();
    let mut project_row = div().flex().flex_row().flex_wrap().items_center().gap(px(8.0));
    if projects.is_empty() {
        project_row = project_row.child(
            line("Belum ada project. Tambahkan path repo di Pengaturan.")
                .text_size(px(15.0))
                .text_color(theme.text_secondary),
        );
    }
    for p in projects {
        let pid = p.id.clone();
        let active = app.state.active_project_id.as_deref() == Some(p.id.as_str());
        let mut chip = div()
            .id(SharedString::from(format!("new-task-proj-{}", p.id)))
            .flex()
            .items_center()
            .h(px(40.0))
            .px(px(14.0))
            .rounded(px(BUTTON_RADIUS))
            .border_1()
            .border_color(theme.border_strong)
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.active_project_id = Some(pid.clone());
                cx.notify();
            }))
            .child(line(p.title.clone()));
        if active {
            chip = chip.bg(theme.active_bg);
        }
        project_row = project_row.child(chip.test_support());
    }

    let model_btn = btn_outline(theme, "btn-model-main", app.state.selected_model_label(), None)
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.cycle_model();
            cx.notify();
        }))
        .test_support();
    let perm_btn = btn_outline(theme, "btn-perm-main", app.state.permission_label().to_string(), None)
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.cycle_permission_mode();
            cx.notify();
        }))
        .test_support();

    let field = |title: &'static str, content: gpui_kit::AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(block_title(theme, title))
            .child(content)
    };

    let body = div()
        .id("new-task")
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .pt(px(24.0))
        .px(px(32.0))
        .pb(px(24.0))
        .flex()
        .flex_col()
        .gap(px(28.0))
        .child(field("Project", project_row.into_any_element()))
        .child(field(
            "Agen dan izin",
            div().flex().gap(px(8.0)).child(model_btn).child(perm_btn).into_any_element(),
        ))
        .child(field(
            "Branch worktree",
            div()
                .w(px(420.0))
                .text_size(px(14.0))
                .child(Input::new(&app.branch_input).id("input-branch"))
                .into_any_element(),
        ))
        .children(app.state.launch_pending.then(|| {
            line("Membuat worktree dan memulai agen…")
                .text_size(px(15.0))
                .text_color(theme.text_secondary)
        }));

    card(theme)
        .child(header(theme, "Thread baru", Some(app.state.selected_model_label()), vec![]))
        .child(body)
        .child(composer(app, false, "", false, theme, cx))
}
