//! Shared building blocks taken from the approved target images: the left
//! sidebar, page headers, buttons and list rows. Every screen draws with
//! these so the same kind of element has the same size everywhere.
use crate::theme::zpx;

use crate::app::EggspireApp;
use crate::assets::icon;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, PANEL_RADIUS, SIDEBAR_WIDTH};
use gpui_kit::{
    AnyElement, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, TestSupportExt, div,
    px, svg,
};

/// One line of text in a fixed 20px line box, so rows with mixed font sizes
/// still center on the same axis.
pub fn line(s: impl Into<SharedString>) -> Div {
    div().line_height(zpx(20.0)).child(s.into())
}

/// Dimmed keyboard hint inside a button.
pub fn kbd(k: impl Into<SharedString>) -> Div {
    line(k)
        .ml(zpx(8.0))
        .opacity(0.55)
        .font_weight(FontWeight::NORMAL)
}

fn btn_base(id: impl Into<ElementId>, label: impl Into<SharedString>, key: Option<&str>) -> Stateful<Div> {
    let mut b = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .h(zpx(40.0))
        .rounded(zpx(BUTTON_RADIUS))
        .text_size(zpx(14.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(line(label));
    if let Some(k) = key {
        b = b.child(kbd(k.to_string()));
    }
    b
}

/// Solid button: #3f3f46 with white text in both themes.
pub fn btn_solid(
    theme: &EggspireTheme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    key: Option<&str>,
) -> Stateful<Div> {
    btn_base(id, label, key)
        .px(zpx(16.0))
        .bg(theme.btn_primary_bg)
        .text_color(theme.btn_primary_fg)
}

/// Outlined button.
pub fn btn_outline(
    theme: &EggspireTheme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    key: Option<&str>,
) -> Stateful<Div> {
    btn_base(id, label, key)
        .px(zpx(14.0))
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.text)
}

/// The white center panel.
pub fn card(theme: &EggspireTheme) -> Div {
    div()
        .flex_1()
        .min_w(zpx(0.0))
        .h_full()
        .bg(theme.main_panel_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(zpx(PANEL_RADIUS))
        .flex()
        .flex_col()
        .overflow_hidden()
}

/// Title bar of a center panel: "Title / model", actions on the right and a
/// thin rule under it.
pub fn header(
    theme: &EggspireTheme,
    title: impl Into<SharedString>,
    model: Option<String>,
    actions: Vec<AnyElement>,
) -> Div {
    let mut h1 = div()
        .flex()
        .items_center()
        .gap(zpx(6.0))
        .min_w(zpx(0.0))
        .text_size(zpx(20.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(line(title).line_height(zpx(28.0)).truncate());
    if let Some(m) = model.filter(|m| !m.is_empty()) {
        h1 = h1.child(
            line(format!("/ {m}"))
                .line_height(zpx(28.0))
                .flex_shrink_0()
                .text_color(theme.text_muted),
        );
    }
    div()
        .h(zpx(72.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(zpx(12.0))
        .px(zpx(32.0))
        .border_b_1()
        .border_color(theme.border)
        .child(h1)
        .child(div().flex_1())
        .children(actions)
}

/// Scrollable content area under a center panel header.
pub fn body(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h(zpx(0.0))
        .overflow_y_scroll()
        .pt(zpx(24.0))
        .px(zpx(32.0))
        .pb(zpx(24.0))
        .flex()
        .flex_col()
        .gap(zpx(28.0))
}

/// Grey section heading inside a panel ("Perlu kamu", "File diubah").
pub fn block_title(theme: &EggspireTheme, s: impl Into<SharedString>) -> Div {
    line(s)
        .text_size(zpx(14.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_tertiary)
}

pub fn section_title(theme: &EggspireTheme, s: impl Into<SharedString>) -> Div {
    block_title(theme, s).pb(zpx(4.0))
}

/// A work list row: title, one line under it, one action on the right.
pub fn work_row(
    theme: &EggspireTheme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    sub: impl Into<SharedString>,
    action: AnyElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(zpx(16.0))
        .py(zpx(14.0))
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w(zpx(0.0))
                .flex()
                .flex_col()
                .gap(zpx(4.0))
                .child(
                    line(title)
                        .text_size(zpx(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate(),
                )
                .child(
                    line(sub)
                        .text_size(zpx(14.0))
                        .text_color(theme.text_secondary)
                        .truncate(),
                ),
        )
        .child(action)
}

fn nav_row(
    theme: &EggspireTheme,
    id: impl Into<ElementId>,
    ic: &str,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    let mut row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(zpx(12.0))
        .h(zpx(40.0))
        .px(zpx(10.0))
        .rounded(zpx(BUTTON_RADIUS))
        .text_size(zpx(15.0))
        .text_color(theme.text)
        .cursor_pointer()
        .child(
            svg()
                .path(icon(ic))
                .size(zpx(18.0))
                .flex_shrink_0()
                .text_color(theme.icon),
        )
        .child(line(label).flex_1().truncate());
    if active {
        row = row.bg(theme.active_bg);
    } else {
        let hover = theme.active_bg;
        row = row.hover(move |s| s.bg(hover));
    }
    row
}

fn group_label(theme: &EggspireTheme, s: &str) -> Div {
    line(s.to_string())
        .text_size(zpx(13.0))
        .text_color(theme.text_tertiary)
        .pt(zpx(22.0))
        .pb(zpx(6.0))
        .px(zpx(10.0))
}

/// The left sidebar from the target images: name, search, Daftar kerja,
/// running threads (title + agent only), projects, Provider, Pengaturan.
pub fn sidebar(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Stateful<Div> {
    let state = &app.state;
    let screen = state.active_screen;
    let (_, _, running, _) = state.grouped_threads();
    let open_thread = match screen {
        ActiveScreen::Thread | ActiveScreen::Diff => state.active_thread_id.clone(),
        _ => None,
    };
    let split = state.split_thread_id.clone();

    let mut col = div()
        .id("sidebar")
        .w(zpx(state.sidebar_width))
        .h_full()
        .flex_shrink_0()
        .pt(zpx(14.0))
        .pr(zpx(8.0))
        .pb(zpx(10.0))
        .pl(zpx(10.0))
        .flex()
        .flex_col()
        .gap(zpx(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(zpx(30.0))
                .mb(zpx(22.0))
                .pl(zpx(10.0))
                .child(
                    line("Eggspire Code")
                        .text_size(zpx(17.0))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    crate::views::chrome::panel_toggle(theme, crate::app::Drag::Sidebar, cx)
                        .test_support(),
                ),
        )
        .child(
            div()
                .id("sidebar-search")
                .flex()
                .items_center()
                .gap(zpx(10.0))
                .h(zpx(40.0))
                .mb(zpx(14.0))
                .px(zpx(12.0))
                .rounded(zpx(BUTTON_RADIUS))
                .bg(theme.search_bg)
                .border_1()
                .border_color(theme.border)
                .text_color(theme.text_tertiary)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.toggle_search(window, cx)))
                .child(line("Cari thread atau file").flex_1().text_size(zpx(14.0)))
                .child(line("Ctrl K").text_size(zpx(12.0)).text_color(theme.text_faint))
                .test_support(),
        )
        .child(
            nav_row(theme, "nav-main", "list", "Daftar kerja", screen == ActiveScreen::Main)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Main;
                    cx.notify();
                }))
                .test_support(),
        );

    if !running.is_empty() {
        col = col.child(group_label(theme, "Sedang berjalan"));
        for thread in &running {
            let tid = thread.id.clone();
            let active = open_thread.as_deref() == Some(thread.id.as_str())
                || split.as_deref() == Some(thread.id.as_str());
            let mut row = div()
                .id(SharedString::from(format!("running-{}", thread.id)))
                .flex()
                .flex_col()
                .justify_center()
                .gap(zpx(2.0))
                .h(zpx(52.0))
                .px(zpx(10.0))
                .rounded(zpx(BUTTON_RADIUS))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.open_thread(&tid);
                    cx.notify();
                }))
                .child(line(thread.title.clone()).text_size(zpx(15.0)).truncate())
                .child(
                    line(state.agent_name(&thread.model_selection.provider))
                        .text_size(zpx(13.0))
                        .text_color(theme.text_tertiary)
                        .truncate(),
                );
            if active {
                row = row.bg(theme.active_bg);
            } else {
                let hover = theme.active_bg;
                row = row.hover(move |s| s.bg(hover));
            }
            col = col.child(row.test_support());
        }
    }

    let projects = state.store.projects();
    if !projects.is_empty() {
        col = col.child(group_label(theme, "Project"));
        for proj in projects {
            let pid = proj.id.clone();
            let active = open_thread.is_some()
                && state.active_project_id.as_deref() == Some(proj.id.as_str());
            col = col.child(
                nav_row(
                    theme,
                    SharedString::from(format!("proj-{}", proj.id)),
                    "folder",
                    proj.title.clone(),
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.active_project_id = Some(pid.clone());
                    this.state.active_screen = ActiveScreen::Main;
                    cx.notify();
                }))
                .test_support(),
            );
        }
    }

    col.child(div().flex_1())
        .child(
            nav_row(theme, "nav-providers", "plug", "Provider", screen == ActiveScreen::Providers)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Providers;
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            nav_row(theme, "nav-settings", "gear", "Pengaturan", screen == ActiveScreen::Settings)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Settings;
                    cx.notify();
                }))
                .test_support(),
        )
}

