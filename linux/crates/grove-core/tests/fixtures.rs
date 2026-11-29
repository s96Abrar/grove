//! Runs the shared JSON fixtures in Checks/fixtures against the Rust core.
//! The same files are checked by SharedFixtureCheck.swift (Linux and macOS)
//! and by Tests/GroveTests/SharedFixtureTests.swift (macOS).
use grove_core::agent_prompt::{awaits_input, normalize, ROWS_TO_SCAN};
use grove_core::attention::{badge, newly_waiting};
use grove_core::git::branch_name_problem;
use grove_core::state::Store;
use grove_core::state::{decode, encode, DecodeError, Id, PaneRecord, TabRecord};
use grove_core::status::{parse, rollup, PaneSample, TerminalState, WorktreeStatus};
use grove_core::tmux::Backend;
use grove_core::tmux::{environment, wrapper};
use grove_core::workspace::Workspace;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../Checks/fixtures")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).expect("fixture is JSON")
}

fn cases(value: &Value) -> Vec<Value> {
    value["cases"].as_array().or(value.as_array()).expect("cases array").clone()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| items.iter().map(|item| item.as_str().expect("string").to_string()).collect())
        .unwrap_or_default()
}

fn set(value: &Value) -> BTreeSet<String> {
    strings(value).into_iter().collect()
}

fn status_named(name: &str) -> WorktreeStatus {
    match name {
        "starting" => WorktreeStatus::Starting,
        "idle" => WorktreeStatus::Idle,
        "ended" => WorktreeStatus::Ended,
        "running" => WorktreeStatus::Running,
        "awaitingInput" => WorktreeStatus::AwaitingInput,
        "failed" => WorktreeStatus::Failed,
        "completed" => WorktreeStatus::Completed,
        other => panic!("unknown status name {other}"),
    }
}

fn scratch_workspace(tag: &str) -> Workspace {
    // Never saved: the fixture only sets fields directly and reads the computed order and status.
    let path = std::env::temp_dir()
        .join(format!("grove-fixture-{tag}-{}", std::process::id()))
        .join("workspace.json");
    Workspace::open(Store::new(path), Backend::Disabled)
}

#[test]
fn agent_prompt_matches_the_swift_cases() {
    let fixture = fixture("agent-prompt");
    assert_eq!(fixture["rowsToScan"].as_u64(), Some(ROWS_TO_SCAN as u64));
    for case in cases(&fixture) {
        let rows = strings(&case["rows"]);
        assert_eq!(awaits_input(&rows), case["expect"].as_bool().expect("expect"), "{}", case["name"]);
    }
    for case in fixture["normalize"].as_array().expect("normalize") {
        assert_eq!(normalize(case["input"].as_str().expect("input")), case["output"].as_str().expect("output"));
    }
}

#[test]
fn branch_names_match_the_swift_rules() {
    for case in cases(&fixture("branch-names")) {
        let expected = case["problem"].as_str().map(str::to_string);
        assert_eq!(branch_name_problem(case["branch"].as_str().expect("branch")), expected, "{}", case["name"]);
    }
}

