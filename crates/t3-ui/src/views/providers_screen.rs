//! Provider screen from the target image: built-in agents, then agents from
//! the ACP Registry with a search field.
use crate::theme::zpx;

use crate::app::EggspireApp;
use crate::theme::{EggspireTheme, FONT_FAMILY};
use crate::views::kit::{block_title, body, btn_outline, btn_solid, card, header, line, section_title};
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, img, px, svg,
};

/// The agent's real logo, or an empty slot of the same size when it has none.
fn logo(theme: &EggspireTheme, id: &str) -> AnyElement {
    let slot = div().size(zpx(32.0)).flex_shrink_0().flex().items_center().justify_center();
    match crate::assets::agent_logo(id) {
        Some((path, true)) => slot.child(svg().path(path).size(zpx(24.0)).text_color(theme.text)).into_any_element(),
        Some((path, false)) => slot.child(img(path).size(zpx(24.0))).into_any_element(),
        None => slot.into_any_element(),
    }
}

fn prov_row(theme: &EggspireTheme, id: &str, name: String, detail: String, action: AnyElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(zpx(16.0))
        .py(zpx(14.0))
        .child(logo(theme, id))
        .child(
            div()
                .flex_1()
                .min_w(zpx(0.0))
                .flex()
                .items_center()
                .gap(zpx(10.0))
                .child(line(name).text_size(zpx(15.0)).font_weight(FontWeight::MEDIUM).flex_shrink_0())
                .child(line(detail).text_size(zpx(14.0)).text_color(theme.text_secondary).truncate()),
        )
        .child(action)
}

pub fn render_providers_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let config = app.state.store.config();
    let acp_agents = app.state.store.acp_agents();

    let mut builtin = div().flex().flex_col().gap(zpx(4.0)).child(section_title(theme, "Bawaan"));
    for prov in &config.providers {
        let name = prov.display_name.clone().unwrap_or_else(|| prov.driver.clone());
        let detail = if !prov.enabled {
            "Nonaktif".to_string()
        } else if !prov.installed {
            "CLI belum terpasang di server".to_string()
        } else if prov.auth.status == "unauthenticated" {
            format!("Belum login, jalankan {} di server", login_hint(&prov.driver))
        } else if prov.status == "ready" {
            prov.auth.label.as_deref().and_then(|l| l.rsplit(" \u{b7} ").next()).filter(|l| !l.starts_with("Terhubung"))
                .map(|plan| format!("Masuk, {plan}")).unwrap_or_else(|| "Masuk".to_string())
        } else {
            prov.message.clone().unwrap_or_else(|| prov.status.clone())
        };
        let pid = prov.instance_id.clone();
        let id = SharedString::from(format!("btn-prov-{}", prov.instance_id));
        let btn = if prov.enabled {
            btn_outline(theme, id, "Nonaktifkan", None)
        } else {
            btn_solid(theme, id, "Aktifkan", None)
        }
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.toggle_provider(&pid);
            cx.notify();
        }))
        .test_support()
        .into_any_element();
        builtin = builtin.child(prov_row(theme, &prov.driver, name, detail, btn));
    }

    let search = div()
        .w(zpx(260.0))
        .h(zpx(38.0))
        .rounded(zpx(8.0))
        .bg(theme.tile_bg)
        .px(zpx(4.0))
        .flex()
        .items_center()
        .text_size(zpx(14.0))
        .child(Input::new(&app.acp_search_input).id("input-acp-search").appearance(false));
    let mut registry = div().flex().flex_col().gap(zpx(4.0)).child(
        div()
            .flex()
            .items_center()
            .gap(zpx(12.0))
            .pb(zpx(4.0))
            .child(block_title(theme, "Dari ACP Registry").flex_1())
            .child(search),
    );
    if acp_agents.is_empty() {
        registry = registry.child(
            line("Tekan Enter di kolom cari untuk memuat daftar agent.")
                .py(zpx(14.0))
                .text_size(zpx(14.0))
                .text_color(theme.text_secondary),
        );
    }
    for agent in &acp_agents {
        let aid = agent.id.clone();
        let id = SharedString::from(format!("btn-acp-{}", agent.id));
        let btn = if agent.installed {
            btn_outline(theme, id, "Hapus", None)
        } else {
            btn_outline(theme, id, "Tambah", None)
        }
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.toggle_acp_agent_install(&aid);
            cx.notify();
        }))
        .test_support()
        .into_any_element();
        let detail = agent.description.clone().unwrap_or_else(|| {
            if agent.installed { "Terpasang".to_string() } else { "Tersedia".to_string() }
        });
        registry = registry.child(prov_row(theme, &agent.id, agent.name.clone(), detail, btn));
    }

    let content = body("providers-body").child(
        div()
            .max_w(zpx(820.0))
            .flex()
            .flex_col()
            .gap(zpx(28.0))
            .child(builtin)
            .child(registry),
    );

    div()
        .flex()
        .size_full()
        .font_family(FONT_FAMILY)
        .child(card(theme).child(header(theme, "Provider", None, vec![])).child(content))
}

fn login_hint(driver: &str) -> &'static str {
    match driver {
        "claudeAgent" => "claude login",
        "codex" => "codex login",
        "kiro" => "kiro-cli login",
        _ => "login CLI",
    }
}
