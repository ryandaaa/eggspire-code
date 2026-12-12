//! App assets: the mockup's own icons (stroke 1.6, round caps) and the Onest
//! font, on top of gpui-kit's bundled assets.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

/// Static Onest instances. The variable font renders no bold weights in GPUI.
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/Onest-Regular.ttf"),
    include_bytes!("../assets/fonts/Onest-Medium.ttf"),
    include_bytes!("../assets/fonts/Onest-SemiBold.ttf"),
];

fn icon_body(name: &str) -> Option<&'static str> {
    Some(match name {
        "list" => r#"<path d="M4 6h16M4 12h16M4 18h10"/>"#,
        "folder" => r#"<path d="M3 7h6l2 2h10v10H3z"/>"#,
        "plug" => r#"<path d="M9 3v5M15 3v5M6 8h12v4a6 6 0 0 1-12 0zM12 18v3"/>"#,
        "gear" => r#"<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/>"#,
        "close" => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>"#,
        "chevron" => r#"<path d="M7 10l5 5 5-5"/>"#,
        "sidebar" => r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M10 5v14"/>"#,
        "panel-right" => r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M14 5v14"/>"#,
        "maximize" => r#"<rect x="6" y="6" width="12" height="12" rx="1"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        _ => return None,
    })
}

/// Path for one of the mockup icons, e.g. `icon("folder")`.
pub fn icon(name: &str) -> SharedString {
    format!("eggspire/{name}.svg").into()
}

/// Brand logos for agents that have a real one; others show no logo.
fn logo_file(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "claude" => include_bytes!("../assets/logos/claude.svg"),
        "openai" => include_bytes!("../assets/logos/openai.svg"),
        "kiro" => include_bytes!("../assets/logos/kiro.svg"),
        "gemini" => include_bytes!("../assets/logos/gemini.svg"),
        _ => return None,
    })
}

/// The logo for an agent's driver or registry id, and whether it is drawn in
/// one colour (tinted with the text colour) rather than its own colours.
pub fn agent_logo(id: &str) -> Option<(SharedString, bool)> {
    let id = id.to_ascii_lowercase();
    let (name, mono) = if id.contains("claude") || id.contains("anthropic") {
        ("claude", false)
    } else if id.contains("codex") || id.contains("openai") {
        ("openai", true)
    } else if id.contains("kiro") {
        ("kiro", false)
    } else if id.contains("gemini") {
        ("gemini", false)
    } else {
        return None;
    };
    Some((format!("logos/{name}.svg").into(), mono))
}

pub struct EggspireAssets;

impl AssetSource for EggspireAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(body) = path
            .strip_prefix("eggspire/")
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(icon_body)
        {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
            );
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        if let Some(bytes) = path
            .strip_prefix("logos/")
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(logo_file)
        {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