#[test]
fn attention_alerts_match_the_swift_sets() {
    let fixture = fixture("attention-alerts");
    for case in fixture["newlyWaiting"].as_array().expect("newlyWaiting") {
        let actual = newly_waiting(&set(&case["previous"]), &set(&case["current"]), &set(&case["muted"]), case["focused"].as_str());
        assert_eq!(actual, strings(&case["expect"]), "{}", case["name"]);
    }
    for case in fixture["badge"].as_array().expect("badge") {
        assert_eq!(
            badge(&set(&case["waiting"]), &set(&case["muted"])),
            case["expect"].as_str().map(str::to_string),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn workspace_state_decodes_validates_and_round_trips() {
    for case in cases(&fixture("workspace-state")) {
        let name = case["name"].as_str().unwrap_or("raw").to_string();
        let bytes = match case["raw"].as_str() {
            Some(raw) => raw.as_bytes().to_vec(),
            None => serde_json::to_vec(&case["input"]).expect("input"),
        };
        let expectation = case["expect"].as_str().expect("expect");
        match decode(&bytes) {
            Ok(state) => {
                assert_eq!(expectation, "ok", "{name}: decoded");
                let panes: usize = state.tabs.values().flatten().map(|tab| tab.panes.len()).sum();
                assert_eq!(Some(panes as u64), case["panes"].as_u64(), "{name}: pane count");
                let encoded = encode(&state).expect("re-encode");
                let value: Value = serde_json::from_slice(&encoded).expect("encoded JSON");
                for tab in value["tabs"]
                    .as_object()
                    .into_iter()
                    .flat_map(|tabs| tabs.values())
                    .flat_map(|tabs| tabs.as_array().cloned().unwrap_or_default())
                {
                    for pane in tab["panes"].as_array().cloned().unwrap_or_default() {
                        let keys: BTreeSet<&str> = pane.as_object().expect("pane object").keys().map(String::as_str).collect();
                        assert_eq!(keys, BTreeSet::from(["id", "title"]), "{name}: only id and title are saved");
                    }
                }
                decode(&encoded).expect("round trip decodes");
            }
            Err(DecodeError::Invalid(message)) => {
                assert_eq!(expectation, "error", "{name}: {message}");
                assert_eq!(Some(message.as_str()), case["message"].as_str(), "{name}");
            }
            Err(DecodeError::Json(message)) => assert_eq!(expectation, "decodeError", "{name}: {message}"),
        }
    }
}

#[test]
fn tmux_environment_and_wrapper_match_the_mac() {
    let fixture = fixture("tmux");
    for case in fixture["environment"].as_array().expect("environment") {
        let input: BTreeMap<String, String> = serde_json::from_value(case["input"].clone()).expect("input map");
        let expected: BTreeMap<String, String> = serde_json::from_value(case["expect"].clone()).expect("expect map");
        assert_eq!(environment(&input), expected, "{}", case["name"]);
    }
    let wrapper_case = &fixture["wrapper"];
    let name = wrapper_case["name"].as_str().expect("name");
    let launch = strings(&wrapper_case["launch"]);
    let tmux = wrapper_case["tmux"].as_str().expect("tmux");
    let config = wrapper_case["config"].as_str().expect("config");
    let body = wrapper(name, wrapper_case["path"].as_str().expect("path"), &launch, Some(tmux), config)
        .replace(&format!("'{tmux}'"), "'{TMUX}'")
        .replace(&format!("'{config}'"), "'{CONFIG}'");
    assert_eq!(body, wrapper_case["expect"].as_str().expect("expect"));
}

#[test]
fn status_parse_and_rank_match_the_swift_states() {
    for case in fixture("status")["parse"].as_array().expect("parse") {
        let state = case["state"].as_str().expect("state");
        assert_eq!(parse(state), status_named(case["status"].as_str().expect("status")), "{state}");
        assert_eq!(parse(state).sort_rank() as u64, case["rank"].as_u64().expect("rank"), "{state}");
    }
    // Typed states map back to the Mac strings they stand for.
    for state in [
        "Starting",
        "Shell",
        "Ended",
        "Program active",
        "Awaiting input",
        "Exited 0",
        "Exited 1",
        "Exited signal",
        "Launch failed: x",
    ] {
        assert_eq!(TerminalState::from_mac_state(state).as_mac_state(), state);
    }
    assert_eq!(TerminalState::from_wait_status(0), TerminalState::Exited(Some(0)));
    assert_eq!(TerminalState::from_wait_status(256), TerminalState::Exited(Some(1)));
    assert_eq!(TerminalState::from_wait_status(9), TerminalState::Exited(None));
}

fn sample_for_state(state: Option<&str>, prompt: bool) -> PaneSample {
    PaneSample {
        state: state.map(TerminalState::from_mac_state),
        prompt_on_screen: prompt,
    }
}

#[test]
fn rollup_matches_the_swift_roll_up() {
    for case in fixture("status")["rollup"].as_array().expect("rollup") {
        let samples: Vec<PaneSample> = case["panes"]
            .as_array()
            .expect("panes")
            .iter()
            .map(|pane| match pane {
                Value::Null => sample_for_state(None, false),
                _ => sample_for_state(pane["state"].as_str(), pane["prompt"].as_bool().unwrap_or(false)),
            })
            .collect();
        assert_eq!(rollup(&samples), status_named(case["expect"].as_str().expect("expect")), "{}", case["name"]);
    }
}

#[test]
fn triage_commits_after_two_samples_and_orders_by_urgency() {
    for case in fixture("status")["triage"]["cases"].as_array().expect("triage") {
        let root = "/repo".to_string();
        let mut workspace = scratch_workspace("triage");
        workspace.triage_sort = case["triageSort"].as_bool().unwrap_or(true);
        workspace.saved.roots = vec![root.clone()];
        workspace.saved.pinned = set(&case["pinned"]);
        let mut panes: BTreeMap<String, Id> = BTreeMap::new();
        let mut trees = Vec::new();
        for tree in case["trees"].as_array().expect("trees") {
            let path = tree["path"].as_str().expect("path").to_string();
            let pane = PaneRecord::new();
            panes.insert(path.clone(), pane.id);
            workspace.saved.tabs.insert(path.clone(), vec![TabRecord::new(vec![pane])]);
            trees.push(grove_core::git::Worktree {
                path,
                branch: tree["branch"].as_str().expect("branch").to_string(),
            });
        }
        workspace.trees.insert(root.clone(), trees);
        for snapshot in case["snapshots"].as_array().expect("snapshots") {
            let states: BTreeMap<Id, String> = snapshot
                .as_object()
                .expect("snapshot")
                .iter()
                .map(|(path, state)| (panes[path], state.as_str().expect("state").to_string()))
                .collect();
            let sample = |id: Id| sample_for_state(states.get(&id).map(String::as_str), false);
            workspace.record_status_snapshot(&sample);
        }
        let name = case["name"].as_str().expect("name");
        for (path, expected) in case["stable"].as_object().expect("stable") {
            assert_eq!(
                workspace.stable_status(path),
                status_named(expected.as_str().expect("status")),
                "{name}: {path}"
            );
        }
        let order: Vec<String> = workspace.visible_trees(&root).into_iter().map(|tree| tree.path).collect();
        assert_eq!(order, strings(&case["order"]), "{name}");
    }
}

#[test]
fn jump_wraps_through_attention_in_sidebar_order() {
    for case in fixture("status")["jump"]["cases"].as_array().expect("jump") {
        let root = "/repo".to_string();
        let mut workspace = scratch_workspace("jump");
        workspace.triage_sort = case["triageSort"].as_bool().unwrap_or(false);
        workspace.saved.roots = vec![root.clone()];
        let mut states: BTreeMap<Id, String> = BTreeMap::new();
        let mut trees = Vec::new();
        for tree in case["trees"].as_array().expect("trees") {
            let path = tree["path"].as_str().expect("path").to_string();
            let pane = PaneRecord::new();
            states.insert(pane.id, tree["state"].as_str().expect("state").to_string());
            workspace.saved.tabs.insert(path.clone(), vec![TabRecord::new(vec![pane])]);
            trees.push(grove_core::git::Worktree {
                path,
                branch: tree["branch"].as_str().expect("branch").to_string(),
            });
        }
        workspace.trees.insert(root.clone(), trees.clone());
        let selected = case["selected"].as_str();
        workspace.selected = selected.and_then(|path| trees.iter().find(|tree| tree.path == path).cloned());
        let sample = |id: Id| sample_for_state(states.get(&id).map(String::as_str), false);
        let next = workspace.next_attention(&sample).map(|tree| tree.path);
        assert_eq!(next.as_deref(), case["expect"].as_str(), "{}", case["name"]);
    }
}
