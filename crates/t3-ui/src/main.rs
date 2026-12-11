use gpui_kit::{AppContext, TaskExt, WindowBounds, WindowOptions, px, size};
use std::sync::mpsc;
use t3_client::{ClientStateStore, CredentialStore, T3RpcClient};
use t3_proto::ModelSelection;
use t3_ui::{AppState, EggspireApp, UiRpcIntent};

fn spawn_rpc_bridge(
    url: String,
    token: String,
    store: ClientStateStore,
    rx: mpsc::Receiver<UiRpcIntent>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime");

        rt.block_on(async move {
            let Ok(client) = T3RpcClient::connect(&url, &token).await else {
                tracing::warn!("Could not connect to server at {url}; running with local state.");
                return;
            };
            if let Ok(cfg) = client.get_config().await {
                store.set_config(cfg);
            }

            // Background shell subscription task
            let shell_client = client.clone();
            let shell_store = store.clone();
            tokio::spawn(async move {
                if let Ok(mut stream) = shell_client.subscribe_shell().await {
                    while let Some(Ok(frame)) = stream.next().await {
                        shell_store.apply_shell_frame(&frame);
                    }
                }
            });

            // Forward UI intents to live server
            while let Ok(intent) = rx.recv() {
                match intent {
                    UiRpcIntent::CreateThread {
                        project_id,
                        title,
                        provider,
                        model,
                        runtime_mode,
                    } => {
                        let sel = ModelSelection {
                            provider,
                            model,
                            provider_instance_id: None,
                        };
                        let _ = client
                            .create_thread_with_worktree(
                                &project_id,
                                &title,
                                &sel,
                                &runtime_mode,
                                None,
                                None,
                            )
                            .await;
                    }
                    UiRpcIntent::SendMessage { thread_id, text } => {
                        let msg_id = t3_proto::commands::new_id();
                        let cmd = t3_proto::commands::message_dispatch(
                            &thread_id,
                            &msg_id,
                            &text,
                            Vec::new(),
                            "immediate",
                        );
                        let _ = client.dispatch_command(cmd).await;
                    }
                    UiRpcIntent::RespondApproval {
                        thread_id,
                        request_id,
                        decision,
                    } => {
                        let cmd = t3_proto::commands::runtime_request_respond(
                            &thread_id,
                            &request_id,
                            &decision,
                        );
                        let _ = client.dispatch_command(cmd).await;
                    }
                    UiRpcIntent::StopThread { thread_id } => {
                        let _ = client.force_stop_thread(&thread_id).await;
                    }
                    UiRpcIntent::RollbackCheckpoint {
                        thread_id,
                        scope_id,
                        checkpoint_id,
                    } => {
                        let cmd = t3_proto::commands::checkpoint_rollback(
                            &thread_id,
                            &scope_id,
                            &checkpoint_id,
                        );
                        let _ = client.dispatch_command(cmd).await;
                    }
                    UiRpcIntent::RunStorageCleanup => {
                        let _ = client.run_storage_cleanup().await;
                    }
                    UiRpcIntent::TerminalWrite { thread_id, data } => {
                        let _ = client.terminal_write(&thread_id, "default", &data).await;
                    }
                    _ => {}
                }
            }
        });
    });
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let store = ClientStateStore::new();
    let (tx, rx) = mpsc::channel::<UiRpcIntent>();

    let env_url = std::env::var("EGGSPIRE_SERVER_URL").ok();
    let env_token = std::env::var("EGGSPIRE_TOKEN").ok();
    let saved = CredentialStore::default_location().load_active().ok().flatten();

    let mut state = AppState::new(store.clone(), Some(tx));
    if let Some((url, token)) = env_url
        .zip(env_token)
        .or_else(|| saved.map(|c| (c.server_url, c.bearer_token)))
        .filter(|(_, t)| !t.is_empty())
    {
        state.server_url = url.clone();
        spawn_rpc_bridge(url, token, store, rx);
    } else {
        state.seed_realistic_workspace();
        state.connection_label = "Pratinjau lokal · jalankan server t3 untuk sinkronisasi".to_string();
    }

    let state_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(state)));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::centered(
                    None,
                    size(px(1280.0), px(820.0)),
                    cx,
                ))),
                ..WindowOptions::default()
            };
            let state_for_win = state_cell.clone();
            gpui_kit::open_window(options, cx, move |_, cx| {
                let initial = state_for_win
                    .borrow_mut()
                    .take()
                    .unwrap_or_else(|| AppState::new(ClientStateStore::new(), None));
                cx.new(|cx| EggspireApp::new(initial, cx))
            })
            .detach_and_log_err(cx);
        });
}
