//! Pengaturan from the target image: the server pairing field and the theme,
//! plus the project field the app needs to add a repo. Ctrl K palette below.

use crate::app::EggspireApp;
use crate::theme::ThemeMode;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY};
use crate::views::ghost_button;
use crate::views::kit::{body, btn_outline, btn_solid, card, header, line, section_title};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    Context, Div, Entity, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

fn field(theme: &EggspireTheme, input: &Entity<InputState>, id: &'static str) -> Div {
    div()
        .flex_1()
        .h(px(40.0))
        .rounded(px(8.0))
        .bg(theme.tile_bg)
        .px(px(4.0))
        .flex()
        .items_center()
        .text_size(px(14.0))
        .child(Input::new(input).id(id).appearance(false))
}

pub fn render_settings_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let server = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(section_title(theme, "Server"))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(field(theme, &app.pairing_input, "input-pairing"))
                .child(
                    btn_solid(theme, "btn-pair", "Hubungkan", None)
                        .on_click(cx.listener(|this, _, window, cx| this.pair(window, cx)))
                        .test_support(),
                ),
        );

    let project = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(section_title(theme, "Project"))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(field(theme, &app.project_path_input, "input-project-path"))
                .child(
                    btn_outline(theme, "btn-add-project", "Tambah", None)
                        .on_click(cx.listener(|this, _, window, cx| this.add_project(window, cx)))
                        .test_support(),
                ),
        );

    let light = app.state.theme_mode == ThemeMode::Light;
    let pick = |id: &'static str, label: &'static str, active: bool, mode: ThemeMode| {
        let b = if active { btn_solid(theme, id, label, None) } else { btn_outline(theme, id, label, None) };
        b.on_click(cx.listener(move |this, _, _, cx| {
            this.state.theme_mode = mode;
            cx.notify();
        }))
        .test_support()
    };
    let look = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(section_title(theme, "Tampilan"))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .py(px(14.0))
                .child(line("Tema").flex_1().text_size(px(15.0)))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(pick("btn-theme-light", "Terang", light, ThemeMode::Light))
                        .child(pick("btn-theme-dark", "Gelap", !light, ThemeMode::Dark)),
                ),
        );

    let content = body("settings-body").child(
        div()
            .max_w(px(820.0))
            .flex()
            .flex_col()
            .gap(px(28.0))
            .child(server)
            .child(project)
            .child(look),
    );

    div()
        .flex()
        .size_full()
        .font_family(FONT_FAMILY)
        .child(card(theme).child(header(theme, "Pengaturan", None, vec![])).child(content))
}

/// Milestone 2 `Ctrl K` search palette overlay across threads & files.
pub fn render_search_palette(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl gpui_kit::IntoElement {
    let matches = app.state.search_results();
    let mut list = div().flex().flex_col().gap(px(4.0));
    for t in matches {
        let tid = t.id.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("search-hit-{}", t.id)))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(BUTTON_RADIUS))
                .cursor_pointer()
                .hover(|s| s.bg(theme.active_bg))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_from_search(&tid, window, cx);
                }))
                .child(div().text_size(px(14.0)).text_color(theme.text).truncate().child(t.title.clone()))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(format!("{} · {}", t.work_group().label(), t.branch.clone().unwrap_or_default())),
                )
                .test_support(),
        );
    }

    div()
        .id("search-palette-overlay")
        .absolute()
        .top(px(48.0))
        .left(px(120.0))
        .right(px(120.0))
        .p(px(18.0))
        .rounded(px(16.0))
        .bg(theme.main_panel_bg)
        .border_1()
        .border_color(theme.border_strong)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .font_family(FONT_FAMILY)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().flex_1().child(Input::new(&app.search_input).id("input-search")))
                .child(ghost_button(
                    "btn-close-search",
                    "Tutup  Esc",
                    theme,
                    |this, _, window, cx| {
                        this.toggle_search(window, cx);
                    },
                    cx,
                )),
        )
        .child(list)
        .test_support()
}

