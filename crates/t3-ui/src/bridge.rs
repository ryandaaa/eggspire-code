//! Background bridge between the GPUI window and a t3 server.
//!
//! The window sends [`UiRpcIntent`]s; the bridge turns each into real RPCs, keeps the
//! [`ClientStateStore`] in step with `subscribeShell` and one `subscribeThread` per opened
//! thread, fetches diffs when a turn finishes, raises desktop notifications for approvals and
//! reports back with [`UiEvent`]s. It reconnects by itself after the server restarts.

use crate::local_server::LocalServer;
use crate::state::{UiEvent, UiRpcIntent};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;
use t3_client::{
    ClientStateStore, ConnectionState, CredentialStore, SavedConnection, T3RpcClient,
    ThreadFrameOutcome, pair_with_server,
};
use t3_proto::{AcpRegistryAgent, commands};
use tokio::sync::mpsc as tmpsc;
use tokio::task::JoinHandle;

/// Starts the bridge on its own thread. `initial` connects right away when given.
pub fn spawn_bridge(
    store: ClientStateStore,
    credentials: CredentialStore,
    initial: Option<SavedConnection>,
) -> (Sender<UiRpcIntent>, Receiver<UiEvent>) {
    spawn_bridge_with_local(store, credentials, initial, None)
}

/// Like [`spawn_bridge`], but first starts the bundled server when `local` is given.
pub fn spawn_bridge_with_local(
    store: ClientStateStore,
    credentials: CredentialStore,
    initial: Option<SavedConnection>,
    local: Option<LocalServer>,
) -> (Sender<UiRpcIntent>, Receiver<UiEvent>) {
    let (intent_tx, intent_rx) = std::sync::mpsc::channel::<UiRpcIntent>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<UiEvent>();
    let (async_tx, async_rx) = tmpsc::unbounded_channel::<UiRpcIntent>();

    // Forward the UI's blocking channel into the async world.
    std::thread::spawn(move || {
        while let Ok(intent) = intent_rx.recv() {
            if async_tx.send(intent).is_err() {
                break;
            }
        }
    });

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build tokio runtime");
        rt.block_on(async move {
            let mut bridge = Bridge {
                store,
                credentials,
                events: event_tx,
                session: None,
                local_child: None,
            };
            let mut initial = initial;
            if let Some(local) = local {
                let _ = bridge
                    .events
                    .send(UiEvent::ConnectionLabel("Menyalakan server lokal…".to_string()));
                match local.start().await {
                    Ok((child, conn)) => {
                        let _ = bridge.credentials.save_connection(conn.clone());
                        bridge.local_child = Some(child);
                        initial = Some(conn);
                    }
                    Err(e) => notice(
                        &bridge.events,
                        format!("Server lokal gagal menyala: {}", short_err(&e)),
                    ),
                }
            }
            if let Some(conn) = initial {
                bridge.connect(conn).await;
            }
            bridge.run(async_rx).await;
        });
    });

    (intent_tx, event_rx)
}

struct Session {
    client: T3RpcClient,
    tasks: Vec<JoinHandle<()>>,
    watched: HashMap<String, JoinHandle<()>>,
    terminals: HashMap<String, JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        for t in self.tasks.drain(..) {
            t.abort();
        }
        for (_, t) in self.watched.drain() {
            t.abort();
        }
        for (_, t) in self.terminals.drain() {
            t.abort();
        }
    }
}

struct Bridge {
    store: ClientStateStore,
    credentials: CredentialStore,
    events: Sender<UiEvent>,
    session: Option<Session>,
    local_child: Option<tokio::process::Child>,
}

fn notice(events: &Sender<UiEvent>, text: impl Into<String>) {
    let _ = events.send(UiEvent::Notice(text.into()));
}

fn short_err(e: &anyhow::Error) -> String {
    let s = format!("{e:#}");
    let s = s.lines().next().unwrap_or("").to_string();
    if s.chars().count() > 160 {
        s.chars().take(159).collect::<String>() + "…"
    } else {
        s
    }
}

impl Bridge {
    async fn run(&mut self, mut rx: tmpsc::UnboundedReceiver<UiRpcIntent>) {
        while let Some(intent) = rx.recv().await {
            if let Err(e) = self.handle(intent).await {
                notice(&self.events, format!("Gagal: {}", short_err(&e)));
            }
        }
    }

