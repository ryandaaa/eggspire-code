use crate::auth::{build_websocket_url, fetch_environment_descriptor, mint_websocket_ticket};
use anyhow::{Context, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use t3_proto::{
    ClientRpcFrame, EnvironmentDescriptor, ServerConfigSnapshot, ServerProbeResult,
    ServerRpcFrame, methods,
};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, warn};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected { server_version: String },
    Reconnecting { attempt: u32, reason: String },
}

pub struct RpcStream {
    pub request_id: String,
    rx: mpsc::UnboundedReceiver<Result<Value, String>>,
    tx_out: mpsc::UnboundedSender<ClientRpcFrame>,
}

impl RpcStream {
    pub async fn next(&mut self) -> Option<Result<Value, String>> {
        self.rx.recv().await
    }

    pub fn interrupt(&self) {
        let _ = self
            .tx_out
            .send(ClientRpcFrame::interrupt(self.request_id.clone()));
    }
}

enum PendingCall {
    Unary(oneshot::Sender<Result<Value, String>>),
    Stream(mpsc::UnboundedSender<Result<Value, String>>),
}

struct Inner {
    http: reqwest::Client,
    server_url: String,
    bearer_token: String,
    next_id: AtomicU64,
    pending: Mutex<HashMap<String, PendingCall>>,
    outbound_tx: Mutex<Option<mpsc::UnboundedSender<ClientRpcFrame>>>,
    state_tx: watch::Sender<ConnectionState>,
    state_rx: watch::Receiver<ConnectionState>,
    descriptor: Mutex<Option<EnvironmentDescriptor>>,
}

/// Async WebSocket Effect RPC client for T3 Code server with silent reconnect.
#[derive(Clone)]
pub struct T3RpcClient {
    inner: Arc<Inner>,
}

impl T3RpcClient {
    pub async fn connect(server_url: impl Into<String>, bearer_token: impl Into<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()?;
        let (state_tx, state_rx) = watch::channel(ConnectionState::Connecting);
        let client = Self {
            inner: Arc::new(Inner {
                http,
                server_url: server_url.into(),
                bearer_token: bearer_token.into(),
                next_id: AtomicU64::new(1),
                pending: Mutex::new(HashMap::new()),
                outbound_tx: Mutex::new(None),
                state_tx,
                state_rx,
                descriptor: Mutex::new(None),
            }),
        };

        client.establish_socket().await?;
        Ok(client)
    }

    pub fn connection_state(&self) -> watch::Receiver<ConnectionState> {
        self.inner.state_rx.clone()
    }

    pub async fn descriptor(&self) -> Option<EnvironmentDescriptor> {
        self.inner.descriptor.lock().await.clone()
    }

