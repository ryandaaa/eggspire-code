use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP, SPLIT_PANEL_WIDTH};
use crate::views::{
    ghost_button, primary_button, secondary_button, single_line_thread_header, surface_panel,
};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use t3_proto::{MessageRole, ThreadDetailState};

pub fn render_thread_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let active_id = match app.state.active_thread_id.clone() {
        Some(id) if !app.state.drafting_new_task => id,
        _ => return render_new_task(app, theme, cx),
    };
    let detail = app.state.store.thread_detail(&active_id).unwrap_or_else(|| {
        let mut d = ThreadDetailState::default();
        d.shell.id = active_id.clone();
        d.shell.title = "Memuat thread…".to_string();
        d
    });

    let model_name_owned = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    let model_name = model_name_owned.as_str();

    // Main thread header: single-line `Judul / Nama model` + action controls
    let tid_split = active_id.clone();
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(20.0))
        .py(px(14.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(ghost_button(
                    "btn-back-main",
                    "← Daftar kerja",
                    theme,
                    |this, _, _, cx| {
                        this.state.active_screen = ActiveScreen::Main;
                        cx.notify();
                    },
                    cx,
                ))
                .child(single_line_thread_header(&detail.shell.title, model_name, theme)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .flex_shrink_0()
                .child(ghost_button(
                    "btn-toggle-terminal",
                    if app.state.terminal_drawer_open {
                        "Tutup terminal"
                    } else {
                        "Terminal"
                    },
                    theme,
                    |this, _, _, cx| {
                        this.state.toggle_terminal();
                        cx.notify();
                    },
                    cx,
                ))
                .child(ghost_button(
                    "btn-fork-thread",
                    "Fork",
                    theme,
                    |this, _, _, cx| {
                        this.state.fork_active_thread();
                        cx.notify();
                    },
                    cx,
                ))
                .child(ghost_button(
                    "btn-open-split",
                    "Split",
                    theme,
                    move |this, _, _, cx| {
                        this.state.open_split(&tid_split);
                        cx.notify();
                    },
                    cx,
                ))
                .child(secondary_button(
                    "btn-open-diff",
                    "Diff",
                    Some("D"),
                    theme,
                    |this, _, _, cx| {
                        this.state.open_diff();
                        cx.notify();
                    },
                    cx,
                )),
        );

    let messages_area =
        render_message_stream(&detail, &active_id, false, &app.main_scroll, theme, cx);

    // Edge-to-edge composer strip at bottom of main panel (distinct tint from canvas)
    let main_composer = render_composer_strip(
        app,
        false,
        &active_id,
        app.state.selected_model_label(),
        app.state.permission_label().to_string(),
        detail.is_running(),
        theme.main_composer_bg,
        theme,
        cx,
    );

    let main_panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(header)
        .child(messages_area)
        .child(main_composer);

    // Right panel: either 520px Split thread OR normal Thread Inspector (files + checkpoints + subagents + terminal)
    let right_panel = if let Some(split_id) = app.state.split_thread_id.clone() {
        render_split_panel(app, &split_id, theme, cx)
    } else {
        render_inspector_panel(app, &detail, theme, cx)
    };

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(main_panel)
        .child(right_panel)
}

fn render_message_stream(
    detail: &ThreadDetailState,
    thread_id: &str,
    is_split: bool,
    scroll: &ScrollHandle,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> gpui_kit::Stateful<Div> {
    let mut col = div()
        .id(SharedString::from(if is_split { "messages-split" } else { "messages-main" }))
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(14.0))
        .px(px(20.0))
        .py(px(12.0))
        .overflow_y_scroll()
        .track_scroll(scroll);

    if !detail.loaded && detail.messages.is_empty() {
        col = col.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_muted)
                .child("Memuat percakapan dari server…"),
        );
    }

    for msg in &detail.messages {
        let role_label = match msg.role {
            MessageRole::User => "Kamu",
            MessageRole::Assistant => "Agen",
            MessageRole::Tool => "Alat",
            MessageRole::System => "Sistem",
        };
        let text_color = match msg.role {
            MessageRole::User => theme.text,
            MessageRole::Assistant => theme.text,
            MessageRole::Tool | MessageRole::System => theme.text_secondary,
        };
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.text_muted)
                                .child(role_label),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(msg.timestamp.clone().unwrap_or_default()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(text_color)
                        .child(msg.text.clone()),
                ),
        );
    }

    // Inline approval prompt (no nested box-in-box, clean tinted strip with Y / N / A shortcuts)
    if let Some(approval) = &detail.pending_approval {
        let tid_decline = thread_id.to_string();
        let tid_always = thread_id.to_string();
        let tid_allow = thread_id.to_string();
        let prefix = if is_split { "split" } else { "main" };

        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(14.0))
                .rounded(px(BUTTON_RADIUS))
                .bg(theme.child_panel_bg)
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(approval.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text_secondary)
                        .child(
                            if !approval.command.is_empty() {
                                approval.command.clone()
                            } else {
                                approval.detail.clone().unwrap_or_default()
                            },
                        ),
                )
                .child({
                    let mut row = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .pt(px(4.0));
                    if approval.offers("decline") {
                        row = row.child(secondary_button(
                            SharedString::from(format!("btn-decline-{prefix}")),
                            "Tolak",
                            Some("N"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_decline, "decline");
                                cx.notify();
                            },
                            cx,
                        ));
                    }
                    if approval.offers("acceptForSession") {
                        row = row.child(secondary_button(
                            SharedString::from(format!("btn-always-{prefix}")),
                            "Selalu",
                            Some("A"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_always, "acceptForSession");
                                cx.notify();
                            },
                            cx,
                        ));
                    }
                    row.child(primary_button(
                            SharedString::from(format!("btn-allow-{prefix}")),
                            "Izinkan",
                            Some("Y"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_allow, "accept");
                                cx.notify();
                            },
                            cx,
                        ))
                }),
        );
    }

    if let Some(err) = detail.shell.last_error.clone().filter(|e| !e.is_empty()) {
        col = col.child(
            div()
                .p(px(12.0))
                .rounded(px(BUTTON_RADIUS))
                .bg(theme.diff_del_bg)
                .text_size(px(13.0))
                .text_color(theme.text)
                .child(format!("Agen berhenti dengan error: {err}")),
        );
    } else if detail.is_running() && detail.pending_approval.is_none() {
        col = col.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_muted)
                .child("Agen sedang bekerja…"),
        );
    }

    col
}