    async fn connect(&mut self, conn: SavedConnection) {
        let _ = self
            .events
            .send(UiEvent::ConnectionLabel(format!("Menghubungkan ke {}…", conn.server_url)));
        let client = match T3RpcClient::connect(&conn.server_url, &conn.bearer_token).await {
            Ok(c) => c,
            Err(e) => {
                let _ = self.events.send(UiEvent::ConnectionLabel(format!(
                    "Tidak terhubung · {}",
                    conn.server_url
                )));
                notice(&self.events, format!("Tidak bisa terhubung: {}", short_err(&e)));
                return;
            }
        };
        client.spawn_auto_reconnect();
        self.session = None;
        self.store.reset();
        if let Ok(cfg) = client.get_config().await {
            self.store.set_config(cfg);
        }

        let mut tasks = Vec::new();
        tasks.push(tokio::spawn(pump_shell(client.clone(), self.store.clone(), self.events.clone())));
        let label = format!(
            "{} · terhubung{}",
            conn.label,
            if conn.is_tailscale { " lewat Tailscale" } else { "" }
        );
        tasks.push(tokio::spawn(watch_connection(
            client.clone(),
            self.store.clone(),
            self.events.clone(),
            label.clone(),
        )));
        tasks.push(tokio::spawn(refresh_config_periodically(client.clone(), self.store.clone())));
        tasks.push(tokio::spawn(load_usage_and_storage(client.clone(), self.events.clone())));

        let _ = self.events.send(UiEvent::Connected {
            server_url: conn.server_url.clone(),
            label,
            is_tailscale: conn.is_tailscale,
        });
        self.session = Some(Session {
            client,
            tasks,
            watched: HashMap::new(),
            terminals: HashMap::new(),
        });
    }

    fn client(&self) -> anyhow::Result<T3RpcClient> {
        self.session
            .as_ref()
            .map(|s| s.client.clone())
            .ok_or_else(|| anyhow::anyhow!("belum terhubung ke server"))
    }

