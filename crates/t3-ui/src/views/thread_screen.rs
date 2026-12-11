use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP, SPLIT_PANEL_WIDTH};
use crate::views::{
    ghost_button, primary_button, secondary_button, single_line_thread_header, surface_panel,
};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use t3_proto::{MessageRole, ThreadDetailState};

pub fn render_thread_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let active_id = app
        .state
        .active_thread_id
        .clone()
        .unwrap_or_else(|| "t-auth".to_string());
    let detail = app
        .state
        .store
        .thread_detail(&active_id)
        .unwrap_or_default();

    let model_name_owned = detail.shell.model_display_name();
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
                        this.state.terminal_drawer_open = !this.state.terminal_drawer_open;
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

    let messages_area = render_message_stream(&detail, &active_id, false, theme, cx);

    // Edge-to-edge composer strip at bottom of main panel (distinct tint from canvas)
    let main_composer = render_composer_strip(
        false,
        &app.state.main_composer,
        &app.state.selected_model_name,
        &app.state.permission_mode,
        detail.shell.status.as_deref() == Some("running"),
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
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let mut col = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(14.0))
        .px(px(20.0))
        .py(px(12.0))
        .overflow_hidden();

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
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .pt(px(4.0))
                        .child(secondary_button(
                            SharedString::from(format!("btn-decline-{prefix}")),
                            "Tolak",
                            Some("N"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_decline, "decline");
                                cx.notify();
                            },
                            cx,
                        ))
                        .child(secondary_button(
                            SharedString::from(format!("btn-always-{prefix}")),
                            "Selalu",
                            Some("A"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_always, "acceptForSession");
                                cx.notify();
                            },
                            cx,
                        ))
                        .child(primary_button(
                            SharedString::from(format!("btn-allow-{prefix}")),
                            "Izinkan",
                            Some("Y"),
                            theme,
                            move |this, _, _, cx| {
                                this.state.respond_approval(&tid_allow, "accept");
                                cx.notify();
                            },
                            cx,
                        )),
                ),
        );
    }

    col
}

#[allow(clippy::too_many_arguments)]
fn render_composer_strip(
    is_split: bool,
    draft: &str,
    model_name: &str,
    permission_mode: &str,
    is_running: bool,
    composer_bg: gpui_kit::Hsla,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let prefix = if is_split { "split" } else { "main" };
    let display_text = if draft.is_empty() {
        "Tulis instruksi… pakai @file atau /perintah".to_string()
    } else {
        draft.to_string()
    };
    let text_color = if draft.is_empty() {
        theme.text_muted
    } else {
        theme.text
    };

    let mut controls = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pt(px(8.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ghost_button(
                    SharedString::from(format!("btn-model-{prefix}")),
                    model_name.to_string(),
                    theme,
                    |this, _, _, cx| {
                        this.state.cycle_model();
                        cx.notify();
                    },
                    cx,
                ))
                .child(ghost_button(
                    SharedString::from(format!("btn-perm-{prefix}")),
                    permission_mode.to_string(),
                    theme,
                    |this, _, _, cx| {
                        this.state.cycle_permission_mode();
                        cx.notify();
                    },
                    cx,
                )),
        );

    let mut right_actions = div().flex().flex_row().items_center().gap(px(6.0));
    if is_running {
        right_actions = right_actions.child(secondary_button(
            SharedString::from(format!("btn-stop-{prefix}")),
            "Hentikan",
            None,
            theme,
            |this, _, _, cx| {
                this.state.stop_active_thread();
                cx.notify();
            },
            cx,
        ));
    }
    right_actions = right_actions.child(primary_button(
        SharedString::from(format!("btn-send-{prefix}")),
        "Kirim",
        Some("Ctrl ↵"),
        theme,
        move |this, _, _, cx| {
            this.state.send_composer(is_split);
            cx.notify();
        },
        cx,
    ));
    controls = controls.child(right_actions);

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
                .min_h(px(36.0))
                .text_size(px(14.0))
                .text_color(text_color)
                .child(display_text),
        )
        .child(controls)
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
    let model_name_owned = detail.shell.model_display_name();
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

    let body = render_message_stream(&detail, split_id, true, theme, cx);
    let composer = render_composer_strip(
        true,
        &app.state.split_composer,
        model_name,
        &detail.shell.runtime_mode,
        detail.shell.status.as_deref() == Some("running"),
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
        for line in lines.into_iter().take(8) {
            term_col = term_col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_secondary)
                    .child(line),
            );
        }
        panel = panel.child(term_col.test_support());
    }

    panel
}
