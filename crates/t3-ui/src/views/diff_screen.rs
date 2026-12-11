use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{
    ghost_button, primary_button, secondary_button, single_line_thread_header, surface_panel,
};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use t3_proto::DiffLineKind;

pub fn render_diff_screen(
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
    let model_name_owned = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    let model_name = model_name_owned.as_str();

    let selected_file = app
        .state
        .selected_diff_file
        .clone()
        .or_else(|| detail.diffs.first().map(|d| d.path.clone()));

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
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
                    "btn-diff-back",
                    "← Thread",
                    theme,
                    |this, _, _, cx| {
                        this.state.active_screen = ActiveScreen::Thread;
                        cx.notify();
                    },
                    cx,
                ))
                .child(single_line_thread_header(&detail.shell.title, model_name, theme)),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_muted)
                .child(selected_file.clone().unwrap_or_else(|| "Tidak ada diff".to_string())),
        );

    let mut diff_body = div()
        .id("diff-body")
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(2.0))
        .px(px(20.0))
        .py(px(12.0))
        .overflow_y_scroll();
    if detail.diffs.is_empty() {
        diff_body = diff_body.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_muted)
                .child(if detail.is_running() {
                    "Agen masih bekerja. Diff muncul setelah turn selesai."
                } else {
                    "Belum ada perubahan di turn terakhir."
                }),
        );
    }

    let active_diff = selected_file
        .as_deref()
        .and_then(|p| detail.diffs.iter().find(|d| d.path == p))
        .or_else(|| detail.diffs.first());

    if let Some(file_diff) = active_diff {
        {
            for line in &file_diff.lines {
                let (bg, fg, prefix) = match line.kind {
                    DiffLineKind::Added => (Some(theme.diff_add_bg), theme.diff_add_fg, "+"),
                    DiffLineKind::Removed => (Some(theme.diff_del_bg), theme.diff_del_fg, "-"),
                    DiffLineKind::Hunk => (None, theme.text_muted, "@"),
                    DiffLineKind::Context => (None, theme.text_secondary, " "),
                };
                let old_no = line
                    .old_line
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let new_no = line
                    .new_line
                    .map(|n| n.to_string())
                    .unwrap_or_default();

                let mut row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .text_size(px(13.0))
                    .child(
                        div()
                            .w(px(28.0))
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(old_no),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(new_no),
                    )
                    .child(div().w(px(12.0)).text_color(fg).child(prefix))
                    .child(div().flex_1().text_color(fg).child(line.content.clone()));
                if let Some(bg_col) = bg {
                    row = row.bg(bg_col);
                }
                diff_body = diff_body.child(row);
            }
        }
    } else {
        diff_body = diff_body.child(
            div()
                .text_size(px(14.0))
                .text_color(theme.text_muted)
                .child("Belum ada perubahan diff pada thread ini."),
        );
    }

    let left_panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(header)
        .child(diff_body);

    // Right panel: changed files, checkpoints, summary, and bottom actions (Batalkan turn U / Terima, commit C)
    let mut file_list = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("File berubah"),
    );
    for f in &detail.changed_files {
        let path = f.path.clone();
        let is_selected = selected_file.as_deref() == Some(path.as_str());
        let mut row = div()
            .id(SharedString::from(format!("diff-file-{}", f.path)))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(BUTTON_RADIUS))
            .cursor_pointer()
            .hover(|s| s.bg(theme.active_bg))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_diff_file = Some(path.clone());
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
            );
        if is_selected {
            row = row.bg(theme.active_bg);
        }
        file_list = file_list.child(row.test_support());
    }

    let mut cp_list = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("Checkpoint"),
    );
    for cp in &detail.checkpoints {
        let cid = cp.checkpoint_id.clone();
        let is_sel = app.state.selected_checkpoint_id.as_deref() == Some(cid.as_str());
        let mut row = div()
            .id(SharedString::from(format!("diff-cp-{}", cp.checkpoint_id)))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(BUTTON_RADIUS))
            .cursor_pointer()
            .text_size(px(13.0))
            .text_color(theme.text_secondary)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_checkpoint_id = Some(cid.clone());
                cx.notify();
            }))
            .child(cp.label.clone());
        if is_sel {
            row = row.bg(theme.active_bg).text_color(theme.text);
        }
        cp_list = cp_list.child(row.test_support());
    }

    let summary_block = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .child("Ringkasan"),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_secondary)
                .child(
                    detail
                        .diff_summary
                        .clone()
                        .unwrap_or_else(|| {
                            let (add, del) = detail
                                .changed_files
                                .iter()
                                .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
                            format!(
                                "{} file, +{add} -{del}. Batalkan turn mengembalikan file ke checkpoint sebelumnya; Terima meng-commit worktree {}.",
                                detail.changed_files.len(),
                                detail.shell.branch.clone().unwrap_or_default()
                            )
                        }),
                ),
        );

    let bottom_actions = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .mt_auto()
        .pt(px(12.0))
        .child(secondary_button(
            "btn-revert-turn",
            "Batalkan turn",
            Some("U"),
            theme,
            |this, _, _, cx| {
                this.state.rollback_active_turn();
                cx.notify();
            },
            cx,
        ))
        .child(primary_button(
            "btn-accept-commit",
            "Terima, commit",
            Some("C"),
            theme,
            |this, _, _, cx| {
                this.state.accept_and_commit();
                cx.notify();
            },
            cx,
        ));

    let right_panel = surface_panel(theme.child_panel_bg, theme.border)
        .w(px(360.0))
        .h_full()
        .px(px(18.0))
        .py(px(16.0))
        .gap(px(18.0))
        .child(file_list)
        .child(cp_list)
        .child(summary_block)
        .child(bottom_actions);

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(left_panel)
        .child(right_panel)
}