/// Running text with one bold span, wrapping as one paragraph.
pub fn rich(before: &str, bold: &str, after: &str) -> gpui_kit::StyledText {
    let text = format!("{before}{bold}{after}");
    let range = before.len()..before.len() + bold.len();
    gpui_kit::StyledText::new(text).with_highlights(vec![(
        range,
        gpui_kit::HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        },
    )])
}

/// Agent text with `code` and **bold** shown in semibold, markers removed.
pub fn md_inline(src: &str) -> gpui_kit::StyledText {
    let mut text = String::with_capacity(src.len());
    let mut ranges = Vec::new();
    let mut rest = src;
    while !rest.is_empty() {
        let (open, close) = if rest.starts_with("**") {
            ("**", "**")
        } else if rest.starts_with('`') {
            ("`", "`")
        } else {
            let ch = rest.chars().next().unwrap();
            text.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        };
        let after = &rest[open.len()..];
        match after.find(close) {
            Some(end) if end > 0 && !after[..end].contains('\n') => {
                let start = text.len();
                text.push_str(&after[..end]);
                ranges.push((start..text.len(), gpui_kit::HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..Default::default()
                }));
                rest = &after[end + close.len()..];
            }
            _ => {
                text.push_str(open);
                rest = after;
            }
        }
    }
    gpui_kit::StyledText::new(text).with_highlights(ranges)
}

