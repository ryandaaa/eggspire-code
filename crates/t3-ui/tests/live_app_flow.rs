//! The app's own state and bridge against a live `t3code-cleaned` server.
//!
//! Everything goes through `AppState` methods (what the buttons and keys call) and the real
//! background bridge, exactly as the window does, with no RPC calls made by the test itself:
//! pair with the printed Pairing URL, turn Kiro on, add a project, start 3 agents in 3
//! worktrees from the new-task form, approve each from the thread view, see the live diff,
//! revert agent 3, accept and commit agents 1 and 2, send a follow-up that is queued and
//! declined, and run a command in the terminal drawer.
//!
//! Needs Node 26 and the built server bundle (`EGGSPIRE_SERVER_BIN` to point elsewhere).

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};
use t3_client::{ClientStateStore, CredentialStore};
use t3_proto::{WorkStatusGroup, commands};
use t3_ui::{ActiveScreen, AppState, bridge};

fn server_bin() -> PathBuf {
    std::env::var("EGGSPIRE_SERVER_BIN").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../t3code-cleaned/apps/server/dist/bin.mjs")
    })
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_server(base_dir: &Path, cwd: &Path) -> (Server, String) {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let fake_kiro = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../t3-client/tests/fake-kiro");
    let mut child = Command::new("node")
        .arg(server_bin())
        .args(["serve", "--port", &port.to_string(), "--base-dir"])
        .arg(base_dir)
        .arg("--no-browser")
        .arg(cwd)
        .env("PATH", format!("{}:{}", fake_kiro.display(), std::env::var("PATH").unwrap_or_default()))
        .env("FAKE_KIRO_LOG", base_dir.join("fake-kiro.log"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn server (is Node 26 on PATH?)");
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
    let pairing = rx.recv_timeout(Duration::from_secs(60)).expect("server printed a Pairing URL");
    (Server(child), pairing)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().expect("git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Applies bridge events, as the window's poll loop does.
fn pump(state: &mut AppState) {
    let events: Vec<_> = state.ui_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
    for ev in events {
        state.apply_ui_event(ev);
    }
}

fn wait_for(state: &mut AppState, what: &str, secs: u64, mut pred: impl FnMut(&mut AppState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        pump(state);
        if pred(state) {
            return;
        }
        if Instant::now() > deadline {
            panic!(
                "timed out waiting for {what}; notice={:?} label={:?} logs={:?}",
                state.status_notice,
                state.connection_label,
                state.logs.iter().rev().take(5).collect::<Vec<_>>()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn daily_flow_through_the_app_state_and_bridge() {
    assert!(server_bin().exists(), "server bundle missing at {}", server_bin().display());
    let root = std::env::temp_dir().join(format!("eggspire-app-{}", commands::new_id()));
    let base_dir = root.join("t3-home");
    let repo = root.join("sample-repo");
    std::fs::create_dir_all(&base_dir).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("README.md"), "# Repo\n").unwrap();
    std::fs::write(repo.join("src/main.rs"), "fn main() {}\n").unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.email", "e2e@eggspire.local"]);
    git(&repo, &["config", "user.name", "Eggspire E2E"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "initial commit"]);

    let (_server, pairing_url) = spawn_server(&base_dir, &root);

    // The window starts in preview (nothing saved) with the bridge running.
    let store = ClientStateStore::new();
    let creds_path = root.join("credentials.json");
    let (tx, rx) = bridge::spawn_bridge(store.clone(), CredentialStore::with_path(creds_path.clone()), None);
    let mut state = AppState::new(store.clone(), Some(tx));
    state.ui_rx = Some(rx);
    state.seed_realistic_workspace();
    assert!(!state.live);

    // 1. Pair from Settings: the preview data goes away and the token is saved.
    state.pairing_input = pairing_url.clone();
    state.pair_from_input();
    wait_for(&mut state, "connected", 30, |s| s.live);
    assert!(state.connection_label.contains("terhubung"), "{}", state.connection_label);
    assert!(state.active_thread_id.is_none());
    let saved = CredentialStore::with_path(creds_path).load_active().unwrap().expect("saved connection");
    assert!(!saved.bearer_token.is_empty());
    wait_for(&mut state, "shell synced", 20, |s| s.store.shell_synced());
    assert!(state.store.threads().is_empty(), "demo threads must not leak into a live server");

    // 2. Turn Kiro on from Providers; models come from the server.
    wait_for(&mut state, "provider list", 20, |s| {
        s.store.config().providers.iter().any(|p| p.instance_id == "kiro")
    });
    state.toggle_provider("kiro");
    wait_for(&mut state, "kiro ready", 40, |s| {
        s.store
            .config()
            .providers
            .iter()
            .any(|p| p.instance_id == "kiro" && p.enabled && p.status == "ready")
    });
    // Pick Kiro the way the model button does.
    let kiro = state
        .model_choices()
        .into_iter()
        .find(|c| c.provider == "kiro")
        .unwrap_or_else(|| panic!("kiro never offered: {:?}", state.model_choices()));
    state.set_model(&kiro.provider, &kiro.model);

    // 3. Add the repo as a project from Settings.
    state.new_project_path = repo.to_string_lossy().to_string();
    state.add_project_from_input();
    wait_for(&mut state, "project", 20, |s| !s.store.projects().is_empty());

    // 4. Three agents from the new-task form, each in its own worktree.
    let mut tids = Vec::new();
    for n in 1..=3 {
        state.create_new_thread();
        assert!(state.drafting_new_task);
        state.new_task_branch = format!("eggspire/task-{n}");
        state.main_composer = format!("catatan agen {n}");
        state.send_composer(false);
        assert!(state.launch_pending);
        wait_for(&mut state, "thread launched", 30, |s| !s.launch_pending);
        let tid = state.active_thread_id.clone().expect("opened the new thread");
        assert!(tid.starts_with("thread:"), "server-made id: {tid}");
        assert_eq!(state.active_screen, ActiveScreen::Thread);
        tids.push(tid);
    }
    wait_for(&mut state, "3 threads waiting for me", 40, |s| {
        let needs = s.store.threads_by_group(WorkStatusGroup::NeedsYou);
        tids.iter().all(|t| needs.iter().any(|r| &r.id == t))
    });

    // 5. Approve each from its thread view; the live subscription brings the diff.
    let mut worktrees = Vec::new();
    for (i, tid) in tids.iter().enumerate() {
        state.open_thread(tid);
        wait_for(&mut state, "approval in thread view", 30, |s| {
            s.store.thread_detail(tid).is_some_and(|d| d.pending_approval.is_some())
        });
        let d = state.store.thread_detail(tid).unwrap();
        assert!(d.messages.iter().any(|m| m.text.contains(&format!("catatan agen {}", i + 1))));
        state.respond_approval_shortcut("accept");
        wait_for(&mut state, "turn done with diff", 40, |s| {
            s.store
                .thread_detail(tid)
                .is_some_and(|d| !d.is_running() && d.latest_turn_count >= 1 && !d.diffs.is_empty())
        });
        let d = state.store.thread_detail(tid).unwrap();
        assert!(d.diffs[0].lines.iter().any(|l| l.content.contains(&format!("catatan agen {}", i + 1))));
        state.open_diff();
        assert_eq!(state.active_screen, ActiveScreen::Diff);
        assert_eq!(state.selected_diff_file.as_deref(), Some("eggspire-1.txt"));
        let wt = d.shell.worktree_path.clone().expect("worktree");
        assert_eq!(d.shell.branch.as_deref(), Some(format!("eggspire/task-{}", i + 1).as_str()));
        assert!(Path::new(&wt).join("eggspire-1.txt").exists());
        worktrees.push(wt);
    }

    // 6a. Revert agent 3 (Batalkan turn / key U on the diff screen).
    state.open_thread(&tids[2]);
    state.rollback_active_turn();
    wait_for(&mut state, "rollback", 30, |s| {
        s.store.thread_detail(&tids[2]).is_some_and(|d| d.latest_turn_count == 0 && d.diffs.is_empty())
    });
    assert!(!Path::new(&worktrees[2]).join("eggspire-1.txt").exists());

    // 6b. Accept agents 1 and 2 (Terima dan commit / key C).
    for i in 0..2 {
        state.open_thread(&tids[i]);
        wait_for(&mut state, "detail loaded", 20, |s| {
            s.store.thread_detail(&tids[i]).is_some_and(|d| d.loaded)
        });
        state.accept_and_commit();
        assert_eq!(state.active_screen, ActiveScreen::Main);
        let wt = PathBuf::from(&worktrees[i]);
        wait_for(&mut state, "commit", 30, |_| git(&wt, &["log", "--oneline"]).lines().count() >= 2);
        assert!(git(&wt, &["log", "-1", "--format=%s"]).to_lowercase().contains(&format!("agen {}", i + 1)));
        assert_eq!(git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(), format!("eggspire/task-{}", i + 1));
    }
    assert_eq!(git(&repo, &["log", "--oneline", "main"]).lines().count(), 1, "main untouched");

    // 7. Follow-up on agent 1 from the composer, then decline (key N).
    state.open_thread(&tids[0]);
    state.main_composer = "tambah catatan kedua".to_string();
    state.send_composer(false);
    wait_for(&mut state, "second approval", 30, |s| {
        s.store.thread_detail(&tids[0]).is_some_and(|d| d.pending_approval.is_some())
    });
    state.respond_approval_shortcut("decline");
    wait_for(&mut state, "declined turn settles", 30, |s| {
        s.store
            .thread_detail(&tids[0])
            .is_some_and(|d| d.pending_approval.is_none() && !d.is_running())
    });
    assert!(!Path::new(&worktrees[0]).join("eggspire-2.txt").exists());

    // 8. Terminal drawer in agent 1's worktree.
    state.toggle_terminal();
    assert!(state.terminal_drawer_open);
    std::thread::sleep(Duration::from_millis(800));
    state.run_terminal_command("echo EGGSPIRE_$((40+2))");
    wait_for(&mut state, "terminal output", 20, |s| {
        s.terminal_buffer.lines().iter().any(|l| l.contains("EGGSPIRE_42"))
    });

    let _ = std::fs::remove_dir_all(&root);
}
