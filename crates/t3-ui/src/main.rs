use gpui_kit::{AppContext, TaskExt, WindowBounds, WindowOptions, px, size};
use t3_client::{ClientStateStore, CredentialStore, SavedConnection};
use t3_ui::local_server::LocalServer;
use t3_ui::{AppState, EggspireApp, bridge};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let store = ClientStateStore::new();
    let credentials = CredentialStore::default_location();

    // EGGSPIRE_SERVER_URL + EGGSPIRE_TOKEN win over the saved connection.
    let from_env = std::env::var("EGGSPIRE_SERVER_URL")
        .ok()
        .zip(std::env::var("EGGSPIRE_TOKEN").ok())
        .filter(|(_, t)| !t.is_empty())
        .map(|(url, token)| SavedConnection {
            id: "env".to_string(),
            label: url.clone(),
            is_tailscale: url.contains(".ts.net") || url.contains("://100."),
            server_url: url,
            bearer_token: token,
            environment_id: None,
        });
    let saved = credentials
        .load_active()
        .ok()
        .flatten()
        .filter(|c| !c.bearer_token.is_empty());
    // The bundled server runs unless an env override or a saved remote connection is in use.
    let local = if from_env.is_some()
        || saved.as_ref().is_some_and(|c| !LocalServer::is_local_url(&c.server_url))
    {
        None
    } else {
        LocalServer::find()
    };
    let initial = if local.is_some() { None } else { from_env.or(saved) };

    let mut state = AppState::new(store.clone(), None);
    if local.is_some() {
        state.connection_label = "Menyalakan server lokal…".to_string();
    } else if let Some(conn) = &initial {
        state.server_url = conn.server_url.clone();
        state.connection_label = format!("Menghubungkan ke {}…", conn.server_url);
    } else {
        // Nothing saved yet: show the demo workspace until the user pairs in Settings.
        state.seed_realistic_workspace();
        open_demo_screen(&mut state);
        state.connection_label =
            "Pratinjau lokal · tempel Pairing URL di Pengaturan untuk terhubung".to_string();
    }
    let (tx, rx) = bridge::spawn_bridge_with_local(store, credentials, initial, local);
    state.rpc_tx = Some(tx);
    state.ui_rx = Some(rx);

    let state_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(state)));
    gpui_kit::application()
        .with_assets(t3_ui::assets::EggspireAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(err) = cx.text_system().add_fonts(
                t3_ui::assets::FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect(),
            ) {
                eprintln!("could not load Onest: {err}");
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::centered(
                    None,
                    window_size(),
                    cx,
                ))),
                titlebar: Some(gpui_kit::TitlebarOptions {
                    title: Some("Eggspire Code".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_decorations: Some(gpui_kit::WindowDecorations::Client),
                ..WindowOptions::default()
            };
            let state_for_win = state_cell.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let initial = state_for_win
                    .borrow_mut()
                    .take()
                    .unwrap_or_else(|| AppState::new(ClientStateStore::new(), None));
                cx.new(|cx| EggspireApp::new(initial, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

/// Window size; `EGGSPIRE_WINDOW_SIZE=1440x900` overrides the default, which
/// lets screenshots be taken at the same size as the target images.
fn window_size() -> gpui_kit::Size<gpui_kit::Pixels> {
    std::env::var("EGGSPIRE_WINDOW_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some(size(px(w.trim().parse().ok()?), px(h.trim().parse().ok()?)))
        })
        .unwrap_or_else(|| size(px(1280.0), px(820.0)))
}

/// For screenshots of the demo workspace: `EGGSPIRE_DEMO_SCREEN=thread|split|diff|providers|settings`
/// and `EGGSPIRE_DEMO_THEME=dark`. Only used before pairing, never with a server.
fn open_demo_screen(state: &mut AppState) {
    use t3_ui::{ActiveScreen, ThemeMode};
    if std::env::var("EGGSPIRE_DEMO_THEME").is_ok_and(|v| v == "dark") {
        state.theme_mode = ThemeMode::Dark;
    }
    let Ok(screen) = std::env::var("EGGSPIRE_DEMO_SCREEN") else { return };
    let first = |s: &AppState| s.grouped_threads().0.first().map(|t| t.id.clone());
    match screen.as_str() {
        "thread" | "split" | "diff" => {
            if let Some(id) = first(state) {
                state.open_thread(&id);
            }
            if screen == "split" {
                if let Some(id) = state.grouped_threads().2.first().map(|t| t.id.clone()) {
                    state.open_split(&id);
                }
            }
            if screen == "diff" {
                if let Some(id) = state.grouped_threads().1.first().map(|t| t.id.clone()) {
                    state.open_thread(&id);
                }
                state.open_diff();
            }
        }
        "providers" => state.active_screen = ActiveScreen::Providers,
        "settings" => state.active_screen = ActiveScreen::Settings,
        _ => {}
    }
}
