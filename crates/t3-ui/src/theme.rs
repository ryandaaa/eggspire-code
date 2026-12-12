use gpui_kit::{Hsla, Pixels, px, rgb};
use std::sync::atomic::{AtomicU32, Ordering};

static ZOOM: AtomicU32 = AtomicU32::new(0x3f80_0000);

pub fn zoom() -> f32 {
    f32::from_bits(ZOOM.load(Ordering::Relaxed))
}

pub fn set_zoom(z: f32) {
    ZOOM.store(z.clamp(0.7, 1.6).to_bits(), Ordering::Relaxed);
}

/// A pixel size scaled by the user's zoom level.
pub fn zpx(v: f32) -> Pixels {
    px(v * zoom())
}

/// Eggspire Code uses Onest everywhere (including diff/code, per HANDOFF.md §9c).
pub const FONT_FAMILY: &str = "Onest";

/// Layout geometry tokens matching the 5 HTML/PNG mockups.
pub const PANEL_RADIUS: f32 = 16.0;
pub const BUTTON_RADIUS: f32 = 8.0;
pub const PANEL_GAP: f32 = 8.0;
pub const SIDEBAR_WIDTH: f32 = 260.0;
pub const SPLIT_PANEL_WIDTH: f32 = 520.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Terang",
            ThemeMode::Dark => "Gelap",
        }
    }
}

/// Exact monochrome gray palette tokens for Light & Dark themes (HANDOFF.md §9c).
#[derive(Debug, Clone, Copy)]
pub struct EggspireTheme {
    pub mode: ThemeMode,
    pub canvas_bg: Hsla,
    pub main_panel_bg: Hsla,
    pub child_panel_bg: Hsla,
    pub main_composer_bg: Hsla,
    pub child_composer_bg: Hsla,
    pub active_bg: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub text_muted: Hsla,
    pub btn_primary_bg: Hsla,
    pub btn_primary_fg: Hsla,
    pub diff_add_bg: Hsla,
    pub diff_add_fg: Hsla,
    pub diff_del_bg: Hsla,
    pub diff_del_fg: Hsla,
    pub search_bg: Hsla,
    pub tile_bg: Hsla,
    pub text_faint: Hsla,
    pub icon: Hsla,
    pub input_bg: Hsla,
    pub input_border: Hsla,
}

impl EggspireTheme {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            canvas_bg: rgb(0xf5f5f5).into(),
            main_panel_bg: rgb(0xffffff).into(),
            child_panel_bg: rgb(0xfafafa).into(),
            main_composer_bg: rgb(0xfafafa).into(),
            child_composer_bg: rgb(0xf0f0f0).into(),
            active_bg: rgb(0xe9e9e9).into(),
            border: rgb(0xe5e5e5).into(),
            border_strong: rgb(0xd4d4d4).into(),
            text: rgb(0x171717).into(),
            text_secondary: rgb(0x525252).into(),
            text_tertiary: rgb(0x737373).into(),
            text_muted: rgb(0x8a8a8a).into(),
            // Primary button is intentionally #3f3f46 + white in BOTH Light and Dark.
            btn_primary_bg: rgb(0x3f3f46).into(),
            btn_primary_fg: rgb(0xffffff).into(),
            diff_add_bg: rgb(0xf0fdf4).into(),
            diff_add_fg: rgb(0x16a34a).into(),
            diff_del_bg: rgb(0xfef2f2).into(),
            diff_del_fg: rgb(0xdc2626).into(),
            search_bg: rgb(0xffffff).into(),
            tile_bg: rgb(0xf5f5f5).into(),
            text_faint: rgb(0xa3a3a3).into(),
            icon: rgb(0x404040).into(),
            input_bg: rgb(0xffffff).into(),
            input_border: rgb(0xb8b8b8).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            canvas_bg: rgb(0x0a0a0b).into(),
            main_panel_bg: rgb(0x121214).into(),
            child_panel_bg: rgb(0x18181b).into(),
            main_composer_bg: rgb(0x18181b).into(),
            child_composer_bg: rgb(0x1f1f23).into(),
            active_bg: rgb(0x232328).into(),
            border: rgb(0x222226).into(),
            border_strong: rgb(0x2e2e33).into(),
            text: rgb(0xededef).into(),
            text_secondary: rgb(0xa1a1aa).into(),
            text_tertiary: rgb(0x85858d).into(),
            text_muted: rgb(0x7d7d85).into(),
            // Primary button is intentionally #3f3f46 + white in BOTH Light and Dark.
            btn_primary_bg: rgb(0x3f3f46).into(),
            btn_primary_fg: rgb(0xffffff).into(),
            diff_add_bg: rgb(0x0f2a1a).into(),
            diff_add_fg: rgb(0x4ade80).into(),
            diff_del_bg: rgb(0x2a1212).into(),
            diff_del_fg: rgb(0xf87171).into(),
            search_bg: rgb(0x121214).into(),
            tile_bg: rgb(0x18181b).into(),
            text_faint: rgb(0x5f5f66).into(),
            icon: rgb(0xb4b4bb).into(),
            input_bg: rgb(0x1f1f23).into(),
            input_border: rgb(0x4a4a52).into(),
        }
    }
}
