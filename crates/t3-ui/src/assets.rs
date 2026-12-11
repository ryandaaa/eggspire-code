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
        "minus" => r#"<path d="M5 12h14"/>"#,
        _ => return None,
    })
}

/// Path for one of the mockup icons, e.g. `icon("folder")`.
pub fn icon(name: &str) -> SharedString {
    format!("eggspire/{name}.svg").into()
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
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
