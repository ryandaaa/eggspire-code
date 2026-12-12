//! Daftar kerja: what needs the user, what is ready to review, and a fold
//! for what finished today. Running threads live in the sidebar.
use crate::theme::zpx;

use crate::app::EggspireApp;
use crate::assets::icon;
use crate::theme::EggspireTheme;
use crate::views::kit::{body, btn_outline, btn_solid, card, header, line, section_title, work_row};
use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px, svg,
};
use t3_proto::ThreadShell;

pub fn render_main_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let (needs_you, ready_review, _running, done_today) = app.state.grouped_threads();

    let new_thread = btn_solid(theme, "btn-new-thread", "Thread baru", Some("N"))
        .on_click(cx.listener(|this, _, window, cx| this.new_task(window, cx)))
        .test_support()
        .into_any_element();

    let mut content = body("work-list").child(
        div()
            .w_full()
            .max_w(zpx(860.0))
            .child(crate::views::composer::composer(app, false, "", false, true, theme, cx)),
    );

    if needs_you.is_empty() && ready_review.is_empty() {
        let text = if !app.state.live && app.state.store.threads().is_empty() {
            "Belum terhubung ke server. Buka Pengaturan, tempel Pairing URL, lalu tekan Hubungkan."
        } else {
            "Tidak ada yang menunggu kamu."
        };
        content = content.child(
            line(text)
                .text_size(zpx(14.0))
                .text_color(theme.text_secondary),
        );
    }

    if !needs_you.is_empty() {
        let mut section = group().child(section_title(theme, "Perlu kamu"));
        for t in &needs_you {
            section = section.child(needs_you_row(app, t, theme, cx));
        }
        content = content.child(section);
    }

    let mut ready = group();
    if !ready_review.is_empty() {
        ready = ready.child(section_title(theme, "Siap direview"));
        for t in &ready_review {
            ready = ready.child(review_row(app, t, theme, cx));
        }
    }

    // "Sudah selesai hari ini": a quiet tile that unfolds the finished threads.
    let expanded = app.state.done_today_expanded;
    ready = ready.child(
        div()
            .id("toggle-done-today")
            .mt(zpx(8.0))
            .h(zpx(44.0))
            .rounded(zpx(10.0))
            .bg(theme.tile_bg)
            .flex()
            .items_center()
            .justify_between()
            .px(zpx(16.0))
            .text_size(zpx(14.0))
            .text_color(theme.text_secondary)
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.done_today_expanded = !this.state.done_today_expanded;
                cx.notify();
            }))
            .child(line("Sudah selesai hari ini"))
            .child(
                svg()
                    .path(icon(if expanded { "minus" } else { "plus" }))
                    .size(zpx(16.0))
                    .text_color(theme.text_secondary),
            )
            .test_support(),
    );
    if expanded {
        for t in &done_today {
            let sub = t.last_activity_summary().unwrap_or_else(|| {
                format!("{} selesai", app.state.agent_name(&t.model_selection.provider))
            });
            ready = ready.child(open_row(t, sub, div().into_any_element(), theme, cx));
        }
    }
    content = content.child(ready);

    card(theme)
        .child(header(theme, "Daftar kerja", None, vec![new_thread]))
        .child(content)
}

fn group() -> Div {
    div().flex().flex_col().gap(zpx(8.0)).max_w(zpx(820.0))
}

/// A row that opens its thread when clicked.
fn open_row(
    thread: &ThreadShell,
    sub: String,
    action: AnyElement,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl IntoElement {
    let tid = thread.id.clone();
    work_row(
        theme,
        SharedString::from(format!("thread-row-{}", thread.id)),
        thread.title.clone(),
        sub,
        action,
    )
    .on_click(cx.listener(move |this, _, _, cx| {
        this.state.open_thread(&tid);
        cx.notify();
    }))
    .test_support()
}

fn needs_you_row(
    app: &EggspireApp,
    thread: &ThreadShell,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl IntoElement {
    let agent = app.state.agent_name(&thread.model_selection.provider);
    let tid = thread.id.clone();
    let (sub, label, solid) = if thread.has_pending_approval() {
        let what = thread
            .pending_runtime_request
            .as_ref()
            .map(|r| r.kind.to_lowercase())
            .unwrap_or_default();
        let sub = if what.contains("command") || what.contains("exec") {
            format!("{agent} minta izin menjalankan perintah")
        } else {
            format!("{agent} minta izin")
        };
        (sub, "Periksa", true)
    } else {
        let err = thread.last_activity_summary().unwrap_or_else(|| "gagal".to_string());
        (format!("{agent} berhenti: {err}"), "Lihat error", false)
    };
    let id = SharedString::from(format!("act-{}", thread.id));
    let btn = if solid {
        btn_solid(theme, id, label, None)
    } else {
        btn_outline(theme, id, label, None)
    }
    .on_click(cx.listener(move |this, _, _, cx| {
        this.state.open_thread(&tid);
        cx.stop_propagation();
        cx.notify();
    }))
    .test_support()
    .into_any_element();
    open_row(thread, sub, btn, theme, cx)
}

fn review_row(
    app: &EggspireApp,
    thread: &ThreadShell,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl IntoElement {
    let agent = app.state.agent_name(&thread.model_selection.provider);
    let sub = if thread.changed_files_count > 0 {
        format!("{agent} mengubah {} file", thread.changed_files_count)
    } else {
        thread
            .last_activity_summary()
            .unwrap_or_else(|| format!("{agent} selesai"))
    };
    let tid = thread.id.clone();
    let btn = btn_outline(theme, SharedString::from(format!("review-{}", thread.id)), "Review diff", None)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.open_thread(&tid);
            this.state.open_diff();
            cx.stop_propagation();
            cx.notify();
        }))
        .test_support()
        .into_any_element();
    open_row(thread, sub, btn, theme, cx)
}
