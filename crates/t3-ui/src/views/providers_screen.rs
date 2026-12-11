use crate::app::EggspireApp;
use crate::state::ActiveScreen;
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{ghost_button, primary_button, secondary_button, surface_panel};
use crate::state::UiRpcIntent;
use gpui_kit::component::input::Input;
use gpui_kit::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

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
        )
        .child(secondary_button(
            "btn-providers-refresh",
            "Periksa ulang",
            None,
            theme,
            |this, _, _, cx| {
                this.state.status_notice = Some("Memeriksa ulang provider…".to_string());
                this.state.emit(UiRpcIntent::RefreshProviders);
                cx.notify();
            },
            cx,
        ));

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
        let enabled = prov.enabled;
        let installed = prov.installed;
        let needs_login = installed && prov.auth.status == "unauthenticated";
        let initial = display_name
            .chars()
            .next()
            .unwrap_or('P')
            .to_string();
        let mut status_line = if !enabled {
            "Nonaktif".to_string()
        } else if !installed {
            "CLI belum terpasang di mesin server".to_string()
        } else if needs_login {
            format!("Perlu login di mesin server ({})", login_hint(&prov.driver))
        } else if is_ready {
            prov.auth.label.clone().unwrap_or_else(|| "Siap".to_string())
        } else {
            prov.message.clone().unwrap_or_else(|| prov.status.clone())
        };
        if let Some(v) = &prov.version {
            status_line.push_str(&format!(" · v{v}"));
        }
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
                    if enabled { "Nonaktifkan" } else { "Aktifkan" },
                    None,
                    theme,
                    move |this, _, _, cx| {
                        this.state.toggle_provider(&pid);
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
    )
    .child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().child(Input::new(&app.acp_search_input).id("input-acp-search")))
            .child(secondary_button(
                "btn-acp-search",
                "Cari",
                None,
                theme,
                |this, _, _, cx| {
                    this.state.search_acp();
                    cx.notify();
                },
                cx,
            )),
    );
    if acp_agents.is_empty() {
        acp_col = acp_col.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_tertiary)
                .child("Tekan Cari untuk memuat daftar agen dari ACP Registry."),
        );
    }

    for agent in &acp_agents {
        let aid = agent.id.clone();
        let installed = agent.installed;
        let btn = if installed {
            secondary_button(
                SharedString::from(format!("btn-acp-{}", agent.id)),
                if app.state.live { "Terpasang" } else { "Hapus" },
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
                .child("Agen yang dipasang muncul sebagai provider dan bisa dipilih di composer."),
        )
        .child(ghost_button(
            "btn-local-acp",
            "Muat ulang",
            theme,
            |this, _, _, cx| {
                this.state.emit(UiRpcIntent::RefreshProviders);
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
                .id("providers-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(12.0))
                .px(px(20.0))
                .py(px(8.0))
                .overflow_y_scroll()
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

fn login_hint(driver: &str) -> &'static str {
    match driver {
        "claudeAgent" => "claude login",
        "codex" => "codex login",
        "kiro" => "kiro-cli login",
        _ => "login CLI agen",
    }
}