#[allow(clippy::too_many_arguments)]
fn render_composer_strip(
    app: &EggspireApp,
    is_split: bool,
    thread_id: &str,
    model_label: String,
    permission_label: String,
    is_running: bool,
    composer_bg: gpui_kit::Hsla,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let prefix = if is_split { "split" } else { "main" };
    let input = if is_split { &app.split_input } else { &app.main_input };

    let mut left = div().flex().flex_row().items_center().gap(px(8.0));
    if is_split {
        left = left
            .child(div().text_size(px(12.0)).text_color(theme.text_tertiary).child(model_label))
            .child(div().text_size(px(12.0)).text_color(theme.text_tertiary).child(permission_label));
    } else {
        left = left
            .child(ghost_button(
                SharedString::from(format!("btn-model-{prefix}")),
                model_label,
                theme,
                |this, _, _, cx| {
                    this.state.cycle_model();
                    cx.notify();
                },
                cx,
            ))
            .child(ghost_button(
                SharedString::from(format!("btn-perm-{prefix}")),
                permission_label,
                theme,
                |this, _, _, cx| {
                    this.state.cycle_permission_mode();
                    cx.notify();
                },
                cx,
            ));
    }

    let mut right_actions = div().flex().flex_row().items_center().gap(px(6.0));
    if is_running {
        let tid = thread_id.to_string();
        right_actions = right_actions.child(secondary_button(
            SharedString::from(format!("btn-stop-{prefix}")),
            "Hentikan",
            None,
            theme,
            move |this, _, _, cx| {
                this.state.stop_thread(&tid);
                cx.notify();
            },
            cx,
        ));
    }
    right_actions = right_actions.child(primary_button(
        SharedString::from(format!("btn-send-{prefix}")),
        if is_running { "Antrikan" } else { "Kirim" },
        Some("↵"),
        theme,
        move |this, _, window, cx| this.send(is_split, window, cx),
        cx,
    ));

    div()
        .flex()
        .flex_col()
        .w_full()
        .px(px(18.0))
        .py(px(12.0))
        .bg(composer_bg)
        .border_t_1()
        .border_color(theme.border)
        .child(
            div()
                .min_h(px(44.0))
                .max_h(px(180.0))
                .text_size(px(14.0))
                .child(Textarea::new(input).appearance(false).h(px(64.0))),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(8.0))
                .child(left)
                .child(right_actions),
        )
}