    async fn handle(&mut self, intent: UiRpcIntent) -> anyhow::Result<()> {
        match intent {
            UiRpcIntent::Pair { input } => {
                let server_hint = t3_client::parse_pairing_input(&input)
                    .ok()
                    .and_then(|p| p.server_url)
                    .unwrap_or_default();
                let conn = pair_with_server(&server_hint, &input, "Eggspire Code").await?;
                self.credentials.save_connection(conn.clone())?;
                notice(&self.events, format!("Tersambung ke {} dan disimpan", conn.label));
                self.connect(conn).await;
            }
            UiRpcIntent::LaunchThread {
                project_id,
                title,
                selection,
                runtime_mode,
                branch,
                base_ref,
                text,
            } => {
                let client = self.client()?;
                let strategy = match &branch {
                    Some(b) => commands::worktree_strategy(&base_ref, b),
                    None => commands::root_strategy(),
                };
                let payload = commands::launch_thread(
                    &project_id,
                    &title,
                    &selection,
                    &runtime_mode,
                    "default",
                    strategy,
                    &text,
                );
                match client.launch_thread(payload).await {
                    Ok(thread_id) => {
                        let _ = self.events.send(UiEvent::ThreadLaunched { thread_id: thread_id.clone() });
                        self.watch(thread_id);
                        notice(&self.events, format!("Agen mulai di {}", branch.unwrap_or_default()));
                    }
                    Err(e) => {
                        let _ = self.events.send(UiEvent::ThreadLaunched { thread_id: String::new() });
                        return Err(e);
                    }
                }
            }
            UiRpcIntent::CreateProject { title, workspace_root } => {
                let id = self.client()?.create_project(&title, &workspace_root).await?;
                notice(&self.events, format!("Proyek {title} ditambahkan"));
                let _ = id;
            }
            UiRpcIntent::WatchThread { thread_id } => self.watch(thread_id),
            UiRpcIntent::SendMessage { thread_id, text, active_run_id } => {
                let cmd = commands::message_dispatch(&thread_id, &text, active_run_id.as_deref());
                self.client()?.dispatch_command(cmd).await?;
            }
            UiRpcIntent::RespondApproval { thread_id, request_id, decision } => {
                let cmd = commands::runtime_request_respond(&thread_id, &request_id, &decision);
                self.client()?.dispatch_command(cmd).await?;
            }
            UiRpcIntent::StopThread { thread_id, run_id } => {
                let client = self.client()?;
                let cmd = match run_id {
                    Some(run) => commands::run_interrupt(&thread_id, &run),
                    None => commands::thread_stop(&thread_id),
                };
                client.dispatch_command(cmd).await?;
            }
            UiRpcIntent::ForkThread { source_thread_id, target_thread_id, title } => {
                let cmd = commands::thread_fork(&source_thread_id, &target_thread_id, Some(&title));
                self.client()?.dispatch_command(cmd).await?;
                self.watch(target_thread_id);
                notice(&self.events, "Thread di-fork");
            }
            UiRpcIntent::RollbackCheckpoint { thread_id, scope_id, checkpoint_id } => {
                let client = self.client()?;
                let cmd = commands::checkpoint_rollback(&thread_id, &scope_id, &checkpoint_id);
                client.dispatch_command(cmd).await?;
                // Files are back at the checkpoint; reload the projection and the diff.
                if let Ok(projection) = client.get_thread_projection(&thread_id).await {
                    self.store.set_thread_projection(&projection);
                }
                self.store.clear_thread_diff(&thread_id);
                notice(&self.events, "Turn dibatalkan, file dikembalikan ke checkpoint");
            }
            UiRpcIntent::CommitThread { thread_id, worktree_path, message } => {
                let client = self.client()?;
                client.commit_worktree(&thread_id, &worktree_path, &message).await?;
                let _ = client.dispatch_command(commands::thread_settle(&thread_id)).await;
                notice(&self.events, format!("Di-commit: {message}"));
            }
            UiRpcIntent::SetRuntimeMode { thread_id, runtime_mode } => {
                let cmd = commands::thread_runtime_mode_set(&thread_id, &runtime_mode);
                self.client()?.dispatch_command(cmd).await?;
            }
            UiRpcIntent::SetModel { thread_id, selection } => {
                let cmd = commands::thread_model_selection_set(&thread_id, &selection);
                self.client()?.dispatch_command(cmd).await?;
            }
            UiRpcIntent::SearchFiles { cwd, query } => {
                let result = self.client()?.projects_search_entries(&cwd, &query, 8).await?;
                let files = result
                    .get("entries")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter(|e| e.get("kind").and_then(Value::as_str) == Some("file"))
                            .filter_map(|e| e.get("path").and_then(Value::as_str).map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = self.events.send(UiEvent::FileResults(files));
            }
            UiRpcIntent::TerminalOpen { thread_id, cwd } => {
                let client = self.client()?;
                let events = self.events.clone();
                let tid = thread_id.clone();
                let task = tokio::spawn(async move {
                    run_terminal(client, tid, cwd, events).await;
                });
                if let Some(s) = self.session.as_mut() {
                    if let Some(old) = s.terminals.insert(thread_id, task) {
                        old.abort();
                    }
                }
            }
            UiRpcIntent::TerminalWrite { thread_id, data } => {
                self.client()?.terminal_write(&thread_id, "default", &data).await?;
            }
            UiRpcIntent::SearchAcpRegistry { query } => {
                let v = self.client()?.search_acp_registry(&query).await?;
                let installed: HashSet<String> = self
                    .store
                    .config()
                    .providers
                    .iter()
                    .filter(|p| p.driver == "acpRegistry")
                    .map(|p| p.instance_id.clone())
                    .collect();
                let agents: Vec<AcpRegistryAgent> = v
                    .get("agents")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|a| {
                                let id = a.get("id")?.as_str()?.to_string();
                                let instance = t3_client::rpc::acp_instance_id(&id);
                                Some(AcpRegistryAgent {
                                    name: a.get("name").and_then(Value::as_str).unwrap_or(&id).to_string(),
                                    description: a.get("description").and_then(Value::as_str).map(str::to_string),
                                    version: a.get("version").and_then(Value::as_str).map(str::to_string),
                                    installed: installed.contains(&instance),
                                    enabled: installed.contains(&instance),
                                    id,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                notice(&self.events, format!("{} agen ditemukan", agents.len()));
                self.store.set_acp_agents(agents);
            }
            UiRpcIntent::InstallAcpAgent { agent_id, display_name } => {
                let client = self.client()?;
                client.install_acp_agent(&agent_id, &display_name).await?;
                let _ = client.refresh_providers().await;
                if let Ok(cfg) = client.get_config().await {
                    self.store.set_config(cfg);
                }
                let mut agents = self.store.acp_agents();
                for a in agents.iter_mut().filter(|a| a.id == agent_id) {
                    a.installed = true;
                    a.enabled = true;
                }
                self.store.set_acp_agents(agents);
                notice(&self.events, format!("{display_name} terpasang"));
            }
            UiRpcIntent::SetProviderEnabled { instance_id, driver, enabled } => {
                let client = self.client()?;
                client.set_provider_enabled(&instance_id, &driver, enabled).await?;
                if let Ok(cfg) = client.get_config().await {
                    self.store.set_config(cfg);
                }
            }
            UiRpcIntent::RefreshProviders => {
                let client = self.client()?;
                let _ = client.refresh_providers().await;
                if let Ok(cfg) = client.get_config().await {
                    self.store.set_config(cfg);
                }
                notice(&self.events, "Provider diperiksa ulang");
            }
            UiRpcIntent::RunStorageCleanup => {
                let client = self.client()?;
                let report = client.run_storage_cleanup().await?;
                let removed = report.pointer("/counts/removed").and_then(Value::as_u64).unwrap_or(0);
                let freed = report.get("bytesFreed").and_then(Value::as_f64).unwrap_or(0.0);
                let _ = self.events.send(UiEvent::Storage(format!(
                    "Pembersihan selesai: {removed} item dihapus, {} dibebaskan",
                    human_bytes(freed)
                )));
            }
        }
        Ok(())
    }

    fn watch(&mut self, thread_id: String) {
        if thread_id.is_empty() {
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if session.watched.get(&thread_id).is_some_and(|t| !t.is_finished()) {
            return;
        }
        let task = tokio::spawn(watch_thread(
            session.client.clone(),
            self.store.clone(),
            thread_id.clone(),
        ));
        session.watched.insert(thread_id, task);
    }
}

/// Keeps the work list in step with `subscribeShell`, resubscribing after reconnects, and
/// raises a desktop notification when a thread starts waiting for approval.
async fn pump_shell(client: T3RpcClient, store: ClientStateStore, events: Sender<UiEvent>) {
    let mut notified: HashSet<String> = HashSet::new();
    let mut first_sync = true;
    loop {
        match client.subscribe_shell().await {
            Ok(mut stream) => {
                while let Some(frame) = stream.next().await {
                    let Ok(frame) = frame else { break };
                    store.apply_shell_frame(&frame);
                    if store.take_needs_resubscribe() {
                        break;
                    }
                    if !store.shell_synced() {
                        continue;
                    }
                    let waiting = store.threads_waiting_for_approval();
                    let ids: HashSet<String> = waiting.iter().map(|(id, _)| id.clone()).collect();
                    for (id, title) in waiting {
                        if !notified.contains(&id) && !first_sync {
                            t3_client::notifications::notify_desktop(
                                "Agen menunggu izin",
                                &format!("{title}: buka Eggspire Code untuk Izinkan atau Tolak"),
                            );
                            let _ = events.send(UiEvent::Notice(format!("Perlu izin: {title}")));
                        }
                    }
                    notified = ids;
                    first_sync = false;
                }
            }
            Err(e) => {
                let _ = events.send(UiEvent::Log(format!("subscribeShell gagal: {}", short_err(&e))));
            }
        }
        // Stream ended: the socket dropped or the server asked for a fresh snapshot.
        tokio::time::sleep(Duration::from_millis(300)).await;
        client.wait_connected(Duration::from_secs(60)).await;
    }
}

async fn watch_connection(
    client: T3RpcClient,
    store: ClientStateStore,
    events: Sender<UiEvent>,
    connected_label: String,
) {
    let mut rx = client.connection_state();
    let mut was_down = false;
    loop {
        if rx.changed().await.is_err() {
            return;
        }
        let state = rx.borrow().clone();
        let label = match &state {
            ConnectionState::Connected { .. } => {
                if was_down {
                    if let Ok(cfg) = client.get_config().await {
                        store.set_config(cfg);
                    }
                    let _ = events.send(UiEvent::Notice("Tersambung lagi ke server".to_string()));
                }
                was_down = false;
                connected_label.clone()
            }
            ConnectionState::Connecting => "Menghubungkan…".to_string(),
            ConnectionState::Reconnecting { attempt, .. } => {
                was_down = true;
                format!("Menyambung ulang (percobaan {attempt})…")
            }
            ConnectionState::Disconnected => {
                was_down = true;
                "Terputus, mencoba lagi…".to_string()
            }
        };
        let _ = events.send(UiEvent::ConnectionLabel(label));
    }
}

/// Follows `subscribeServerConfig`: every event (provider status, settings) reloads
/// `server.getConfig`, debounced, so provider readiness and models show up without polling.
async fn refresh_config_periodically(client: T3RpcClient, store: ClientStateStore) {
    loop {
        if let Ok(mut stream) = client
            .subscribe_raw("subscribeServerConfig", serde_json::json!({ "omitKeybindings": true }))
            .await
        {
            loop {
                let next = tokio::time::timeout(Duration::from_secs(60), stream.next()).await;
                match next {
                    Ok(Some(Ok(_))) => {
                        // Let a burst of status events settle, then reload once.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    Ok(_) => break,
                    Err(_) => {}
                }
                if let Ok(cfg) = client.get_config().await {
                    store.set_config(cfg);
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        client.wait_connected(Duration::from_secs(60)).await;
    }
}

/// One thread's live view: snapshot, item updates, projection reloads (debounced) and the
/// diff of the latest turn whenever the turn count moves.
async fn watch_thread(client: T3RpcClient, store: ClientStateStore, thread_id: String) {
    let mut last_diff_turn: Option<u32> = None;
    loop {
        if let Ok(mut stream) = client.subscribe_thread(&thread_id).await {
            let mut reload_due: Option<tokio::time::Instant> = None;
            loop {
                let timeout = reload_due
                    .map(|t| t.saturating_duration_since(tokio::time::Instant::now()))
                    .unwrap_or(Duration::from_secs(3600));
                tokio::select! {
                    frame = stream.next() => {
                        let Some(Ok(frame)) = frame else { break };
                        match store.apply_thread_frame(&thread_id, &frame) {
                            ThreadFrameOutcome::Applied => {
                                if frame.get("kind").and_then(Value::as_str) == Some("snapshot") {
                                    sync_diff(&client, &store, &thread_id, &mut last_diff_turn).await;
                                }
                            }
                            ThreadFrameOutcome::NeedsProjection => {
                                if reload_due.is_none() {
                                    reload_due = Some(tokio::time::Instant::now() + Duration::from_millis(250));
                                }
                            }
                            ThreadFrameOutcome::Ignored => {}
                        }
                    }
                    _ = tokio::time::sleep(timeout), if reload_due.is_some() => {
                        reload_due = None;
                        if let Ok(projection) = client.get_thread_projection(&thread_id).await {
                            store.set_thread_projection(&projection);
                            sync_diff(&client, &store, &thread_id, &mut last_diff_turn).await;
                        }
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        client.wait_connected(Duration::from_secs(60)).await;
    }
}

async fn sync_diff(
    client: &T3RpcClient,
    store: &ClientStateStore,
    thread_id: &str,
    last_turn: &mut Option<u32>,
) {
    let Some(detail) = store.thread_detail(thread_id) else { return };
    let turn = detail.latest_turn_count;
    if *last_turn == Some(turn) && !detail.diffs.is_empty() {
        return;
    }
    *last_turn = Some(turn);
    if turn == 0 {
        store.clear_thread_diff(thread_id);
        return;
    }
    match client.full_thread_diff_text(thread_id, u64::from(turn)).await {
        Ok(raw) if !raw.trim().is_empty() => store.set_thread_diff_from_unified(thread_id, &raw),
        Ok(_) => store.clear_thread_diff(thread_id),
        Err(_) => {}
    }
}

async fn run_terminal(client: T3RpcClient, thread_id: String, cwd: String, events: Sender<UiEvent>) {
    loop {
        match client.terminal_attach(&thread_id, "default", &cwd, 96, 18).await {
            Ok(mut stream) => {
                while let Some(Ok(ev)) = stream.next().await {
                    match ev.get("type").and_then(Value::as_str) {
                        Some("started") | Some("restarted") => {
                            let _ = events.send(UiEvent::TerminalReset { thread_id: thread_id.clone() });
                            if let Some(h) = ev.pointer("/snapshot/history").and_then(Value::as_str) {
                                let _ = events.send(UiEvent::TerminalOutput {
                                    thread_id: thread_id.clone(),
                                    data: h.to_string(),
                                });
                            }
                        }
                        Some("output") => {
                            if let Some(d) = ev.get("data").and_then(Value::as_str) {
                                let _ = events.send(UiEvent::TerminalOutput {
                                    thread_id: thread_id.clone(),
                                    data: d.to_string(),
                                });
                            }
                        }
                        Some("cleared") => {
                            let _ = events.send(UiEvent::TerminalReset { thread_id: thread_id.clone() });
                        }
                        Some("exited") | Some("closed") => {
                            let _ = events.send(UiEvent::TerminalOutput {
                                thread_id: thread_id.clone(),
                                data: "\r\n[terminal selesai]\r\n".to_string(),
                            });
                        }
                        Some("error") => {
                            let msg = ev.get("message").and_then(Value::as_str).unwrap_or("error");
                            let _ = events.send(UiEvent::Notice(format!("Terminal: {msg}")));
                        }
                        _ => {}
                    }
                }
            }
            Err(e) => {
                let _ = events.send(UiEvent::Notice(format!("Terminal tidak bisa dibuka: {}", short_err(&e))));
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        client.wait_connected(Duration::from_secs(60)).await;
    }
}

fn human_bytes(b: f64) -> String {
    if b >= 1_048_576.0 {
        format!("{:.1} MB", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{b:.0} B")
    }
}

/// `YYYY-MM-DD` for a day count since the Unix epoch.
fn civil_day(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

async fn load_usage_and_storage(client: T3RpcClient, events: Sender<UiEvent>) {
    let today = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86_400)
        .unwrap_or(0);
    if let Ok(v) = client
        .get_usage_summary(&civil_day(today - 6), &civil_day(today), "UTC")
        .await
    {
        let mut per_model: HashMap<String, (u64, f64)> = HashMap::new();
        for b in v.get("buckets").and_then(Value::as_array).into_iter().flatten() {
            let model = b.get("model").and_then(Value::as_str).unwrap_or("?").to_string();
            let tokens: u64 = b
                .get("totals")
                .and_then(Value::as_object)
                .map(|o| o.values().filter_map(Value::as_u64).sum())
                .unwrap_or(0);
            let cost = b.get("costUsd").and_then(Value::as_f64).unwrap_or(0.0);
            let e = per_model.entry(model).or_default();
            e.0 += tokens;
            e.1 += cost;
        }
        let total: u64 = per_model.values().map(|v| v.0).sum();
        let cost: f64 = per_model.values().map(|v| v.1).sum();
        let mut models: Vec<_> = per_model.into_iter().collect();
        models.sort_by(|a, b| b.1.0.cmp(&a.1.0));
        let top: Vec<String> = models.iter().take(3).map(|(m, (t, _))| format!("{m} {t}")).collect();
        let text = if total == 0 {
            "7 hari terakhir: belum ada pemakaian tercatat".to_string()
        } else {
            format!("7 hari terakhir: {total} token · ${cost:.2} · {}", top.join(", "))
        };
        let _ = events.send(UiEvent::Usage(text));
    }
    if let Ok(v) = client.get_database_storage().await {
        let db = v.get("databaseBytes").and_then(Value::as_f64).unwrap_or(0.0);
        let free = v.get("reclaimableBytes").and_then(Value::as_f64).unwrap_or(0.0);
        let _ = events.send(UiEvent::Storage(format!(
            "Database: {} · bisa dibebaskan {}",
            human_bytes(db),
            human_bytes(free)
        )));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_days() {
        assert_eq!(super::civil_day(0), "1970-01-01");
        assert_eq!(super::civil_day(20_433), "2025-12-11");
    }
}
