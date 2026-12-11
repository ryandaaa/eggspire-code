use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{ghost_button, primary_button, secondary_button, surface_panel};
use gpui_kit::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use t3_proto::ThreadShell;

pub fn render_main_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let (needs_you, ready_review, running, done_today) = app.state.grouped_threads();
    let projects = app.state.store.projects();
    let active_proj_id = app.state.active_project_id.clone();

    // Left main panel: Daftar kerja
    let mut list_body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(20.0))
        .px(px(20.0))
        .py(px(16.0))
        .overflow_hidden();

    // Multi-repo project strip (plain text selector, no badges)
    if !projects.is_empty() {
        let mut repo_row = div().flex().flex_row().items_center().gap(px(6.0));
        for proj in projects {
            let pid = proj.id.clone();
            let is_active = active_proj_id.as_deref() == Some(pid.as_str());
            let mut item = div()
                .id(SharedString::from(format!("proj-{}", proj.id)))
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(BUTTON_RADIUS))
                .text_size(px(12.0))
                .cursor_pointer()
                .text_color(if is_active { theme.text } else { theme.text_tertiary })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.active_project_id = Some(pid.clone());
                    cx.notify();
                }))
                .child(proj.title);
            if is_active {
                item = item.bg(theme.active_bg);
            }
            repo_row = repo_row.child(item.test_support());
        }
        list_body = list_body.child(repo_row);
    }

    list_body = list_body.child(render_section(
        "Perlu kamu",
        &needs_you,
        theme,
        cx,
    ));
    list_body = list_body.child(render_section(
        "Siap direview",
        &ready_review,
        theme,
        cx,
    ));
    list_body = list_body.child(render_section(
        "Sedang berjalan",
        &running,
        theme,
        cx,
    ));

    // Collapsible "Sudah selesai hari ini"
    let done_label = if app.state.done_today_expanded {
        format!("▾ Sudah selesai hari ini ({})", done_today.len())
    } else {
        format!("▸ Sudah selesai hari ini ({})", done_today.len())
    };
    let mut done_block = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .id("toggle-done-today")
            .text_size(px(12.0))
            .text_color(theme.text_muted)
            .cursor_pointer()
            .py(px(4.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.done_today_expanded = !this.state.done_today_expanded;
                cx.notify();
            }))
            .child(done_label)
            .test_support(),
    );
    if app.state.done_today_expanded {
        for thread in &done_today {
            done_block = done_block.child(render_thread_row(thread, theme, cx));
        }
    }
    list_body = list_body.child(done_block);

    let main_header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(20.0))
        .py(px(16.0))
        .child(
            div()
                .text_size(px(18.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Daftar kerja"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ghost_button(
                    "nav-search",
                    "Cari  Ctrl K",
                    theme,
                    |this, _, _, cx| {
                        this.state.search_palette_open = true;
                        cx.notify();
                    },
                    cx,
                ))
                .child(ghost_button(
                    "nav-providers",
                    "Provider",
                    theme,
                    |this, _, _, cx| {
                        this.state.active_screen = ActiveScreen::Providers;
                        cx.notify();
                    },
                    cx,
                ))
                .child(ghost_button(
                    "nav-settings",
                    "Pengaturan",
                    theme,
                    |this, _, _, cx| {
                        this.state.active_screen = ActiveScreen::Settings;
                        cx.notify();
                    },
                    cx,
                ))
                .child(secondary_button(
                    "btn-theme-toggle",
                    theme.mode.toggle().label(),
                    None,
                    theme,
                    |this, _, _, cx| {
                        this.state.theme_mode = this.state.theme_mode.toggle();
                        cx.notify();
                    },
                    cx,
                ))
                .child(primary_button(
                    "btn-new-thread",
                    "Thread baru",
                    Some("N"),
                    theme,
                    |this, _, _, cx| {
                        this.state.create_new_thread();
                        cx.notify();
                    },
                    cx,
                )),
        );

    let left_panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(main_header)
        .child(list_body);

    // Right child panel: "Sedang berjalan" live overview (matches Main mockup)
    let mut right_body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(12.0))
        .px(px(18.0))
        .py(px(16.0));

    if running.is_empty() && needs_you.is_empty() {
        right_body = right_body.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_muted)
                .child("Belum ada agen yang sedang berjalan."),
        );
    } else {
        for thread in running.iter().chain(needs_you.iter()) {
            let tid_open = thread.id.clone();
            let tid_split = thread.id.clone();
            let model_label = thread.model_display_name();
            let detail_snippet = app
                .state
                .store
                .thread_detail(&thread.id)
                .and_then(|d| d.messages.last().map(|m| m.text.clone()))
                .unwrap_or_else(|| "Menunggu instruksi berikutnya…".to_string());

            right_body = right_body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .py(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .id(SharedString::from(format!("right-open-{}", thread.id)))
                                    .text_size(px(14.0))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.open_thread(&tid_open);
                                        cx.notify();
                                    }))
                                    .child(thread.title.clone())
                                    .test_support(),
                            )
                            .child(ghost_button(
                                SharedString::from(format!("right-split-{}", thread.id)),
                                "Split",
                                theme,
                                move |this, _, _, cx| {
                                    this.state.open_split(&tid_split);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_tertiary)
                            .child(model_label),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.text_secondary)
                            .child(detail_snippet),
                    ),
            );
        }
    }

    let right_panel = surface_panel(theme.child_panel_bg, theme.border)
        .w(px(360.0))
        .h_full()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(18.0))
                .py(px(16.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child("Sedang berjalan"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(app.state.connection_label.clone()),
                ),
        )
        .child(right_body);

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(left_panel)
        .child(right_panel)
}

fn render_section(
    heading: &str,
    threads: &[ThreadShell],
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let mut section = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .pb(px(4.0))
            .child(heading.to_string()),
    );

    if threads.is_empty() {
        section = section.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_tertiary)
                .py(px(4.0))
                .child("Kosong"),
        );
    } else {
        for thread in threads {
            section = section.child(render_thread_row(thread, theme, cx));
        }
    }
    section
}

fn render_thread_row(
    thread: &ThreadShell,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl IntoElement {
    let tid = thread.id.clone();
    let model = thread.model_display_name();
    let right_meta = if thread.has_pending_approval {
        "Menunggu izin".to_string()
    } else if thread.changed_files_count > 0 {
        format!("{} file diubah", thread.changed_files_count)
    } else {
        thread.updated_at.clone().unwrap_or_default()
    };

    div()
        .id(SharedString::from(format!("thread-row-{}", thread.id)))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .py(px(9.0))
        .rounded(px(BUTTON_RADIUS))
        .cursor_pointer()
        .hover(|s| s.bg(theme.active_bg))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.open_thread(&tid);
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(thread.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(model),
                ),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_tertiary)
                .child(right_meta),
        )
        .test_support()
}
