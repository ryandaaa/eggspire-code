//! Decoding tests against payloads captured from a live t3code-cleaned server
//! (fake Kiro agent, approval-required mode, Dec 2026).

use serde_json::Value;
use t3_proto::*;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn waiting_projection_shows_pending_file_change_approval() {
    let detail = ThreadDetailState::from_projection(&fixture("projection_waiting.json"), None);
    assert!(detail.loaded);
    assert!(detail.shell.id.starts_with("thread:project:"));
    assert_eq!(detail.shell.title, "Task 1");
    assert_eq!(detail.shell.model_selection.provider, "kiro");
    assert_eq!(detail.shell.branch.as_deref(), Some("eggspire/task-1"));

    let approval = detail.pending_approval.clone().expect("pending approval");
    assert_eq!(approval.kind, "file-change");
    assert!(approval.request_id.starts_with("runtime-request:"));
    assert_eq!(approval.thread_id, detail.shell.id);
    assert!(approval.offers("accept"));
    assert!(approval.offers("decline"));

    // user message, command, assistant text and the pending file change are shown;
    // the approval item is shown by the approval strip instead.
    let roles: Vec<_> = detail.messages.iter().map(|m| m.role.clone()).collect();
    assert_eq!(roles.first(), Some(&MessageRole::User));
    assert!(roles.contains(&MessageRole::Assistant));
    assert!(roles.contains(&MessageRole::Tool));
    assert!(detail.is_running());
    assert!(detail.active_run_id.is_some());
}

#[test]
fn accepted_projection_has_checkpoints_and_changed_files() {
    let detail = ThreadDetailState::from_projection(&fixture("projection_accepted.json"), None);
    assert!(detail.pending_approval.is_none());
    assert_eq!(detail.run_status.as_deref(), Some("completed"));
    assert!(!detail.is_running());
    assert_eq!(detail.checkpoints.len(), 2);
    assert_eq!(detail.latest_turn_count, 1);
    assert_eq!(detail.changed_files.len(), 1);
    assert_eq!(detail.changed_files[0].path, "eggspire-1.txt");
    assert_eq!(detail.shell.changed_files_count, 1);
    let target = detail.revert_target().expect("revert target");
    assert_eq!(target.turn_count, 0);
    assert!(!target.scope_id.is_empty());
}

#[test]
fn shell_snapshot_and_thread_rows_decode() {
    let items = fixture("shell_items.json");
    let snap = items
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "snapshot")
        .unwrap();
    let snapshot: ShellSnapshot = serde_json::from_value(snap["snapshot"].clone()).unwrap();
    assert!(!snapshot.threads.is_empty());
    for t in &snapshot.threads {
        assert!(t.id.starts_with("thread:project:"));
        assert_eq!(t.model_selection.provider, "kiro");
        // Every live row lands in exactly one work group.
        let _ = t.work_group();
    }
    assert!(!snapshot.projects.is_empty());
}

#[test]
fn thread_shell_groups_follow_server_state() {
    let mut t = ThreadShell { id: "t".into(), status: Some("running".into()), ..Default::default() };
    assert_eq!(t.work_group(), WorkStatusGroup::Running);
    t.pending_runtime_request = Some(PendingRuntimeRequestSummary { id: "r".into(), kind: "file-change".into() });
    assert_eq!(t.work_group(), WorkStatusGroup::NeedsYou);
    t.pending_runtime_request = None;
    t.status = Some("completed".into());
    assert_eq!(t.work_group(), WorkStatusGroup::ReadyToReview);
    t.settled_at = Some("2026-12-11T00:00:00Z".into());
    assert_eq!(t.work_group(), WorkStatusGroup::Done);
    t.status = Some("failed".into());
    t.last_error = Some("provider crashed\nstack".into());
    assert_eq!(t.work_group(), WorkStatusGroup::NeedsYou);
    assert_eq!(t.last_activity_summary().as_deref(), Some("provider crashed"));
}

#[test]
fn full_thread_diff_parses_new_and_modified_files() {
    let raw = fixture("full_thread_diff.json");
    let files = parse_unified_diff(raw["diff"].as_str().unwrap());
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].path, "eggspire-1.txt");
    assert_eq!(files[0].additions, 3);
    assert_eq!(files[0].deletions, 0);
    assert_eq!(files[0].lines.last().unwrap().content, "--- bukan header");
    assert_eq!(files[1].path, "README.md");
    assert_eq!((files[1].additions, files[1].deletions), (1, 1));
}

#[test]
fn model_selection_uses_instance_id_on_the_wire() {
    let sel = ModelSelection::new("claudeAgent", "claude-opus-5-5");
    let v = serde_json::to_value(&sel).unwrap();
    assert_eq!(v, serde_json::json!({"instanceId": "claudeAgent", "model": "claude-opus-5-5"}));
    let old: ModelSelection = serde_json::from_value(serde_json::json!({"provider": "kiro", "model": "x"})).unwrap();
    assert_eq!(old.provider, "kiro");
}

#[test]
fn command_payloads_match_contracts() {
    let send = commands::message_dispatch("t1", "halo", None);
    assert_eq!(send["dispatchMode"], serde_json::json!({"type": "start_immediately"}));
    assert_eq!(send["attachments"], serde_json::json!([]));
    let queued = commands::message_dispatch("t1", "halo", Some("run1"));
    assert_eq!(queued["dispatchMode"]["type"], "queue_after_active");

    let respond = commands::runtime_request_respond("t1", "r1", "accept");
    assert_eq!(respond["decision"], "accept");
    assert!(respond.get("response").is_none());

    let rollback = commands::checkpoint_rollback("t1", "s1", "c0");
    assert_eq!(rollback["restoreFiles"], true);

    let launch = commands::launch_thread(
        "p1",
        "Task",
        &ModelSelection::new("kiro", "default"),
        "approval-required",
        "default",
        commands::worktree_strategy("main", "eggspire/task-1"),
        "kerjakan",
    );
    assert_eq!(launch["workspaceStrategy"]["type"], "worktree");
    assert_eq!(launch["modelSelection"]["instanceId"], "kiro");
    assert_eq!(launch["initialMessage"]["text"], "kerjakan");
}
