//! End-to-end test of the Milestone 1 flow against a live `t3code-cleaned` server.
//!
//! Spawns `t3code-cleaned/apps/server/dist/bin.mjs serve` with an isolated base dir, a real git
//! repository and a fake `kiro-cli` (tests/fake-kiro) first on PATH, then drives it only through
//! the Rust client:
//! 1. Pairing: read the Pairing URL the server prints, exchange it for a bearer token
//!    (`/oauth/token`), save it in a `CredentialStore`, mint a WebSocket ticket, connect.
//! 2. Thin server: built-in providers are codex, claudeAgent and kiro only.
//! 3. Turn Kiro on (`server.updateSettings` provider instance mutation) and wait until ready.
//! 4. Register the repo as a project, launch 3 agents in 3 git worktrees
//!    (`orchestration.launchThread`), follow them through `subscribeShell` into the store.
//! 5. Each agent asks to write a file: approve it (`runtime-request.respond`), wait for the
//!    checkpoint, read the full diff.
//! 6. Revert agent 3 (`checkpoint.rollback` with restoreFiles): its file leaves the worktree.
//!    Accept agents 1 and 2 (`git.runStackedAction` commit): a commit lands on their branches.
//! 7. A follow-up message on agent 1 (`message.dispatch`) runs a second turn, declined.
//! 8. Terminal RPC, then a server restart: the client reconnects by itself and the threads
//!    are still there.
//!
//! Needs Node 26 and a built server bundle. Set EGGSPIRE_SERVER_BIN to point elsewhere.

use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use t3_client::{
    ClientStateStore, ConnectionState, CredentialStore, T3RpcClient, TerminalBuffer, pair_with_server,
};
use t3_proto::{ModelSelection, ThreadDetailState, WorkStatusGroup, commands};

fn find_server_bin() -> PathBuf {
    if let Ok(p) = std::env::var("EGGSPIRE_SERVER_BIN") {
        return PathBuf::from(p);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("t3code-cleaned/apps/server/dist/bin.mjs")
}

fn fake_kiro_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-kiro")
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().unwrap().port()
}

struct ServerProcess {
    child: Child,
    pairing_url: Option<String>,
}