/// The "new task" form: pick a project, model, mode and branch, then write the first
/// instruction. Sending creates the worktree and starts the agent on the server.
fn render_new_task(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Div {
    let projects = app.state.store.projects();
    let mut project_row = div().flex().flex_row().flex_wrap().items_center().gap(px(6.0));
    if projects.is_empty() {
        project_row = project_row.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_secondary)
                .child("Belum ada proyek. Tambahkan path repo di Pengaturan."),
        );
    }
    for p in projects {
        let pid = p.id.clone();
        let active = app.state.active_project_id.as_deref() == Some(p.id.as_str());
        let mut chip = div()
            .id(SharedString::from(format!("new-task-proj-{}", p.id)))
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(BUTTON_RADIUS))
            .border_1()
            .border_color(if active { theme.border_strong } else { theme.border })
            .text_size(px(13.0))
            .text_color(if active { theme.text } else { theme.text_tertiary })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.active_project_id = Some(pid.clone());
                cx.notify();
            }))
            .child(p.title.clone());
        if active {
            chip = chip.bg(theme.active_bg);
        }
        project_row = project_row.child(chip.test_support());
    }

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(20.0))
        .py(px(14.0))
        .child(ghost_button(
            "btn-back-main",
            "← Daftar kerja",
            theme,
            |this, _, _, cx| {
                this.state.drafting_new_task = false;
                this.state.active_screen = ActiveScreen::Main;
                cx.notify();
            },
            cx,
        ))
        .child(single_line_thread_header("Tugas baru", &app.state.selected_model_label(), theme));

    let label = |t: &'static str| {
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child(t)
    };

    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(14.0))
        .px(px(20.0))
        .py(px(12.0))
        .child(label("Proyek"))
        .child(project_row)
        .child(label("Branch worktree"))
        .child(div().w(px(420.0)).child(Input::new(&app.branch_input).id("input-branch")))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_secondary)
                .child(if app.state.launch_pending {
                    "Membuat worktree dan memulai agen…"
                } else {
                    "Agen bekerja di worktree terpisah, jadi beberapa tugas bisa jalan bersamaan tanpa saling ganggu."
                }),
        );

    let composer = render_composer_strip(
        app,
        false,
        "",
        app.state.selected_model_label(),
        app.state.permission_label().to_string(),
        false,
        theme.main_composer_bg,
        theme,
        cx,
    );

    let main_panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(header)
        .child(body)
        .child(composer);

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(main_panel)
}

fn render_split_panel(
    app: &EggspireApp,
    split_id: &str,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let detail = app
        .state
        .store
        .thread_detail(split_id)
        .unwrap_or_default();
    let model_name_owned = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    let model_name = model_name_owned.as_str();

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(18.0))
        .py(px(14.0))
        .child(single_line_thread_header(&detail.shell.title, model_name, theme))
        .child(ghost_button(
            "btn-close-split",
            "×",
            theme,
            |this, _, _, cx| {
                this.state.close_split();
                cx.notify();
            },
            cx,
        ));

    let body = render_message_stream(&detail, split_id, true, &app.split_scroll, theme, cx);
    let composer = render_composer_strip(
        app,
        true,
        split_id,
        model_name_owned.clone(),
        t3_proto::runtime_mode_label(&detail.shell.runtime_mode).to_string(),
        detail.is_running(),
        theme.child_composer_bg,
        theme,
        cx,
    );

    surface_panel(theme.child_panel_bg, theme.border)
        .w(px(SPLIT_PANEL_WIDTH))
        .h_full()
        .child(header)
        .child(body)
        .child(composer)
}