/// The user's message, right-aligned in a soft bubble.
pub fn bubble(theme: &EggspireTheme, text: impl Into<SharedString>, bg: gpui_kit::Hsla, max: f32) -> Div {
    div().flex().justify_end().child(
        div()
            .max_w(zpx(max))
            .bg(bg)
            .rounded(zpx(12.0))
            .px(zpx(16.0))
            .py(zpx(12.0))
            .text_size(zpx(15.0))
            .line_height(zpx(22.5))
            .text_color(theme.text)
            .child(text.into()),
    )
}

/// A side panel: title bar (no rule) on the softer surface.
pub fn side_panel(
    theme: &EggspireTheme,
    width: f32,
    title: impl Into<SharedString>,
    action: impl IntoElement,
) -> Div {
    div()
        .w(zpx(width))
        .h_full()
        .flex_shrink_0()
        .bg(theme.child_panel_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(zpx(PANEL_RADIUS))
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .h(zpx(72.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .pl(zpx(24.0))
                .pr(zpx(14.0))
                .gap(zpx(8.0))
                .child(
                    line(title)
                        .flex_1()
                        .line_height(zpx(28.0))
                        .text_size(zpx(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate(),
                )
                .child(action),
        )
}

pub fn panel_body(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h(zpx(0.0))
        .overflow_y_scroll()
        .px(zpx(24.0))
        .pb(zpx(24.0))
        .flex()
        .flex_col()
        .gap(zpx(28.0))
}

/// Label on the left, value on the right.
pub fn kv(theme: &EggspireTheme, left: impl Into<SharedString>, right: Div, dim: bool) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(zpx(12.0))
        .text_size(zpx(14.0))
        .text_color(if dim { theme.text_secondary } else { theme.text })
        .child(line(left).truncate().min_w(zpx(0.0)))
        .child(right.flex_shrink_0())
}

/// "+14 −2" in green and red; a zero count is left out.
pub fn add_del(theme: &EggspireTheme, add: usize, del: usize) -> Div {
    let mut d = div().flex().gap(zpx(4.0));
    if add > 0 || del == 0 {
        d = d.child(line(format!("+{add}")).text_color(theme.diff_add_fg));
    }
    if del > 0 {
        d = d.child(line(format!("\u{2212}{del}")).text_color(theme.diff_del_fg));
    }
    d
}
