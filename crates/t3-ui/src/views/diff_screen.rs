//! Diff screen from the target images: the selected file's lines in the
//! center panel, "Perubahan" (files, checkpoints, summary, actions) on the right.
use crate::theme::zpx;

use crate::app::EggspireApp;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::kit::{
    block_title, body, btn_outline, btn_solid, card, header, kv, line, panel_body, side_panel,
};
use gpui_kit::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use t3_proto::DiffLineKind;

pub fn render_diff_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let active_id = app.state.active_thread_id.clone().unwrap_or_default();
    let detail = app.state.store.thread_detail(&active_id).unwrap_or_default();
    let agent = app.state.agent_name(&detail.shell.model_selection.provider);
    let model = app.state.model_label(
        &detail.shell.model_selection.provider,
        &detail.shell.model_selection.model,
    );
    let selected_file = app
        .state
        .selected_diff_file
        .clone()
        .or_else(|| detail.diffs.first().map(|d| d.path.clone()));
    let active_diff = selected_file
        .as_deref()
        .and_then(|p| detail.diffs.iter().find(|d| d.path == p))
        .or_else(|| detail.diffs.first());

    // Center: file name, then the lines, tinted edge to edge.
    let mut content = body("diff-body");
    match active_diff {
        Some(file_diff) => {
            let mut code = div().mx(zpx(-32.0)).flex().flex_col().text_size(zpx(14.0));
            for l in file_diff.lines.iter().filter(|l| l.kind != DiffLineKind::Hunk) {
                let (bg, sign) = match l.kind {
                    DiffLineKind::Added => (Some(theme.diff_add_bg), "+"),
                    DiffLineKind::Removed => (Some(theme.diff_del_bg), "-"),
                    _ => (None, ""),
                };
                let no = l.new_line.or(l.old_line).map(|n| n.to_string()).unwrap_or_default();
                let mut row = div()
                    .flex()
                    .items_center()
                    .h(zpx(26.0))
                    .pl(zpx(12.0))
                    .pr(zpx(32.0))
                    .child(line(no).w(zpx(40.0)).mr(zpx(20.0)).flex().justify_end().text_color(theme.text_faint))
                    .child(line(sign).w(zpx(20.0)).flex_shrink_0())
                    .child(line(l.content.clone()).whitespace_nowrap().text_color(theme.text));
                if let Some(bg) = bg {
                    row = row.bg(bg);
                }
                code = code.child(row);
            }
            content = content
                .child(line(file_diff.path.clone()).text_size(zpx(15.0)).font_weight(FontWeight::MEDIUM))
                .child(code);
        }
        None => {
            content = content.child(
                line(if detail.is_running() {
                    "Diff muncul setelah agen selesai."
                } else {
                    "Belum ada perubahan."
                })
                .text_size(zpx(15.0))
                .text_color(theme.text_secondary),
            );
        }
    }
    let main = card(theme)
        .child(header(theme, detail.shell.title.clone(), Some(model), vec![]))
        .child(content);

    // Right: files, checkpoints, summary, actions.
    let mut files = div().flex().flex_col().gap(zpx(4.0)).mx(zpx(-12.0));
    for f in &detail.changed_files {
        let path = f.path.clone();
        let selected = selected_file.as_deref() == Some(f.path.as_str());
        let mut row = div()
            .id(SharedString::from(format!("diff-file-{}", f.path)))
            .flex()
            .items_center()
            .gap(zpx(10.0))
            .h(zpx(44.0))
            .px(zpx(12.0))
            .rounded(zpx(10.0))
            .text_size(zpx(14.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_diff_file = Some(path.clone());
                cx.notify();
            }))
            .child(line(f.path.clone()).flex_1().min_w(zpx(0.0)).truncate())
            .child(crate::views::kit::add_del(theme, f.additions, f.deletions));
        if selected {
            row = row.bg(theme.active_bg);
        } else {
            let hover = theme.active_bg;
            row = row.hover(move |s| s.bg(hover));
        }
        files = files.child(row.test_support());
    }

    let mut cps = div().flex().flex_col().gap(zpx(10.0));
    if !detail.checkpoints.is_empty() {
        cps = cps.child(block_title(theme, "Checkpoint"));
    }
    for (i, cp) in detail.checkpoints.iter().rev().enumerate() {
        let cid = cp.checkpoint_id.clone();
        let label = if cp.turn_count > 0 {
            format!("Turn {}", cp.turn_count)
        } else {
            cp.label.split(" \u{b7} ").next().unwrap_or_default().to_string()
        };
        let selected = app.state.selected_checkpoint_id.as_deref() == Some(cp.checkpoint_id.as_str());
        let mut row = div()
            .id(SharedString::from(format!("diff-cp-{}", cp.checkpoint_id)))
            .rounded(zpx(BUTTON_RADIUS))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_checkpoint_id = Some(cid.clone());
                cx.notify();
            }))
            .child(kv(
                theme,
                label,
                line(crate::state::relative_time(&cp.relative_time)).text_color(theme.text_tertiary),
                i > 0 && !selected,
            ));
        if selected {
            row = row.font_weight(FontWeight::MEDIUM);
        }
        cps = cps.child(row.test_support());
    }

    let summary = detail.diff_summary.clone().unwrap_or_else(|| {
        let (add, del) = detail
            .changed_files
            .iter()
            .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        format!("{agent} mengubah {} file, +{add} \u{2212}{del}.", detail.changed_files.len())
    });

    let actions = div()
        .flex()
        .gap(zpx(8.0))
        .child(
            btn_outline(theme, "btn-revert-turn", "Batalkan turn", Some("U"))
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.rollback_active_turn();
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            btn_solid(theme, "btn-accept-commit", "Terima, commit", Some("C"))
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.accept_and_commit();
                    cx.notify();
                }))
                .test_support(),
        );

    let right = side_panel(
        theme,
        app.state.inspector_width,
        "Perubahan",
        crate::views::chrome::panel_toggle(theme, crate::app::Drag::Inspector, cx).test_support(),
    ).child(
        panel_body("diff-panel")
            .child(files)
            .child(cps)
            .child(
                div()
                    .text_size(zpx(14.0))
                    .line_height(zpx(21.7))
                    .text_color(theme.text_secondary)
                    .child(summary),
            )
            .child(div().flex_1())
            .child(actions),
    );

    div()
        .flex()
        .flex_row()
        .size_full()
        .font_family(FONT_FAMILY)
        .child(main)
        .child(if app.state.inspector_collapsed {
            div().w(zpx(PANEL_GAP)).flex_shrink_0().into_any_element()
        } else {
            crate::views::chrome::resize_handle("resize-inspector", crate::app::Drag::Inspector, cx)
                .into_any_element()
        })
        .child(
            div()
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                .w(zpx(app.inspector_visual))
                .child(if app.state.inspector_collapsed && app.inspector_visual <= 120.0 {
                    crate::views::chrome::inspector_strip(theme, cx).into_any_element()
                } else {
                    right.into_any_element()
                }),
        )
}
