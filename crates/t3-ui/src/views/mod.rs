use crate::theme::zpx;
pub mod chrome;
pub mod composer;
pub mod diff_screen;
pub mod kit;
pub mod main_screen;
pub mod markdown;
pub mod providers_screen;
pub mod settings_screen;
pub mod thread_screen;

use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY};
use gpui_kit::{
    ClickEvent, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};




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
        .px(zpx(8.0))
        .py(zpx(5.0))
        .rounded(zpx(BUTTON_RADIUS))
        .text_color(theme.text_secondary)
        .text_size(zpx(13.0))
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
        .gap(zpx(6.0))
        .min_w_0()
        .overflow_hidden()
        .font_family(FONT_FAMILY)
        .text_size(zpx(16.0))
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