    /// Re-establish WebSocket connection (used on startup and after server restarts).
    pub async fn establish_socket(&self) -> Result<()> {
        let desc = fetch_environment_descriptor(&self.inner.http, &self.inner.server_url).await?;
        if desc.orchestration_protocol_version < 2 {
            return Err(anyhow!(
                "incompatible orchestration protocol version: {}",
                desc.orchestration_protocol_version
            ));
        }
        let server_version = desc.server_version.clone();
        *self.inner.descriptor.lock().await = Some(desc);

        let ticket = mint_websocket_ticket(
            &self.inner.http,
            &self.inner.server_url,
            &self.inner.bearer_token,
        )
        .await?;
        let ws_url = build_websocket_url(&self.inner.server_url, &ticket.ticket)?;

        let (ws_stream, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .with_context(|| format!("failed to open WebSocket at {ws_url}"))?;

        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<ClientRpcFrame>();
        *self.inner.outbound_tx.lock().await = Some(out_tx.clone());
        let _ = self
            .inner
            .state_tx
            .send(ConnectionState::Connected { server_version });

        let inner = self.inner.clone();
        let out_tx_reader = out_tx.clone();

        // Writer + periodic Ping loop
        tokio::spawn(async move {
            let mut ping_interval = tokio::time::interval(Duration::from_secs(10));
            ping_interval.tick().await;
            loop {
                tokio::select! {
                    maybe_frame = out_rx.recv() => {
                        let Some(frame) = maybe_frame else { break };
                        match serde_json::to_string(&frame) {
                            Ok(text) => {
                                if ws_sink.send(Message::Text(text.into())).await.is_err() {
                                    break;
                                }
                            }
                            Err(err) => warn!("failed to serialize RPC frame: {err}"),
                        }
                    }
                    _ = ping_interval.tick() => {
                        let ping = serde_json::to_string(&ClientRpcFrame::Ping).unwrap();
                        if ws_sink.send(Message::Text(ping.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        // Reader loop
        tokio::spawn(async move {
            while let Some(msg_res) = ws_source.next().await {
                match msg_res {
                    Ok(Message::Text(text)) => {
                        match t3_proto::decode_server_frames(&text) {
                            Ok(frames) => {
                                for frame in frames {
                                    handle_inbound_frame(&inner, &out_tx_reader, frame).await;
                                }
                            }
                            Err(err) => {
                                debug!("failed to decode server RPC frame: {err}");
                            }
                        }
                    }
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(err) => {
                        warn!("WebSocket read error: {err}");
                        break;
                    }
                }
            }

            // Fail all pending unary/stream calls on disconnect
            let mut pending = inner.pending.lock().await;
            for (_, call) in pending.drain() {
                match call {
                    PendingCall::Unary(tx) => {
                        let _ = tx.send(Err("WebSocket disconnected".to_string()));
                    }
                    PendingCall::Stream(tx) => {
                        let _ = tx.send(Err("WebSocket disconnected".to_string()));
                    }
                }
            }
            *inner.outbound_tx.lock().await = None;
            let _ = inner.state_tx.send(ConnectionState::Disconnected);
        });

        Ok(())
    }

    /// Reconnect with exponential backoff until the server is reachable again.
    pub async fn reconnect_with_backoff(&self, max_attempts: u32) -> Result<()> {
        let mut delay = Duration::from_millis(250);
        for attempt in 1..=max_attempts {
            let _ = self.inner.state_tx.send(ConnectionState::Reconnecting {
                attempt,
                reason: "reconnecting".to_string(),
            });
            match self.establish_socket().await {
                Ok(()) => return Ok(()),
                Err(err) => {
                    if attempt == max_attempts {
                        return Err(err);
                    }
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(Duration::from_secs(5));
                }
            }
        }
        Err(anyhow!("reconnect exhausted"))
    }

    pub async fn call_raw(&self, tag: &str, payload: Value) -> Result<Value> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed).to_string();
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .await
            .insert(id.clone(), PendingCall::Unary(tx));

        let out_tx = self
            .inner
            .outbound_tx
            .lock()
            .await
            .clone()
            .ok_or_else(|| anyhow!("WebSocket is not connected"))?;

        out_tx
            .send(ClientRpcFrame::request(id.clone(), tag, payload))
            .map_err(|_| anyhow!("outbound channel closed"))?;

        let result = tokio::time::timeout(Duration::from_secs(30), rx)
            .await
            .map_err(|_| anyhow!("RPC {tag} timed out"))?
            .map_err(|_| anyhow!("RPC {tag} cancelled"))?;

        result.map_err(|e| anyhow!("RPC {tag} failed: {e}"))
    }

    pub async fn subscribe_raw(&self, tag: &str, payload: Value) -> Result<RpcStream> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed).to_string();
        let (tx, rx) = mpsc::unbounded_channel();
        self.inner
            .pending
            .lock()
            .await
            .insert(id.clone(), PendingCall::Stream(tx));

        let out_tx = self
            .inner
            .outbound_tx
            .lock()
            .await
            .clone()
            .ok_or_else(|| anyhow!("WebSocket is not connected"))?;

        out_tx
            .send(ClientRpcFrame::request(id.clone(), tag, payload))
            .map_err(|_| anyhow!("outbound channel closed"))?;

        Ok(RpcStream {
            request_id: id,
            rx,
            tx_out: out_tx,
        })
    }

    // ---- High-level typed RPC methods (HANDOFF.md section 6.2) ----

    pub async fn probe(&self) -> Result<ServerProbeResult> {
        let val = self.call_raw(methods::SERVER_PROBE.tag, json!({})).await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn get_config(&self) -> Result<ServerConfigSnapshot> {
        let val = self.call_raw(methods::SERVER_GET_CONFIG.tag, json!({})).await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn get_settings(&self) -> Result<Value> {
        self.call_raw(methods::SERVER_GET_SETTINGS.tag, json!({})).await
    }

    /// `server.updateSettings` takes `{ patch, providerInstanceMutation? }`.
    pub async fn update_settings(&self, patch: Value) -> Result<Value> {
        self.call_raw(methods::SERVER_UPDATE_SETTINGS.tag, json!({ "patch": patch }))
            .await
    }

    /// Create, update or delete one provider instance (`providerInstanceMutation`).
    pub async fn mutate_provider_instance(&self, mutation: Value) -> Result<Value> {
        self.call_raw(
            methods::SERVER_UPDATE_SETTINGS.tag,
            json!({ "patch": {}, "providerInstanceMutation": mutation }),
        )
        .await
    }

    /// Turn a built-in provider instance (e.g. `kiro`) on or off, then refresh providers.
    pub async fn set_provider_enabled(&self, instance_id: &str, driver: &str, enabled: bool) -> Result<()> {
        self.mutate_provider_instance(json!({
            "operation": "upsert",
            "instanceId": instance_id,
            "instance": { "driver": driver, "enabled": enabled },
        }))
        .await?;
        self.refresh_providers().await?;
        Ok(())
    }

    pub async fn subscribe_shell(&self) -> Result<RpcStream> {
        self.subscribe_raw(methods::ORCHESTRATION_SUBSCRIBE_SHELL.tag, json!({}))
            .await
    }

    pub async fn subscribe_thread(&self, thread_id: &str) -> Result<RpcStream> {
        self.subscribe_raw(
            methods::ORCHESTRATION_SUBSCRIBE_THREAD.tag,
            json!({ "threadId": thread_id }),
        )
        .await
    }

    pub async fn get_thread_projection(&self, thread_id: &str) -> Result<Value> {
        self.call_raw(
            methods::ORCHESTRATION_GET_THREAD_PROJECTION.tag,
            json!({ "threadId": thread_id }),
        )
        .await
    }

    pub async fn dispatch_command(&self, command: Value) -> Result<Value> {
        self.call_raw(methods::ORCHESTRATION_DISPATCH_COMMAND.tag, command)
            .await
    }

    pub async fn get_turn_diff(&self, payload: Value) -> Result<Value> {
        self.call_raw(methods::ORCHESTRATION_GET_TURN_DIFF.tag, payload)
            .await
    }

    pub async fn get_full_thread_diff(&self, thread_id: &str, to_turn_count: u64) -> Result<Value> {
        self.call_raw(
            methods::ORCHESTRATION_GET_FULL_THREAD_DIFF.tag,
            json!({ "threadId": thread_id, "toTurnCount": to_turn_count }),
        )
        .await
    }

    pub async fn search_threads(&self, query: &str) -> Result<Value> {
        self.call_raw(
            methods::ORCHESTRATION_SEARCH_THREADS.tag,
            json!({ "query": query }),
        )
        .await
    }

    pub async fn force_stop_thread(&self, thread_id: &str) -> Result<Value> {
        self.call_raw(
            methods::ORCHESTRATION_FORCE_STOP_THREAD.tag,
            json!({ "threadId": thread_id }),
        )
        .await
    }

    pub async fn get_native_child_work(&self, thread_id: &str) -> Result<Value> {
        self.call_raw(
            methods::ORCHESTRATION_GET_NATIVE_CHILD_WORK.tag,
            json!({ "threadId": thread_id }),
        )
        .await
    }

    pub async fn projects_search_entries(&self, cwd: &str, query: &str, limit: u32) -> Result<Value> {
        self.call_raw(
            methods::PROJECTS_SEARCH_ENTRIES.tag,
            json!({ "cwd": cwd, "query": query, "limit": limit }),
        )
        .await
    }

    pub async fn projects_create_new(&self, payload: Value) -> Result<Value> {
        self.call_raw(methods::PROJECTS_CREATE_NEW.tag, payload).await
    }

    pub async fn projects_mutate(&self, mutation: Value) -> Result<Value> {
        self.call_raw("projects.mutate", mutation).await
    }

    pub async fn vcs_create_worktree(&self, cwd: &str, ref_name: &str, new_ref_name: &str) -> Result<Value> {
        let payload = json!({
            "cwd": cwd,
            "refName": ref_name,
            "newRefName": new_ref_name,
            "path": Value::Null,
        });
        self.call_raw(methods::VCS_CREATE_WORKTREE.tag, payload).await
    }

    pub async fn vcs_remove_worktree(&self, cwd: &str, path: &str, force: bool) -> Result<Value> {
        self.call_raw(
            methods::VCS_REMOVE_WORKTREE.tag,
            json!({ "cwd": cwd, "path": path, "force": force }),
        )
        .await
    }

    pub async fn vcs_list_refs(&self, cwd: &str) -> Result<Value> {
        self.call_raw(methods::VCS_LIST_REFS.tag, json!({ "cwd": cwd }))
            .await
    }

    pub async fn git_run_stacked_action(&self, payload: Value) -> Result<RpcStream> {
        self.subscribe_raw(methods::GIT_RUN_STACKED_ACTION.tag, payload)
            .await
    }

    pub async fn refresh_providers(&self) -> Result<Value> {
        self.call_raw(methods::SERVER_REFRESH_PROVIDERS.tag, json!({}))
            .await
    }

    pub async fn search_acp_registry(&self, query: &str) -> Result<Value> {
        self.call_raw(
            methods::SERVER_SEARCH_ACP_REGISTRY.tag,
            json!({ "query": query }),
        )
        .await
    }

    pub async fn list_acp_registry_providers(&self, instance_id: &str, project_id: &str) -> Result<Value> {
        self.call_raw(
            methods::SERVER_LIST_ACP_REGISTRY_PROVIDERS.tag,
            json!({ "instanceId": instance_id, "projectId": project_id }),
        )
        .await
    }

    /// Install an agent from the ACP Registry: download it (`server.prepareAcpRegistryAgent`),
    /// then add an `acpRegistry` provider instance for it. Returns the new instance id.
    pub async fn install_acp_agent(&self, agent_id: &str, display_name: &str) -> Result<String> {
        self.call_raw("server.prepareAcpRegistryAgent", json!({ "agentId": agent_id }))
            .await?;
        let instance_id = acp_instance_id(agent_id);
        self.mutate_provider_instance(json!({
            "operation": "create",
            "instanceId": instance_id,
            "instance": {
                "driver": "acpRegistry",
                "enabled": true,
                "displayName": display_name,
                "config": { "agentId": agent_id, "distribution": "auto" },
            },
        }))
        .await?;
        self.refresh_providers().await?;
        Ok(instance_id)
    }

    pub async fn set_acp_registry_provider(&self, payload: Value) -> Result<Value> {
        self.call_raw(methods::SERVER_SET_ACP_REGISTRY_PROVIDER.tag, payload)
            .await
    }

    pub async fn disable_acp_registry_provider(
        &self,
        instance_id: &str,
        project_id: &str,
        provider_id: &str,
    ) -> Result<Value> {
        self.call_raw(
            methods::SERVER_DISABLE_ACP_REGISTRY_PROVIDER.tag,
            json!({ "instanceId": instance_id, "projectId": project_id, "providerId": provider_id }),
        )
        .await
    }

    pub async fn terminal_open(
        &self,
        thread_id: &str,
        terminal_id: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
    ) -> Result<Value> {
        self.call_raw(
            methods::TERMINAL_OPEN.tag,
            json!({
                "threadId": thread_id,
                "terminalId": terminal_id,
                "cwd": cwd,
                "cols": cols,
                "rows": rows,
            }),
        )
        .await
    }

    /// Attaches to a terminal session (opening it when needed) and streams its events:
    /// `started` (with `snapshot.history`), `output` (`data`), `exited`, `closed`, `error`.
    pub async fn terminal_attach(
        &self,
        thread_id: &str,
        terminal_id: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
    ) -> Result<RpcStream> {
        self.subscribe_raw(
            methods::TERMINAL_ATTACH.tag,
            json!({
                "threadId": thread_id,
                "terminalId": terminal_id,
                "cwd": cwd,
                "cols": cols,
                "rows": rows,
                "resume": true,
            }),
        )
        .await
    }

    pub async fn terminal_write(&self, thread_id: &str, terminal_id: &str, data: &str) -> Result<Value> {
        self.call_raw(
            methods::TERMINAL_WRITE.tag,
            json!({
                "threadId": thread_id,
                "terminalId": terminal_id,
                "data": data,
            }),
        )
        .await
    }

    pub async fn terminal_resize(&self, thread_id: &str, terminal_id: &str, cols: u16, rows: u16) -> Result<Value> {
        self.call_raw(
            methods::TERMINAL_RESIZE.tag,
            json!({
                "threadId": thread_id,
                "terminalId": terminal_id,
                "cols": cols,
                "rows": rows,
            }),
        )
        .await
    }

    pub async fn terminal_close(&self, thread_id: &str, terminal_id: &str) -> Result<Value> {
        self.call_raw(
            methods::TERMINAL_CLOSE.tag,
            json!({
                "threadId": thread_id,
                "terminalId": terminal_id,
            }),
        )
        .await
    }

    pub async fn get_usage_summary(&self, since_day: &str, until_day: &str, time_zone: &str) -> Result<Value> {
        self.call_raw(
            methods::SERVER_GET_USAGE_SUMMARY.tag,
            json!({ "sinceDay": since_day, "untilDay": until_day, "timeZone": time_zone }),
        )
        .await
    }

    pub async fn get_storage_cleanup_report(&self) -> Result<Value> {
        let mut stream = self
            .subscribe_raw(methods::SERVER_GET_STORAGE_CLEANUP_REPORT.tag, json!({}))
            .await?;
        let first = tokio::time::timeout(Duration::from_secs(10), stream.next())
            .await
            .map_err(|_| anyhow!("RPC server.getStorageCleanupReport timed out"))?;
        stream.interrupt();
        match first {
            Some(Ok(val)) => Ok(val),
            Some(Err(e)) => Err(anyhow!("RPC server.getStorageCleanupReport failed: {e}")),
            None => Ok(Value::Null),
        }
    }

    pub async fn run_storage_cleanup(&self) -> Result<Value> {
        self.call_raw(methods::SERVER_RUN_STORAGE_CLEANUP.tag, json!({}))
            .await
    }

    pub async fn get_database_storage(&self) -> Result<Value> {
        let mut stream = self
            .subscribe_raw(methods::SERVER_GET_DATABASE_STORAGE.tag, json!({}))
            .await?;
        let first = tokio::time::timeout(Duration::from_secs(10), stream.next())
            .await
            .map_err(|_| anyhow!("RPC server.getDatabaseStorage timed out"))?;
        stream.interrupt();
        match first {
            Some(Ok(val)) => Ok(val),
            Some(Err(e)) => Err(anyhow!("RPC server.getDatabaseStorage failed: {e}")),
            None => Ok(Value::Null),
        }
    }

    /// `orchestration.launchThread`: create a thread (with its worktree) and start its first run.
    /// Returns the server's thread id.
    pub async fn launch_thread(&self, payload: Value) -> Result<String> {
        let res = self.call_raw("orchestration.launchThread", payload).await?;
        res.get("threadId")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| anyhow!("launchThread returned no threadId"))
    }

    /// Register a folder on the server's machine as a project; returns the project id.
    pub async fn create_project(&self, title: &str, workspace_root: &str) -> Result<String> {
        let project_id = t3_proto::commands::new_id();
        self.projects_mutate(t3_proto::commands::project_create(&project_id, title, workspace_root))
            .await?;
        Ok(project_id)
    }

    /// Full diff of a thread up to `to_turn_count`; empty text when there is nothing to show
    /// (for example right after a rollback).
    pub async fn full_thread_diff_text(&self, thread_id: &str, to_turn_count: u64) -> Result<String> {
        if to_turn_count == 0 {
            return Ok(String::new());
        }
        match self.get_full_thread_diff(thread_id, to_turn_count).await {
            Ok(v) => Ok(v.get("diff").and_then(Value::as_str).unwrap_or_default().to_string()),
            Err(err) if err.to_string().contains("CheckpointTurnRange") => Ok(String::new()),
            Err(err) => Err(err),
        }
    }

    /// Commit everything in a thread's worktree (`git.runStackedAction`, action `commit`).
    /// Waits for the action to finish and returns its last event.
    pub async fn commit_worktree(&self, thread_id: &str, worktree_path: &str, message: &str) -> Result<Value> {
        let mut stream = self
            .git_run_stacked_action(json!({
                "actionId": t3_proto::commands::new_id(),
                "cwd": worktree_path,
                "action": "commit",
                "commitMessage": message,
                "threadId": thread_id,
            }))
            .await?;
        let mut last = Value::Null;
        loop {
            match tokio::time::timeout(Duration::from_secs(120), stream.next()).await {
                Err(_) => return Err(anyhow!("commit timed out")),
                Ok(None) => break,
                Ok(Some(Err(e))) => return Err(anyhow!("commit failed: {e}")),
                Ok(Some(Ok(ev))) => {
                    let kind = ev.get("kind").or_else(|| ev.get("type")).and_then(Value::as_str).unwrap_or("");
                    if kind == "action_failed" {
                        let msg = ev.get("message").and_then(Value::as_str).unwrap_or("git action failed");
                        return Err(anyhow!("{msg}"));
                    }
                    let done = kind == "action_finished";
                    last = ev;
                    if done {
                        break;
                    }
                }
            }
        }
        Ok(last)
    }

    /// Wait until the socket is connected (or `timeout` passes).
    pub async fn wait_connected(&self, timeout: Duration) -> bool {
        let mut rx = self.connection_state();
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if matches!(*rx.borrow(), ConnectionState::Connected { .. }) {
                return true;
            }
            match tokio::time::timeout_at(deadline, rx.changed()).await {
                Ok(Ok(())) => continue,
                _ => return false,
            }
        }
    }

    /// Keep the socket up: whenever it drops, reconnect with backoff (forever).
    /// Streams fail with an error on a drop; their owners resubscribe once connected again.
    pub fn spawn_auto_reconnect(&self) {
        let client = self.clone();
        tokio::spawn(async move {
            let mut rx = client.connection_state();
            loop {
                if rx.changed().await.is_err() {
                    return;
                }
                if *rx.borrow() == ConnectionState::Disconnected {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    while client.reconnect_with_backoff(8).await.is_err() {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });
    }

}

async fn handle_inbound_frame(
    inner: &Arc<Inner>,
    out_tx: &mpsc::UnboundedSender<ClientRpcFrame>,
    frame: ServerRpcFrame,
) {
    match frame {
        ServerRpcFrame::Exit { request_id, exit } => {
            let mut pending = inner.pending.lock().await;
            if let Some(call) = pending.remove(&request_id) {
                let res = exit.into_result();
                match call {
                    PendingCall::Unary(tx) => {
                        let _ = tx.send(res);
                    }
                    PendingCall::Stream(tx) => {
                        if let Err(err) = res {
                            let _ = tx.send(Err(err));
                        }
                    }
                }
            }
        }
        ServerRpcFrame::Chunk { request_id, values } => {
            // Send Effect RPC Ack so the server continues streaming within its ack window.
            let _ = out_tx.send(ClientRpcFrame::ack(request_id.clone()));
            let pending = inner.pending.lock().await;
            if let Some(PendingCall::Stream(tx)) = pending.get(&request_id) {
                for val in values {
                    let _ = tx.send(Ok(val));
                }
            }
        }
        // The server pings idle sockets and closes them when no Pong comes back.
        ServerRpcFrame::Ping => {
            let _ = out_tx.send(ClientRpcFrame::Pong);
        }
        ServerRpcFrame::Pong | ServerRpcFrame::Unknown => {}
        ServerRpcFrame::Defect { defect } => {
            warn!("server RPC defect: {defect}");
        }
    }
}

/// Provider instance ids allow `[a-zA-Z][a-zA-Z0-9_-]*`, at most 64 characters.
pub fn acp_instance_id(agent_id: &str) -> String {
    let mut id: String = agent_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if !id.starts_with(|c: char| c.is_ascii_alphabetic()) {
        id.insert_str(0, "acp-");
    }
    id.truncate(64);
    id
}
