pub mod diff_screen;
pub mod kit;
pub mod main_screen;
pub mod providers_screen;
pub mod settings_screen;
pub mod thread_screen;

use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_RADIUS};
use gpui_kit::{
    ClickEvent, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

/// Base rounded panel (16px radius, subtle surface tint, zero nested boxes).
pub fn surface_panel(bg: gpui_kit::Hsla, border: gpui_kit::Hsla) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(bg)
        .border_1()
        .border_color(border)
        .rounded(px(PANEL_RADIUS))
        .overflow_hidden()
}

/// Primary action button: #3f3f46 + white text in BOTH Light & Dark themes,
/// with dimmed shortcut hint (opacity 0.55) right inside the button.
pub fn primary_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    theme: &EggspireTheme,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let mut el: Stateful<Div> = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(BUTTON_RADIUS))
        .bg(theme.btn_primary_bg)
        .text_color(theme.btn_primary_fg)
        .text_size(px(13.0))
        .font_family(FONT_FAMILY)
        .cursor_pointer()
        .on_click(cx.listener(on_click))
        .child(label.into());

    if let Some(sc) = shortcut {
        el = el.child(
            div()
                .text_size(px(12.0))
                .opacity(0.55)
                .child(sc),
        );
    }
    el.test_support()
}

/// Secondary button: transparent background, 1px border, 8px radius, dimmed shortcut inside.
pub fn secondary_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    theme: &EggspireTheme,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let mut el: Stateful<Div> = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(BUTTON_RADIUS))
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.text)
        .text_size(px(13.0))
        .font_family(FONT_FAMILY)
        .cursor_pointer()
        .hover(|s| s.bg(theme.active_bg))
        .on_click(cx.listener(on_click))
        .child(label.into());

    if let Some(sc) = shortcut {
        el = el.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_muted)
                .opacity(0.55)
                .child(sc),
        );
    }
    el.test_support()
}

/// Subtle text-only action button (no border, hover tint only).
pub fn ghost_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &EggspireTheme,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(BUTTON_RADIUS))
        .text_color(theme.text_secondary)
        .text_size(px(13.0))
        .font_family(FONT_FAMILY)
        .cursor_pointer()
        .hover(|s| s.bg(theme.active_bg).text_color(theme.text))
        .on_click(cx.listener(on_click))
        .child(label.into())
        .test_support()
}

/// Single-line `Judul / Nama model` header (16px semibold, model dimmer, title truncated).
pub fn single_line_thread_header(
    title: &str,
    model_name: &str,
    theme: &EggspireTheme,
) -> Div {
    let display_title = if title.chars().count() > 42 {
        let mut s: String = title.chars().take(41).collect();
        s.push('…');
        s
    } else {
        title.to_string()
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .overflow_hidden()
        .font_family(FONT_FAMILY)
        .text_size(px(16.0))
        .child(
            div()
                .text_color(theme.text)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .truncate()
                .child(display_title),
        )
        .child(div().text_color(theme.text_muted).child("/"))
        .child(
            div()
                .text_color(theme.text_tertiary)
                .flex_shrink_0()
                .child(model_name.to_string()),
        )
}
