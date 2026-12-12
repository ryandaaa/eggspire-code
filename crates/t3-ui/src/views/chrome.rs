//! Window chrome: the top bar with panel toggles and Windows-style window buttons,
//! the collapsed sidebar strip and the drag handles that resize the side panels.
use crate::theme::zpx;

use crate::app::{Drag, EggspireApp};
use crate::assets::icon;
use crate::state::ActiveScreen;
use crate::theme::EggspireTheme;
use gpui_kit::{
    Context, CursorStyle, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ResizeEdge, Stateful, StatefulInteractiveElement, Styled, TestSupportExt,
    WindowControlArea, div, svg,
};

pub const TITLEBAR_HEIGHT: f32 = 36.0;

fn icon_button(theme: &EggspireTheme, id: &'static str, name: &str, size: f32) -> Stateful<Div> {
    let hover = theme.active_bg;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(zpx(size))
        .rounded(zpx(8.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(svg().path(icon(name)).size(zpx(18.0)).text_color(theme.icon))
}

fn window_button(
    theme: &EggspireTheme,
    id: &'static str,
    name: &str,
    area: WindowControlArea,
    danger: bool,
) -> Stateful<Div> {
    let hover = if danger { gpui_kit::rgb(0xe81123).into() } else { theme.active_bg };
    let mut b = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(zpx(46.0))
        .h(zpx(TITLEBAR_HEIGHT))
        .cursor_pointer()
        .window_control_area(area)
        .hover(move |s| s.bg(hover))
        .child(svg().path(icon(name)).size(zpx(16.0)).text_color(theme.icon));
    if danger {
        b = b.hover(move |s| s.bg(hover).text_color(gpui_kit::rgb(0xffffff)));
    }
    b
}

pub fn titlebar(theme: &EggspireTheme) -> Div {
    div()
        .flex_shrink_0()
        .h(zpx(TITLEBAR_HEIGHT))
        .flex()
        .items_center()
        .child(
            div()
                .id("titlebar-drag")
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
        )
        .child(
            window_button(theme, "win-min", "minus", WindowControlArea::Min, false)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            window_button(theme, "win-max", "maximize", WindowControlArea::Max, false)
                .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            window_button(theme, "win-close", "close", WindowControlArea::Close, true)
                .on_click(|_, window, _| window.remove_window()),
        )
}

/// Collapse/expand button that lives inside the panel it controls.
pub fn panel_toggle(
    theme: &EggspireTheme,
    which: Drag,
    cx: &mut Context<EggspireApp>,
) -> Stateful<Div> {
    let (id, name) = match which {
        Drag::Sidebar => ("toggle-sidebar", "sidebar"),
        Drag::Inspector => ("toggle-inspector", "panel-right"),
    };
    icon_button(theme, id, name, 30.0).on_click(cx.listener(move |this, _, _, cx| {
        match which {
            Drag::Sidebar => this.state.sidebar_collapsed = !this.state.sidebar_collapsed,
            Drag::Inspector => this.state.inspector_collapsed = !this.state.inspector_collapsed,
        }
        cx.notify();
    }))
}

/// Narrow strip left in place of the collapsed right panel, holding its toggle.
pub fn inspector_strip(theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Div {
    div()
        .w(zpx(56.0))
        .h_full()
        .flex_shrink_0()
        .pt(zpx(14.0))
        .flex()
        .flex_col()
        .items_center()
        .child(panel_toggle(theme, Drag::Inspector, cx).test_support())
}

/// Narrow icon-only sidebar shown while the full one is collapsed.
pub fn sidebar_strip(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Stateful<Div> {
    let screen = app.state.active_screen;
    let item = |id: &'static str, name: &str, active: bool| {
        let mut b = icon_button(theme, id, name, 40.0);
        if active {
            b = b.bg(theme.active_bg);
        }
        b
    };
    div()
        .id("sidebar-strip")
        .w(zpx(56.0))
        .h_full()
        .flex_shrink_0()
        .py(zpx(10.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(zpx(4.0))
        .child(panel_toggle(theme, Drag::Sidebar, cx).mb(zpx(8.0)).test_support())
        .child(
            item("strip-search", "search", false)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_search(window, cx)))
                .test_support(),
        )
        .child(
            item("strip-main", "list", screen == ActiveScreen::Main)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Main;
                    cx.notify();
                }))
                .test_support(),
        )
        .child(div().flex_1())
        .child(
            item("strip-providers", "plug", screen == ActiveScreen::Providers)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Providers;
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            item("strip-settings", "gear", screen == ActiveScreen::Settings)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_screen = ActiveScreen::Settings;
                    cx.notify();
                }))
                .test_support(),
        )
}

/// A thin draggable bar between panels that resizes one of them.
pub fn resize_handle(id: &'static str, drag: Drag, cx: &mut Context<EggspireApp>) -> Stateful<Div> {
    div()
        .id(id)
        .w(zpx(8.0))
        .h_full()
        .flex_shrink_0()
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.drag = Some(drag);
                cx.notify();
            }),
        )
}

/// Invisible edge/corner grips so a borderless window can still be resized.
pub fn edge_grips() -> Vec<Stateful<Div>> {
    let g = 5.0_f32;
    let grip = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().id(id).absolute().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, _| window.start_window_resize(edge),
        )
    };
    vec![
        grip("edge-top", ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top(zpx(0.0)).left(zpx(g)).right(zpx(g)).h(zpx(g)),
        grip("edge-bottom", ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom(zpx(0.0)).left(zpx(g)).right(zpx(g)).h(zpx(g)),
        grip("edge-left", ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left(zpx(0.0)).top(zpx(g)).bottom(zpx(g)).w(zpx(g)),
        grip("edge-right", ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right(zpx(0.0)).top(zpx(g)).bottom(zpx(g)).w(zpx(g)),
        grip("edge-tl", ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top(zpx(0.0)).left(zpx(0.0)).size(zpx(g)),
        grip("edge-tr", ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top(zpx(0.0)).right(zpx(0.0)).size(zpx(g)),
        grip("edge-bl", ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)
            .bottom(zpx(0.0)).left(zpx(0.0)).size(zpx(g)),
        grip("edge-br", ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)
            .bottom(zpx(0.0)).right(zpx(0.0)).size(zpx(g)),
    ]
}
