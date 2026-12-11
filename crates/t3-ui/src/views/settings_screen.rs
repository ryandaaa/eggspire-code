use crate::app::EggspireApp;
use crate::state::{ActiveScreen, UiRpcIntent};
use crate::theme::{BUTTON_RADIUS, EggspireTheme, FONT_FAMILY, PANEL_GAP};
use crate::views::{ghost_button, primary_button, secondary_button, surface_panel};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

pub fn render_settings_screen(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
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
                    "btn-settings-back",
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
                        .child("Pengaturan"),
                ),
        );

    let left_body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(20.0))
        .px(px(20.0))
        .py(px(12.0))
        // Appearance & Permission defaults
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child("Tampilan & izin default"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme.text)
                                .child(format!("Tema aktif: {}", app.state.theme_mode.label())),
                        )
                        .child(secondary_button(
                            "btn-settings-theme",
                            format!("Ganti ke {}", app.state.theme_mode.toggle().label()),
                            None,
                            theme,
                            |this, _, _, cx| {
                                this.state.theme_mode = this.state.theme_mode.toggle();
                                cx.notify();
                            },
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme.text)
                                .child(format!("Mode izin: {}", app.state.permission_mode)),
                        )
                        .child(secondary_button(
                            "btn-settings-perm",
                            "Ubah mode izin",
                            None,
                            theme,
                            |this, _, _, cx| {
                                this.state.cycle_permission_mode();
                                cx.notify();
                            },
                            cx,
                        )),
                ),
        )
        // Remote / Tailscale / T3 Connect
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child("Server & Remote (Tailscale / T3 Connect)"),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(theme.text)
                        .child(format!("URL: {}", app.state.server_url)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_tertiary)
                        .child(app.state.connection_label.clone()),
                ),
        )
        // Usage summary
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child("Pemakaian token"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text_secondary)
                        .child(app.state.usage_summary.clone()),
                ),
        )
        // Storage cleanup
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.text_muted)
                                .child("Penyimpanan & pembersihan"),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(theme.text_secondary)
                                .child(app.state.storage_summary.clone()),
                        ),
                )
                .child(primary_button(
                    "btn-storage-cleanup",
                    "Bersihkan",
                    None,
                    theme,
                    |this, _, _, cx| {
                        this.state.status_notice = Some("Pembersihan penyimpanan dijalankan".to_string());
                        this.state.emit(UiRpcIntent::RunStorageCleanup);
                        cx.notify();
                    },
                    cx,
                )),
        );

    let left_panel = surface_panel(theme.main_panel_bg, theme.border)
        .flex_1()
        .h_full()
        .child(header)
        .child(left_body);

    // Right panel: Logs & Keyboard shortcuts
    let mut logs_col = div().flex().flex_col().gap(px(6.0)).child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.text_muted)
            .child("Log sesi"),
    );
    for line in &app.state.logs {
        logs_col = logs_col.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_secondary)
                .child(line.clone()),
        );
    }

    let shortcuts_col = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .pt(px(16.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .child("Pintasan keyboard"),
        )
        .child(shortcut_row("Thread baru", "N", theme))
        .child(shortcut_row("Buka Diff", "D", theme))
        .child(shortcut_row("Izinkan / Selalu / Tolak", "Y / A / N", theme))
        .child(shortcut_row("Batalkan turn / Terima, commit", "U / C", theme))
        .child(shortcut_row("Cari thread & file", "Ctrl K", theme))
        .child(shortcut_row("Kirim pesan", "Ctrl ↵", theme));

    let right_panel = surface_panel(theme.child_panel_bg, theme.border)
        .w(px(360.0))
        .h_full()
        .px(px(18.0))
        .py(px(16.0))
        .child(logs_col)
        .child(shortcuts_col);

    div()
        .flex()
        .flex_row()
        .size_full()
        .gap(px(PANEL_GAP))
        .font_family(FONT_FAMILY)
        .child(left_panel)
        .child(right_panel)
}

fn shortcut_row(label: &str, keys: &str, theme: &EggspireTheme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .py(px(3.0))
        .child(div().text_size(px(13.0)).text_color(theme.text_secondary).child(label.to_string()))
        .child(div().text_size(px(12.0)).text_color(theme.text_muted).child(keys.to_string()))
}

/// Milestone 2 `Ctrl K` search palette overlay across threads & files.
pub fn render_search_palette(
    app: &EggspireApp,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> impl gpui_kit::IntoElement {
    let q = app.state.search_query.to_lowercase();
    let matches: Vec<_> = app
        .state
        .store
        .threads()
        .into_iter()
        .filter(|t| q.is_empty() || t.title.to_lowercase().contains(&q))
        .collect();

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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.search_palette_open = false;
                    this.state.open_thread(&tid);
                    cx.notify();
                }))
                .child(div().text_size(px(14.0)).text_color(theme.text).child(t.title))
                .child(div().text_size(px(12.0)).text_color(theme.text_muted).child(t.status.unwrap_or_else(|| "idle".to_string())))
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
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(if app.state.search_query.is_empty() {
                            "Cari thread atau @file…".to_string()
                        } else {
                            app.state.search_query.clone()
                        }),
                )
                .child(ghost_button(
                    "btn-close-search",
                    "Tutup  Esc",
                    theme,
                    |this, _, _, cx| {
                        this.state.search_palette_open = false;
                        cx.notify();
                    },
                    cx,
                )),
        )
        .child(list)
        .test_support()
}