impl ServerProcess {
    fn spawn(server_bin: &Path, base_dir: &Path, cwd: &Path, port: u16) -> Self {
        let path = format!(
            "{}:{}",
            fake_kiro_dir().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = Command::new("node")
            .arg(server_bin)
            .arg("serve")
            .arg("--port")
            .arg(port.to_string())
            .arg("--base-dir")
            .arg(base_dir)
            .arg("--no-browser")
            .arg(cwd)
            .env("PATH", path)
            .env("FAKE_KIRO_LOG", base_dir.join("fake-kiro.log"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("failed to spawn t3code-cleaned server (is Node 26 on PATH?)");

        // The server prints `Pairing URL: http://host/pair#token=...` once it listens.
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std_mpsc::channel();
        std::thread::spawn(move || {
            let mut sent = false;
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if !sent {
                    if let Some(url) = line.trim().strip_prefix("Pairing URL:") {
                        let _ = tx.send(url.trim().to_string());
                        sent = true;
                    }
                }
            }
        });
        let pairing_url = rx.recv_timeout(Duration::from_secs(60)).ok();
        Self { child, pairing_url }
    }

    fn kill_and_wait(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.kill_and_wait();
    }
}

async fn wait_for_server_ready(base_url: &str) {
    let http = reqwest::Client::new();
    let url = format!("{base_url}/.well-known/t3/environment");
    for _ in 0..200 {
        if let Ok(resp) = http.get(&url).send().await {
            if resp.status().is_success() {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    panic!("server at {base_url} did not become ready in time");
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().expect("git");
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn init_temp_git_repo(repo_dir: &Path) {
    std::fs::create_dir_all(repo_dir.join("src")).unwrap();
    std::fs::write(repo_dir.join("README.md"), "# Eggspire Test Repo\n").unwrap();
    std::fs::write(repo_dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    git(repo_dir, &["init", "-b", "main"]);
    git(repo_dir, &["config", "user.email", "e2e@eggspire.local"]);
    git(repo_dir, &["config", "user.name", "Eggspire E2E"]);
    git(repo_dir, &["add", "."]);
    git(repo_dir, &["commit", "-m", "initial commit"]);
}

/// Load the projection into the store and return the thread detail.
async fn load_detail(client: &T3RpcClient, store: &ClientStateStore, tid: &str) -> ThreadDetailState {
    let projection = client.get_thread_projection(tid).await.expect("getThreadProjection");
    store.set_thread_projection(&projection);
    store.thread_detail(tid).expect("detail in store")
}

async fn wait_detail(
    client: &T3RpcClient,
    store: &ClientStateStore,
    tid: &str,
    what: &str,
    pred: impl Fn(&ThreadDetailState) -> bool,
) -> ThreadDetailState {
    for _ in 0..240 {
        let d = load_detail(client, store, tid).await;
        if pred(&d) {
            return d;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let d = load_detail(client, store, tid).await;
    panic!(
        "timed out waiting for {what} on {tid}: run={:?} approval={:?} checkpoints={}",
        d.run_status,
        d.pending_approval.as_ref().map(|a| &a.kind),
        d.checkpoints.len()
    );
}

/// Feed the shell stream into the store in the background, resubscribing after drops.
fn pump_shell(client: T3RpcClient, store: ClientStateStore) {
    tokio::spawn(async move {
        loop {
            if !client.wait_connected(Duration::from_secs(30)).await {
                continue;
            }
            let Ok(mut stream) = client.subscribe_shell().await else {
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            };
            while let Some(Ok(frame)) = stream.next().await {
                store.apply_shell_frame(&frame);
                if store.take_needs_resubscribe() {
                    stream.interrupt();
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn milestone_1_flow_against_live_thin_server() {
    let server_bin = find_server_bin();
    assert!(server_bin.exists(), "server bundle not found at {}", server_bin.display());

    let run_id = commands::new_id();
    let temp_root = std::env::temp_dir().join(format!("eggspire-e2e-{run_id}"));
    let base_dir = temp_root.join("t3-home");
    let repo_dir = temp_root.join("sample-repo");
    std::fs::create_dir_all(&base_dir).unwrap();
    init_temp_git_repo(&repo_dir);
    let repo = repo_dir.to_string_lossy().to_string();

    let port = free_port();
    let server_url = format!("http://127.0.0.1:{port}");
    let mut server = ServerProcess::spawn(&server_bin, &base_dir, &temp_root, port);
    wait_for_server_ready(&server_url).await;

    // 1. Pairing with the URL the server printed, then save and reload the credential.
    let pairing_url = server.pairing_url.clone().expect("server printed a pairing URL");
    let conn = pair_with_server("", &pairing_url, "eggspire-e2e").await.expect("pairing exchange");
    assert_eq!(conn.server_url, server_url);
    assert!(!conn.bearer_token.is_empty());
    let creds = CredentialStore::with_path(temp_root.join("credentials.json"));
    creds.save_connection(conn.clone()).expect("save connection");
    let saved = creds.load_active().unwrap().expect("active connection");
    assert_eq!(saved.server_url, server_url);

    let client = T3RpcClient::connect(&saved.server_url, &saved.bearer_token)
        .await
        .expect("connect with paired token");
    client.spawn_auto_reconnect();

    // 2. Thin server provider list.
    let config = client.get_config().await.expect("server.getConfig");
    let drivers: Vec<&str> = config.providers.iter().map(|p| p.driver.as_str()).collect();
    for d in ["codex", "claudeAgent", "kiro"] {
        assert!(drivers.contains(&d), "missing {d}: {drivers:?}");
    }
    for removed in ["cursor", "opencode", "antigravity", "pi", "muse"] {
        assert!(!drivers.contains(&removed), "{removed} should be gone: {drivers:?}");
    }

    // 3. Kiro on.
    client.set_provider_enabled("kiro", "kiro", true).await.expect("enable kiro");
    let mut kiro_ready = false;
    for _ in 0..80 {
        let cfg = client.get_config().await.unwrap();
        if let Some(k) = cfg.providers.iter().find(|p| p.instance_id == "kiro") {
            if k.enabled && k.status == "ready" {
                kiro_ready = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(kiro_ready, "kiro provider did not become ready");

    // 4. Project + three agents in three worktrees.
    let store = ClientStateStore::new();
    pump_shell(client.clone(), store.clone());
    let project_id = client.create_project("Sample Repo", &repo).await.expect("project.create");
    let entries = client.projects_search_entries(&repo, "main", 20).await.expect("searchEntries");
    assert!(entries.to_string().contains("main.rs"));

    let model = ModelSelection::new("kiro", "default");
    let mut tids = Vec::new();
    for n in 1..=3 {
        let tid = client
            .launch_thread(commands::launch_thread(
                &project_id,
                &format!("Tugas {n}"),
                &model,
                "approval-required",
                "default",
                commands::worktree_strategy("main", &format!("eggspire/task-{n}")),
                &format!("catatan agen {n}"),
            ))
            .await
            .unwrap_or_else(|e| panic!("launchThread {n}: {e}"));
        assert!(tid.starts_with("thread:project:"), "server thread id: {tid}");
        tids.push(tid);
    }

    // The shell stream shows all three, waiting on me.
    let mut seen = false;
    for _ in 0..120 {
        let needs_me = store.threads_by_group(WorkStatusGroup::NeedsYou);
        if tids.iter().all(|t| needs_me.iter().any(|r| &r.id == t)) {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(
        seen,
        "shell stream never showed the 3 approvals: {:?}",
        store
            .threads()
            .iter()
            .map(|t| (t.id.clone(), t.status.clone(), t.has_pending_approval()))
            .collect::<Vec<_>>()
    );

    // A live thread subscription delivers a snapshot for agent 1.
    let mut tstream = client.subscribe_thread(&tids[0]).await.expect("subscribeThread");
    let first = tokio::time::timeout(Duration::from_secs(10), tstream.next())
        .await
        .expect("thread stream frame")
        .expect("thread stream open")
        .expect("thread frame ok");
    store.apply_thread_frame(&tids[0], &first);
    assert!(store.thread_detail(&tids[0]).unwrap().loaded);

    // 5. Approve each agent's file change, then read its diff.
    let mut worktrees = Vec::new();
    for (i, tid) in tids.iter().enumerate() {
        let n = i + 1;
        let d = wait_detail(&client, &store, tid, "approval", |d| d.pending_approval.is_some()).await;
        let approval = d.pending_approval.clone().unwrap();
        assert_eq!(approval.kind, "file-change");
        assert!(approval.offers("accept"));
        assert!(d.messages.iter().any(|m| m.text.contains(&format!("catatan agen {n}"))));
        client
            .dispatch_command(commands::runtime_request_respond(tid, &approval.request_id, "accept"))
            .await
            .expect("runtime-request.respond");

        let d = wait_detail(&client, &store, tid, "checkpoint", |d| {
            d.pending_approval.is_none() && !d.is_running() && d.latest_turn_count >= 1
        })
        .await;
        assert_eq!(d.changed_files.len(), 1, "agent {n} changed files: {:?}", d.changed_files);
        let file = d.changed_files[0].path.clone();
        assert_eq!(file, "eggspire-1.txt");

        let raw = client
            .full_thread_diff_text(tid, d.latest_turn_count as u64)
            .await
            .expect("getFullThreadDiff");
        store.set_thread_diff_from_unified(tid, &raw);
        let d = store.thread_detail(tid).unwrap();
        assert_eq!(d.diffs.len(), 1);
        assert!(d.diffs[0].lines.iter().any(|l| l.content.contains(&format!("catatan agen {n}"))));

        let wt = d.shell.worktree_path.clone().expect("worktree path on thread");
        assert!(Path::new(&wt).join(&file).exists(), "file in worktree {wt}");
        assert_eq!(d.shell.branch.as_deref(), Some(format!("eggspire/task-{n}").as_str()));
        worktrees.push(wt);
    }
    tstream.interrupt();

    // 6a. Revert agent 3.
    let d3 = load_detail(&client, &store, &tids[2]).await;
    let target = d3.revert_target().cloned().expect("revert target");
    client
        .dispatch_command(commands::checkpoint_rollback(&tids[2], &target.scope_id, &target.checkpoint_id))
        .await
        .expect("checkpoint.rollback");
    wait_detail(&client, &store, &tids[2], "rollback", |d| d.latest_turn_count == 0).await;
    assert!(!Path::new(&worktrees[2]).join("eggspire-1.txt").exists(), "reverted file must be gone");
    assert_eq!(client.full_thread_diff_text(&tids[2], 0).await.unwrap(), "");

    // 6b. Accept agents 1 and 2: commit in their worktrees.
    for i in 0..2 {
        client
            .commit_worktree(&tids[i], &worktrees[i], &format!("Eggspire: hasil agen {}", i + 1))
            .await
            .expect("git commit action");
        let log = git(Path::new(&worktrees[i]), &["log", "--oneline", "-1"]);
        assert!(log.contains(&format!("hasil agen {}", i + 1)), "commit on branch: {log}");
        let branch = git(Path::new(&worktrees[i]), &["rev-parse", "--abbrev-ref", "HEAD"]);
        assert_eq!(branch.trim(), format!("eggspire/task-{}", i + 1));
    }
    assert_eq!(git(&repo_dir, &["log", "--oneline", "main"]).lines().count(), 1, "main stays untouched");

    // 7. Follow-up message on agent 1 starts a second turn; decline it.
    let d1 = load_detail(&client, &store, &tids[0]).await;
    client
        .dispatch_command(commands::message_dispatch(&tids[0], "tambah catatan kedua", d1.active_run_id.as_deref()))
        .await
        .expect("message.dispatch");
    let d1 = wait_detail(&client, &store, &tids[0], "second approval", |d| d.pending_approval.is_some()).await;
    client
        .dispatch_command(commands::runtime_request_respond(
            &tids[0],
            &d1.pending_approval.unwrap().request_id,
            "decline",
        ))
        .await
        .expect("decline");
    wait_detail(&client, &store, &tids[0], "declined turn", |d| d.pending_approval.is_none() && !d.is_running())
        .await;
    assert!(!Path::new(&worktrees[0]).join("eggspire-2.txt").exists(), "declined change is not written");

    // 8a. Terminal RPC in agent 1's worktree.
    let opened = client
        .terminal_open(&tids[0], "default", &worktrees[0], 100, 30)
        .await
        .expect("terminal.open");
    let term_id = opened.get("terminalId").and_then(Value::as_str).unwrap_or("default").to_string();
    client.terminal_write(&tids[0], &term_id, "echo EGGSPIRE_TERM_OK\n").await.expect("terminal.write");
    client.terminal_resize(&tids[0], &term_id, 120, 40).await.expect("terminal.resize");
    client.terminal_close(&tids[0], &term_id).await.expect("terminal.close");
    let mut term_buf = TerminalBuffer::new(80, 24);
    term_buf.feed(b"\x1b[32mEGGSPIRE_TERM_OK\x1b[0m\r\n");
    assert!(term_buf.lines().iter().any(|l| l.contains("EGGSPIRE_TERM_OK")));

    // 8b. Server restart: the client reconnects by itself; threads persisted.
    let mut state_rx = client.connection_state();
    server.kill_and_wait();
    let dropped = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if !matches!(*state_rx.borrow(), ConnectionState::Connected { .. }) {
                return true;
            }
            if state_rx.changed().await.is_err() {
                return false;
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(dropped, "client should notice the server going away");

    let _server2 = ServerProcess::spawn(&server_bin, &base_dir, &temp_root, port);
    wait_for_server_ready(&server_url).await;
    assert!(client.wait_connected(Duration::from_secs(60)).await, "auto reconnect");
    client.probe().await.expect("probe after reconnect");
    let mut found = false;
    for _ in 0..80 {
        if tids.iter().all(|t| store.thread_shell(t).is_some()) && store.shell_synced() {
            found = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(found, "threads must persist across a restart");

    drop(_server2);
    let _ = std::fs::remove_dir_all(&temp_root);
}