fn render_inspector_panel(
    app: &EggspireApp,
    detail: &ThreadDetailState,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let mut panel = surface_panel(theme.child_panel_bg, theme.border)
        .w(px(340.0))
        .h_full()
        .px(px(18.0))
        .py(px(16.0))
        .gap(px(18.0));

    // Where the agent works
    if let Some(branch) = detail.shell.branch.clone() {
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child("Branch"),
                )
                .child(div().text_size(px(13.0)).text_color(theme.text).truncate().child(branch))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_tertiary)
                        .truncate()
                        .child(detail.shell.worktree_path.clone().unwrap_or_default()),
                ),
        );
    }

    // Changed files
    let mut files_col = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("File berubah"),
    );
    if detail.changed_files.is_empty() {
        files_col = files_col.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_tertiary)
                .child("Belum ada perubahan file"),
        );
    } else {
        for f in &detail.changed_files {
            let path = f.path.clone();
            files_col = files_col.child(
                div()
                    .id(SharedString::from(format!("insp-file-{}", f.path)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .py(px(5.0))
                    .px(px(6.0))
                    .rounded(px(BUTTON_RADIUS))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.active_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.selected_diff_file = Some(path.clone());
                        this.state.active_screen = ActiveScreen::Diff;
                        cx.notify();
                    }))
                    .child(div().text_size(px(13.0)).text_color(theme.text).child(f.path.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .text_size(px(12.0))
                            .child(div().text_color(theme.diff_add_fg).child(format!("+{}", f.additions)))
                            .child(div().text_color(theme.diff_del_fg).child(format!("-{}", f.deletions))),
                    )
                    .test_support(),
            );
        }
    }
    panel = panel.child(files_col);

    // Checkpoints
    let mut cp_col = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("Checkpoint"),
    );
    for cp in &detail.checkpoints {
        cp_col = cp_col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .py(px(4.0))
                .child(div().text_size(px(13.0)).text_color(theme.text_secondary).child(cp.label.clone()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(cp.relative_time.clone()),
                ),
        );
    }
    panel = panel.child(cp_col);

    // Subagents (Milestone 2)
    if !detail.subagents.is_empty() {
        let mut sub_col = div().flex().flex_col().gap(px(4.0)).child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .child("Subagent"),
        );
        for sub in &detail.subagents {
            sub_col = sub_col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .py(px(4.0))
                    .child(div().text_size(px(13.0)).text_color(theme.text).child(sub.title.clone()))
                    .child(div().text_size(px(12.0)).text_color(theme.text_tertiary).child(sub.status.clone())),
            );
        }
        panel = panel.child(sub_col);
    }

    // Embedded Terminal drawer (Milestone 2 — backed by alacritty_terminal)
    if app.state.terminal_drawer_open {
        let lines = app.state.terminal_buffer.lines();
        let mut term_col = div()
            .id("terminal-drawer")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .mt_auto()
            .p(px(12.0))
            .rounded(px(BUTTON_RADIUS))
            .bg(theme.child_composer_bg)
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(theme.text_muted)
                    .child("Terminal"),
            );
        let mut lines: Vec<String> = lines.into_iter().map(|l| l.trim_end().to_string()).collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let start = lines.len().saturating_sub(10);
        for line in lines.into_iter().skip(start) {
            term_col = term_col.child(
                div()
                    .text_size(px(12.0))
                    .font_family("monospace")
                    .text_color(theme.text_secondary)
                    .child(if line.is_empty() { " ".to_string() } else { line }),
            );
        }
        term_col = term_col.child(Input::new(&app.terminal_input).id("input-terminal"));
        panel = panel.child(term_col.test_support());
    }

    panel
}
