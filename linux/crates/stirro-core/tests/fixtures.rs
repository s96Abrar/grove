//! Runs the shared JSON fixtures in Checks/fixtures against the Rust core.
//! The same files are checked by SharedFixtureCheck.swift (Linux and macOS)
//! and by Tests/StirroTests/SharedFixtureTests.swift (macOS).
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use stirro_core::agent_prompt::{awaits_input, is_working, normalize, AgentActivity, ROWS_TO_SCAN};
use stirro_core::attention::{badge, newly_waiting, AttentionKind};
use stirro_core::git::branch_name_problem;
use stirro_core::poll::PollBackoff;
use stirro_core::state::Store;
use stirro_core::state::{decode, encode, DecodeError, Id, PaneRecord, TabRecord};
use stirro_core::status::{failure_title, parse, rollup, PaneSample, TerminalState, WorktreeStatus};
use stirro_core::tmux::Backend;
use stirro_core::tmux::{environment, wrapper};
use stirro_core::workspace::Workspace;

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Checks/fixtures").join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).expect("fixture is JSON")
}

fn cases(value: &Value) -> Vec<Value> {
    value["cases"].as_array().or(value.as_array()).expect("cases array").clone()
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().map(|items| items.iter().map(|item| item.as_str().expect("string").to_string()).collect()).unwrap_or_default()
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
        "finished" => WorktreeStatus::Finished,
        other => panic!("unknown status name {other}"),
    }
}

fn scratch_workspace(tag: &str) -> Workspace {
    // Never saved: the fixture only sets fields directly and reads the computed order and status.
    let path = std::env::temp_dir().join(format!("stirro-fixture-{tag}-{}", std::process::id())).join("workspace.json");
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
    for case in fixture["working"].as_array().expect("working") {
        assert_eq!(is_working(&strings(&case["rows"])), case["expect"].as_bool().expect("expect"), "{}", case["name"]);
    }
    for case in fixture["activity"].as_array().expect("activity") {
        let mut activity = AgentActivity::default();
        for sample in case["samples"].as_array().expect("samples") {
            let flag = |key: &str| sample[key].as_bool().expect("flag");
            let at = sample["at"].as_u64().expect("at");
            assert_eq!(activity.update(at, flag("working"), flag("awaiting"), flag("viewed")), flag("expect"), "{} at {at}", case["name"]);
        }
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
        assert_eq!(badge(&set(&case["waiting"]), &set(&case["muted"])), case["expect"].as_str().map(str::to_string), "{}", case["name"]);
    }
    for (kind, case) in AttentionKind::ALL.iter().zip(fixture["messages"].as_array().expect("messages")) {
        let (title, body) = kind.message(case["branch"].as_str().expect("branch"), case["repository"].as_str().expect("repository"));
        assert_eq!((Some(title.as_str()), Some(body.as_str())), (case["title"].as_str(), case["body"].as_str()));
    }
}

#[test]
fn quiet_worktrees_are_checked_later_each_time() {
    let fixture = fixture("poll-backoff");
    let base = fixture["base"].as_u64().expect("base");
    for case in cases(&fixture) {
        let paths = strings(&case["paths"]);
        let mut backoff = PollBackoff::default();
        for step in case["steps"].as_array().expect("steps") {
            let (now, active) = (step["at"].as_u64().expect("at"), set(&step["active"]));
            let due = backoff.due(&paths, &active, now, base);
            assert_eq!(due, strings(&step["due"]), "{} at {now}", case["name"]);
            for path in due {
                backoff.record(&path, active.contains(&path), now, base);
            }
        }
    }
}

