use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{ghost_button, primary_button, secondary_button, surface_panel};
use gpui_kit::{Context, Div, IntoElement, ParentElement, SharedString, Styled, div, px};

pub fn render_providers_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let config = app.state.store.config();
    let acp_agents = app.state.store.acp_agents();

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(20.0))
        .py(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(ghost_button(
                    "btn-providers-back",
                    "← Daftar kerja",
                    theme,
                    |this, _, _, cx| {
                        this.state.active_screen = ActiveScreen::Main;
                        cx.notify();
                    },
                    cx,
                ))
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Provider"),
                ),
        );

    // Built-in providers section ("Bawaan": Claude, Codex, Kiro with 32x32 1:1 logo slot)
    let mut builtin_col = div().flex().flex_col().gap(px(8.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("Bawaan"),
    );

    for prov in &config.providers {
        let display_name = prov.display_name.clone().unwrap_or_else(|| prov.driver.clone());
        let is_ready = prov.status == "ready";
        let initial = display_name
            .chars()
            .next()
            .unwrap_or('P')
            .to_string();
        let status_line = prov.auth.label.clone().unwrap_or_else(|| {
            if is_ready {
                "Terhubung".to_string()
            } else if prov.installed {
                "Perlu login".to_string()
            } else {
                "Belum terpasang".to_string()
            }
        });
        let pid = prov.instance_id.clone();

        builtin_col = builtin_col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .py(px(10.0))
                .px(px(10.0))
                .rounded(px(BUTTON_RADIUS))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        // 32x32 1:1 logo placeholder square (per HANDOFF.md §9c)
                        .child(
                            div()
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(8.0))
                                .bg(theme.active_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(initial),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(theme.text)
                                        .child(display_name),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(theme.text_tertiary)
                                        .child(status_line),
                                ),
                        ),
                )
                .child(secondary_button(
                    SharedString::from(format!("btn-prov-{}", prov.instance_id)),
                    if is_ready { "Kelola" } else { "Hubungkan" },
                    None,
                    theme,
                    move |this, _, _, cx| {
                        this.state.status_notice = Some(format!("Membuka pengaturan provider {pid}"));
                        cx.notify();
                    },
                    cx,
                )),
        );
    }

    // ACP Registry section ("Dari ACP Registry")
    let mut acp_col = div().flex().flex_col().gap(px(8.0)).pt(px(12.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("Dari ACP Registry"),
    );

    for agent in &acp_agents {
        let aid = agent.id.clone();
        let installed = agent.installed;
        let btn = if installed {
            secondary_button(
                SharedString::from(format!("btn-acp-{}", agent.id)),
                "Hapus",
                None,
                theme,
                move |this, _, _, cx| {
                    this.state.toggle_acp_agent_install(&aid);
                    cx.notify();
                },
                cx,
            )
            .into_any_element()
        } else {
            primary_button(
                SharedString::from(format!("btn-acp-{}", agent.id)),
                "Pasang",
                None,
                theme,
                move |this, _, _, cx| {
                    this.state.toggle_acp_agent_install(&aid);
                    cx.notify();
                },
                cx,
            )
            .into_any_element()
        };

        acp_col = acp_col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .py(px(10.0))
                .px(px(10.0))
                .rounded(px(BUTTON_RADIUS))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.text)
                                .child(agent.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.text_tertiary)
                                .child(agent.description.clone().unwrap_or_default()),
                        ),
                )
                .child(btn),
        );
    }

    // Local ACP command link at bottom
    let local_acp = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pt(px(16.0))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_secondary)
                .child("Atau pakai agent ACP lokal lewat perintah CLI kustom."),
        )
        .child(ghost_button(
            "btn-local-acp",
            "Tambah perintah lokal",
            theme,
            |this, _, _, cx| {
                this.state.status_notice = Some("Masukkan perintah ACP lokal di Pengaturan".to_string());
                cx.notify();
            },
            cx,
        ));

    let panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(header)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(12.0))
                .px(px(20.0))
                .py(px(8.0))
                .child(builtin_col)
                .child(acp_col)
                .child(local_acp),
        );

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(panel)
}