#[test]
fn new_files_become_diff_sections() {
    for case in fixture("diff")["newFiles"].as_array().expect("newFiles") {
        let text = |key: &str| case[key].as_str().expect("text");
        let (section, lines) = stirro_core::diff::new_file_section(text("path"), text("mode"), text("content").as_bytes());
        assert_eq!((section.as_str(), Some(lines as u64)), (text("expect"), case["lines"].as_u64()), "{}", case["name"]);
        let parsed = stirro_core::diff::parse(&section);
        assert_eq!((parsed[0].path.as_str(), parsed[0].new_file, parsed[0].additions), (text("path"), true, lines), "{}", case["name"]);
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
                for tab in value["tabs"].as_object().into_iter().flat_map(|tabs| tabs.values()).flat_map(|tabs| tabs.as_array().cloned().unwrap_or_default()) {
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
    for case in fixture["scroll"].as_array().expect("scroll") {
        let args = stirro_core::tmux::scroll_args(case["session"].as_str().expect("session"), case["lines"].as_i64().expect("lines") as i32);
        assert_eq!(args, strings(&case["expect"]), "{}", case["name"]);
    }
    for case in fixture["noServer"].as_array().expect("noServer") {
        let output = case["output"].as_str().expect("output");
        assert_eq!(stirro_core::tmux::says_no_server(output), case["expect"].as_bool().expect("expect"), "{output}");
    }
    let unscroll = &fixture["unscroll"];
    assert_eq!(stirro_core::tmux::unscroll_args(unscroll["session"].as_str().expect("session")), strings(&unscroll["expect"]));
}

#[test]
fn status_parse_and_rank_match_the_swift_states() {
    for case in fixture("status")["parse"].as_array().expect("parse") {
        let state = case["state"].as_str().expect("state");
        assert_eq!(parse(state), status_named(case["status"].as_str().expect("status")), "{state}");
        assert_eq!(parse(state).sort_rank() as u64, case["rank"].as_u64().expect("rank"), "{state}");
        assert_eq!(failure_title(state).as_deref(), case["failureTitle"].as_str(), "failure title {state}");
    }
    // Typed states map back to the Mac strings they stand for.
    for state in ["Starting", "Shell", "Ended", "Program active", "Awaiting input", "Exited 0", "Exited 1", "Exited signal", "Launch failed: x"] {
        assert_eq!(TerminalState::from_mac_state(state).as_mac_state(), state);
    }
    assert_eq!(TerminalState::from_wait_status(0), TerminalState::Exited(Some(0)));
    assert_eq!(TerminalState::from_wait_status(256), TerminalState::Exited(Some(1)));
    assert_eq!(TerminalState::from_wait_status(9), TerminalState::Exited(None));
}

fn sample_for_state(state: Option<&str>, prompt: bool) -> PaneSample {
    PaneSample { state: state.map(TerminalState::from_mac_state), prompt_on_screen: prompt, ..Default::default() }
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
fn the_screen_adds_to_a_live_terminals_state() {
    for case in fixture("status")["samples"].as_array().expect("samples") {
        let flag = |key: &str| case[key].as_bool().expect("flag");
        let mut sample = sample_for_state(case["state"].as_str(), flag("prompt"));
        (sample.working, sample.finished) = (flag("working"), flag("finished"));
        assert_eq!(rollup(&[sample]), status_named(case["expect"].as_str().expect("expect")), "{}", case["name"]);
    }
    assert_eq!(WorktreeStatus::Finished.sort_rank(), WorktreeStatus::Completed.sort_rank());
}

#[test]
fn triage_commits_after_two_samples_and_orders_by_urgency() {
    for case in fixture("status")["triage"]["cases"].as_array().expect("triage") {
        let root = "/repo".to_string();
        let mut workspace = scratch_workspace("triage");
        workspace.triage_sort = case["triageSort"].as_bool().unwrap_or(true);
        workspace.saved.roots = vec![root.clone()];
        workspace.saved.pinned = set(&case["pinned"]);
        if case["manual"].is_array() {
            workspace.saved.worktree_order = Some(BTreeMap::from([(root.clone(), strings(&case["manual"]))]));
        }
        let mut panes: BTreeMap<String, Id> = BTreeMap::new();
        let mut trees = Vec::new();
        for tree in case["trees"].as_array().expect("trees") {
            let path = tree["path"].as_str().expect("path").to_string();
            let pane = PaneRecord::new();
            panes.insert(path.clone(), pane.id);
            workspace.saved.tabs.insert(path.clone(), vec![TabRecord::new(vec![pane])]);
            trees.push(stirro_core::git::Worktree { path, branch: tree["branch"].as_str().expect("branch").to_string() });
        }
        workspace.trees.insert(root.clone(), trees);
        for snapshot in case["snapshots"].as_array().expect("snapshots") {
            let states: BTreeMap<Id, String> =
                snapshot.as_object().expect("snapshot").iter().map(|(path, state)| (panes[path], state.as_str().expect("state").to_string())).collect();
            let sample = |id: Id| sample_for_state(states.get(&id).map(String::as_str), false);
            workspace.record_status_snapshot(&sample);
        }
        let name = case["name"].as_str().expect("name");
        for (path, expected) in case["stable"].as_object().expect("stable") {
            assert_eq!(workspace.stable_status(path), status_named(expected.as_str().expect("status")), "{name}: {path}");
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
            trees.push(stirro_core::git::Worktree { path, branch: tree["branch"].as_str().expect("branch").to_string() });
        }
        workspace.trees.insert(root.clone(), trees.clone());
        let selected = case["selected"].as_str();
        workspace.selected = selected.and_then(|path| trees.iter().find(|tree| tree.path == path).cloned());
        let sample = |id: Id| sample_for_state(states.get(&id).map(String::as_str), false);
        let next = workspace.next_attention(&sample).map(|tree| tree.path);
        assert_eq!(next.as_deref(), case["expect"].as_str(), "{}", case["name"]);
    }
}

// ---- Phase 2 fixtures ----

/// Parses the fixture notation for layouts: `lr(a,b)`, `tb(a,b)` or a pane name.
fn layout(text: &str, ids: &BTreeMap<String, Id>) -> stirro_core::state::SplitNode {
    use stirro_core::state::SplitNode;
    fn node(text: &str, ids: &BTreeMap<String, Id>) -> (SplitNode, usize) {
        if let Some(axis) = ["lr(", "tb("].iter().find(|prefix| text.starts_with(**prefix)) {
            let (first, used) = node(&text[3..], ids);
            let (second, used_second) = node(&text[3 + used + 1..], ids);
            let consumed = 3 + used + 1 + used_second + 1;
            return (SplitNode::Split { vertical: *axis == "lr(", first: Box::new(first), second: Box::new(second) }, consumed);
        }
        let end = text.find([',', ')']).unwrap_or(text.len());
        (SplitNode::Pane { id: ids[&text[..end]] }, end)
    }
    node(text, ids).0
}

fn describe(node: &stirro_core::state::SplitNode, ids: &BTreeMap<String, Id>) -> String {
    use stirro_core::state::SplitNode;
    match node {
        SplitNode::Pane { id } => ids.iter().find(|(_, value)| *value == id).map(|(name, _)| name.clone()).unwrap_or_else(|| id.upper()),
        SplitNode::Split { vertical, first, second } => format!("{}({},{})", if *vertical { "lr" } else { "tb" }, describe(first, ids), describe(second, ids)),
    }
}

fn pane_with(id: Id) -> PaneRecord {
    let mut pane = PaneRecord::new();
    pane.id = id;
    pane
}

#[test]
fn split_layouts_match_the_swift_layouts() {
    let fixture = fixture("splits");
    let ids: BTreeMap<String, Id> =
        fixture["ids"].as_object().expect("ids").iter().map(|(name, id)| (name.clone(), serde_json::from_value(id.clone()).expect("uuid"))).collect();
    let tab = |case: &Value| {
        let panes = strings(&case["panes"]).iter().map(|name| pane_with(ids[name])).collect();
        let mut tab = TabRecord::new(panes);
        tab.vertical = case["vertical"].as_bool().unwrap_or(true);
        tab.layout = case["layout"].as_str().map(|text| layout(text, &ids));
        tab
    };
    for case in fixture["effective"].as_array().expect("effective") {
        let actual = tab(case).effective_layout().map(|node| describe(&node, &ids));
        assert_eq!(actual.as_deref(), case["expect"].as_str(), "{}", case["name"]);
    }
    for case in fixture["insert"].as_array().expect("insert") {
        let node = layout(case["layout"].as_str().expect("layout"), &ids);
        let inserted = node.inserting(
            ids[case["new"].as_str().expect("new")],
            ids[case["target"].as_str().expect("target")],
            case["vertical"].as_bool().expect("vertical"),
        );
        assert_eq!(describe(&inserted, &ids), case["expect"].as_str().expect("expect"), "{}", case["name"]);
    }
    for case in fixture["remove"].as_array().expect("remove") {
        let node = layout(case["layout"].as_str().expect("layout"), &ids);
        let removed = node.removing(ids[case["target"].as_str().expect("target")]).map(|node| describe(&node, &ids));
        assert_eq!(removed.as_deref(), case["expect"].as_str(), "{}", case["name"]);
    }
    for case in fixture["removingPane"].as_array().expect("removingPane") {
        let target = ids.get(case["target"].as_str().expect("target")).copied().unwrap_or_default();
        let result = tab(case).removing_pane(target);
        match case["expect"].as_object() {
            None => assert!(result.is_none(), "{}", case["name"]),
            Some(expected) => {
                let result = result.unwrap_or_else(|| panic!("{}: expected a tab", case["name"]));
                let panes: Vec<String> = result.panes.iter().map(|pane| describe(&stirro_core::state::SplitNode::Pane { id: pane.id }, &ids)).collect();
                assert_eq!(panes, strings(&expected["panes"]), "{}", case["name"]);
                assert_eq!(result.layout.map(|node| describe(&node, &ids)).as_deref(), expected["layout"].as_str(), "{}", case["name"]);
            }
        }
    }
}

#[test]
fn scripts_match_the_swift_selection_launch_and_import() {
    use stirro_core::scripts;
    use stirro_core::state::ScriptRecord;
    let fixture = fixture("scripts");
    for case in fixture["launch"].as_array().expect("launch") {
        assert_eq!(scripts::launch_command("/bin/zsh", case["command"].as_str().expect("command")), case["expect"].as_str().expect("expect"));
    }
    let saved: Vec<ScriptRecord> = serde_json::from_value(fixture["scripts"].clone()).expect("scripts");
    let names = |list: Vec<ScriptRecord>| list.into_iter().map(|script| script.name).collect::<Vec<_>>();
    for case in fixture["selection"].as_array().expect("selection") {
        let root = case["root"].as_str();
        let name = case["name"].as_str().expect("name");
        assert_eq!(names(scripts::available(&saved, root)), strings(&case["available"]), "{name}");
        assert_eq!(scripts::primary(&saved, root).map(|script| script.name).as_deref(), case["primary"].as_str(), "{name}");
        if let (Some(root), false) = (root, case["setup"].is_null()) {
            assert_eq!(names(scripts::setup(&saved, root)), strings(&case["setup"]), "{name}");
        }
    }
    let base = std::env::temp_dir().join(format!("stirro-fixture-scripts-{}", std::process::id()));
    for (index, case) in fixture["configuration"].as_array().expect("configuration").iter().enumerate() {
        let name = case["name"].as_str().expect("name");
        let root = base.join(index.to_string());
        std::fs::create_dir_all(&root).expect("root");
        let file = root.join("stirro.json");
        if case["symlink"].as_bool() == Some(true) {
            std::fs::write(root.join("real.json"), "{\"version\":1,\"scripts\":[]}").expect("target");
            std::os::unix::fs::symlink(root.join("real.json"), &file).expect("symlink");
        } else if case["oversize"].as_bool() == Some(true) {
            std::fs::write(&file, vec![b' '; 1_048_577]).expect("big file");
        } else {
            std::fs::write(&file, case["content"].as_str().expect("content")).expect("write");
        }
        let root_text = root.to_string_lossy().into_owned();
        let result = scripts::load_configuration(&root_text);
        match case["expect"].as_str().expect("expect") {
            "ok" => {
                let loaded = result.unwrap_or_else(|error| panic!("{name}: {error}"));
                assert!(loaded.iter().all(|script| script.root.as_deref() == Some(root_text.as_str())), "{name}: root is the repository");
                for (script, expected) in loaded.iter().zip(case["scripts"].as_array().expect("scripts")) {
                    assert_eq!(script.name, expected["name"].as_str().expect("name"), "{name}");
                    assert_eq!(script.kind, expected["kind"].as_str().expect("kind"), "{name}");
                    assert_eq!(script.icon, expected["icon"].as_str().expect("icon"), "{name}");
                    assert_eq!(script.tint, expected["tint"].as_str().expect("tint"), "{name}");
                }
            }
            "error" => assert_eq!(result.err().as_deref(), case["message"].as_str(), "{name}"),
            _ => assert!(result.is_err_and(|message| message.starts_with("stirro.json is not valid")), "{name}: a decode error"),
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn diffs_parse_like_the_swift_parser() {
    use stirro_core::diff::{parse, split_rows, DiffLine, LineKind};
    let fixture = fixture("diff");
    let line_json = |line: &DiffLine| serde_json::json!([line.kind.name(), line.old_number, line.new_number, line.text]);
    for case in cases(&fixture) {
        let name = case["name"].as_str().expect("name");
        let files: Vec<Value> = parse(case["raw"].as_str().expect("raw"))
            .iter()
            .map(|file| {
                serde_json::json!({
                    "path": file.path, "oldPath": file.old_path, "binary": file.binary, "newFile": file.new_file,
                    "deletedFile": file.deleted_file, "renamed": file.renamed, "additions": file.additions,
                    "deletions": file.deletions, "metadata": file.metadata,
                    "hunks": file.hunks.iter().map(|hunk| serde_json::json!({"header": hunk.header, "lines": hunk.lines.iter().map(line_json).collect::<Vec<_>>()})).collect::<Vec<_>>(),
                })
            })
            .collect();
        assert_eq!(Value::Array(files), case["files"], "{name}");
    }
    for case in fixture["splitRows"].as_array().expect("splitRows") {
        let lines: Vec<DiffLine> = case["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .enumerate()
            .map(|(id, line)| DiffLine {
                id,
                kind: match line[0].as_str().expect("kind") {
                    "context" => LineKind::Context,
                    "addition" => LineKind::Addition,
                    "deletion" => LineKind::Deletion,
                    "hunkHeader" => LineKind::HunkHeader,
                    _ => LineKind::Meta,
                },
                old_number: line[1].as_u64().map(|n| n as usize),
                new_number: line[2].as_u64().map(|n| n as usize),
                text: line[3].as_str().expect("text").to_string(),
            })
            .collect();
        let rows: Vec<Value> = split_rows(&lines)
            .iter()
            .map(|row| serde_json::json!([row.left.as_ref().map(|l| l.text.clone()), row.right.as_ref().map(|l| l.text.clone())]))
            .collect();
        assert_eq!(Value::Array(rows), case["rows"], "{}", case["name"]);
    }
}

#[test]
fn file_status_markers_match_the_swift_markers() {
    use stirro_core::files::{marker, parse_status};
    let fixture = fixture("file-status");
    for case in fixture["parse"].as_array().expect("parse") {
        let expected: BTreeMap<String, String> = serde_json::from_value(case["expect"].clone()).expect("map");
        assert_eq!(parse_status(case["output"].as_str().expect("output")), expected, "{}", case["name"]);
    }
    for case in fixture["markers"].as_array().expect("markers") {
        let (symbol, description) = marker(case["code"].as_str().expect("code"));
        assert_eq!((symbol, description), (case["symbol"].as_str().expect("symbol"), case["description"].as_str().expect("description")), "{}", case["code"]);
    }
}

#[test]
fn pull_request_badges_match_the_swift_summary() {
    use std::time::{Duration, Instant};
    use stirro_core::pull_request::{due, is_no_pull_request, parse, Checks, State};
    let fixture = fixture("pull-requests");
    for case in fixture["parse"].as_array().expect("parse") {
        let name = case["name"].as_str().expect("name");
        let parsed = parse(case["json"].as_str().expect("json").as_bytes());
        let expected = &case["expect"];
        if expected.is_null() {
            assert!(parsed.is_none(), "{name}");
            continue;
        }
        let summary = parsed.unwrap_or_else(|| panic!("{name}: expected a summary"));
        let state = match summary.state {
            State::Open => "OPEN",
            State::Merged => "MERGED",
            State::Closed => "CLOSED",
        };
        let checks = match summary.checks {
            Checks::None => "none",
            Checks::Pending => "pending",
            Checks::Passing => "passing",
            Checks::Failing => "failing",
        };
        let actual = serde_json::json!({
            "number": summary.number, "state": state, "isDraft": summary.is_draft, "checks": checks,
            "reviewDecision": summary.review_decision, "mergeable": summary.mergeable, "url": summary.url,
            "needsAttention": summary.needs_attention(), "summary": summary.summary(),
        });
        assert_eq!(&actual, expected, "{name}");
    }
    for case in fixture["noPullRequest"].as_array().expect("noPullRequest") {
        assert_eq!(is_no_pull_request(case["output"].as_str().expect("output")), case["expect"].as_bool().expect("expect"));
    }
    let now = Instant::now() + Duration::from_secs(10_000);
    for case in fixture["due"].as_array().expect("due") {
        let worktrees: Vec<(String, String)> = case["worktrees"]
            .as_array()
            .expect("worktrees")
            .iter()
            .map(|pair| (pair[0].as_str().expect("path").into(), pair[1].as_str().expect("branch").into()))
            .collect();
        let checked: BTreeMap<String, Instant> = case["checkedSecondsAgo"]
            .as_object()
            .expect("checked")
            .iter()
            .map(|(path, seconds)| (path.clone(), now - Duration::from_secs(seconds.as_u64().expect("seconds"))))
            .collect();
        let interval = Duration::from_secs(case["interval"].as_u64().expect("interval"));
        let actual = due(&worktrees, &checked, now, interval, case["limit"].as_u64().expect("limit") as usize);
        assert_eq!(actual, strings(&case["expect"]), "{}", case["name"]);
    }
}

#[test]
fn palette_matching_and_clone_urls_match_the_swift_rules() {
    for case in cases(&fixture("palette")) {
        let (query, name) = (case["query"].as_str().expect("query"), case["name"].as_str().expect("name"));
        assert_eq!(stirro_core::palette::matches(query, name), case["expect"].as_bool().expect("expect"), "{query:?} in {name:?}");
    }
    for case in cases(&fixture("clone-urls")) {
        assert_eq!(stirro_core::git::clone_url_problem(case["url"].as_str().expect("url")).as_deref(), case["problem"].as_str(), "{}", case["url"]);
    }
}

#[test]
fn the_scan_window_matches_the_swift_window() {
    for case in fixture("agent-prompt")["scanWindow"].as_array().expect("scanWindow") {
        let rows = strings(&case["rows"]);
        assert_eq!(stirro_core::rows::scan_window(&rows, ROWS_TO_SCAN), strings(&case["expect"]), "{}", case["name"]);
    }
}
