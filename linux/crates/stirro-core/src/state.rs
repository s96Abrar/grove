//! The saved workspace. The JSON shape is Swift's synthesized Codable for
//! `SavedWorkspace` (Sources/Stirro/WorkspaceState.swift), so a file written
//! here is one the Mac app decodes, and the shared fixtures prove it. Startup
//! commands and environments are never persisted.
use crate::paths::write_private;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

/// A UUID written in upper case, as Swift writes `UUID`, and read case-insensitively.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub Uuid);

impl Id {
    pub fn new() -> Id {
        Id(Uuid::new_v4())
    }

    pub fn upper(&self) -> String {
        self.0.hyphenated().to_string().to_uppercase()
    }

    /// Reads an id in either case (from an action target or the command line).
    pub fn parse(text: &str) -> Option<Id> {
        Uuid::parse_str(text).ok().map(Id)
    }
}

impl Default for Id {
    fn default() -> Self {
        Id::new()
    }
}

impl Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.upper())
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Uuid::parse_str(&text).map(Id).map_err(serde::de::Error::custom)
    }
}

/// One terminal. `command` and `environment` are runtime-only (never saved).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PaneRecord {
    pub id: Id,
    pub title: String,
    #[serde(skip)]
    pub command: Option<String>,
    #[serde(skip)]
    pub environment: BTreeMap<String, String>,
}

impl PaneRecord {
    pub fn new() -> PaneRecord {
        PaneRecord { id: Id::new(), title: "Shell".into(), command: None, environment: BTreeMap::new() }
    }
}

impl Default for PaneRecord {
    fn default() -> Self {
        PaneRecord::new()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TabRecord {
    pub id: Id,
    pub name: String,
    pub vertical: bool,
    pub panes: Vec<PaneRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<SplitNode>,
    #[serde(rename = "scriptID", default, skip_serializing_if = "Option::is_none")]
    pub script_id: Option<Id>,
}

impl TabRecord {
    /// A tab named "Terminal" holding `panes`.
    pub fn new(panes: Vec<PaneRecord>) -> TabRecord {
        TabRecord { id: Id::new(), name: "Terminal".into(), vertical: true, panes, layout: None, script_id: None }
    }

    /// The default tab: one fresh pane.
    pub fn default_tab() -> TabRecord {
        TabRecord::new(vec![PaneRecord::new()])
    }

    /// A tab named `name` with one pane titled `name` that runs `command` once (TabRecord(name:panes:) in addTab).
    pub fn named(name: &str, command: Option<String>, script_id: Option<Id>) -> TabRecord {
        let mut pane = PaneRecord::new();
        pane.title = name.to_string();
        pane.command = command;
        TabRecord { id: Id::new(), name: name.to_string(), vertical: true, panes: vec![pane], layout: None, script_id }
    }

    /// The saved layout, or the panes chained along `vertical` when none is saved (TabRecord.effectiveLayout).
    pub fn effective_layout(&self) -> Option<SplitNode> {
        if let Some(layout) = &self.layout {
            return Some(layout.clone());
        }
        let first = self.panes.first()?;
        Some(self.panes.iter().skip(1).fold(SplitNode::Pane { id: first.id }, |node, pane| SplitNode::Split {
            vertical: self.vertical,
            first: Box::new(node),
            second: Box::new(SplitNode::Pane { id: pane.id }),
        }))
    }

    /// This tab without `id`, or None when it is the last pane or not in the tab (TabRecord.removingPane).
    pub fn removing_pane(&self, id: Id) -> Option<TabRecord> {
        if self.panes.len() <= 1 || !self.panes.iter().any(|pane| pane.id == id) {
            return None;
        }
        let mut result = self.clone();
        result.panes.retain(|pane| pane.id != id);
        result.layout = self.layout.as_ref().and_then(|layout| layout.removing(id));
        Some(result)
    }
}

impl SplitNode {
    /// The layout without `target`; a split that loses one side becomes the other side (SplitNode.removing).
    pub fn removing(&self, target: Id) -> Option<SplitNode> {
        match self {
            SplitNode::Pane { id } => (*id != target).then(|| self.clone()),
            SplitNode::Split { vertical, first, second } => match (first.removing(target), second.removing(target)) {
                (Some(left), Some(right)) => Some(SplitNode::Split { vertical: *vertical, first: Box::new(left), second: Box::new(right) }),
                (left, right) => left.or(right),
            },
        }
    }

    /// The layout with `new_id` beside `target`: `vertical` puts it to the right, otherwise below (SplitNode.inserting).
    pub fn inserting(&self, new_id: Id, target: Id, vertical: bool) -> SplitNode {
        match self {
            SplitNode::Pane { id } if *id == target => {
                SplitNode::Split { vertical, first: Box::new(self.clone()), second: Box::new(SplitNode::Pane { id: new_id }) }
            }
            SplitNode::Pane { .. } => self.clone(),
            SplitNode::Split { vertical: axis, first, second } => SplitNode::Split {
                vertical: *axis,
                first: Box::new(first.inserting(new_id, target, vertical)),
                second: Box::new(second.inserting(new_id, target, vertical)),
            },
        }
    }

    /// Pane ids from left to right (or top to bottom).
    pub fn leaves(&self) -> Vec<Id> {
        match self {
            SplitNode::Pane { id } => vec![*id],
            SplitNode::Split { first, second, .. } => {
                let mut leaves = first.leaves();
                leaves.extend(second.leaves());
                leaves
            }
        }
    }
}

/// Split layout tree: `{"pane":{"_0":"UUID"}}` or `{"split":{"vertical":…,"first":…,"second":…}}`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SplitNode {
    Pane {
        #[serde(rename = "_0")]
        id: Id,
    },
    Split {
        vertical: bool,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScriptRecord {
    pub id: Id,
    pub name: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default = "default_tint")]
    pub tint: String,
    #[serde(default = "default_kind")]
    pub kind: String,
}

impl ScriptRecord {
    /// A script with the Swift defaults: play icon, green, custom kind, for every repository.
    pub fn new(name: &str, command: &str) -> ScriptRecord {
        ScriptRecord { id: Id::new(), name: name.into(), command: command.into(), root: None, icon: default_icon(), tint: default_tint(), kind: default_kind() }
    }

    /// Global scripts apply everywhere; repository scripts only to their root (ScriptRecord.applies).
    pub fn applies(&self, root: Option<&str>) -> bool {
        self.root.is_none() || self.root.as_deref() == root
    }
}

fn default_icon() -> String {
    "play.fill".into()
}

fn default_tint() -> String {
    "green".into()
}

fn default_kind() -> String {
    "custom".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SavedWorkspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tabs: Option<BTreeMap<String, Id>>,
    pub roots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed_roots: Option<BTreeSet<String>>,
    pub tabs: BTreeMap<String, Vec<TabRecord>>,
    pub pinned: BTreeSet<String>,
    pub archived: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<String>,
    pub scripts: Vec<ScriptRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted_alerts: Option<BTreeSet<String>>,
    /// Worktree paths in the order the user gave them, by root. A root without an entry is sorted automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_order: Option<BTreeMap<String, Vec<String>>>,
}

/// `items` with `item` moved to where `target` is: after it when moving down, before it when
/// moving up. None when nothing would change (WorkspaceState.moving).
pub fn moving(item: &str, target: &str, items: &[String]) -> Option<Vec<String>> {
    let from = items.iter().position(|candidate| candidate == item)?;
    let to = items.iter().position(|candidate| candidate == target)?;
    if from == to {
        return None;
    }
    let mut result = items.to_vec();
    let moved = result.remove(from);
    result.insert(to, moved);
    Some(result)
}

impl SavedWorkspace {
    /// An empty workspace, written with the same schema version as Swift's default.
    pub fn new() -> SavedWorkspace {
        SavedWorkspace { schema_version: Some(1), ..Default::default() }
    }

    /// The checks of `SavedWorkspace.validate()`, with the same messages.
    pub fn validate(&self) -> Result<(), String> {
        fn check(ok: bool, message: &str) -> Result<(), String> {
            if ok {
                Ok(())
            } else {
                Err(message.to_string())
            }
        }
        fn absolute(path: &str) -> bool {
            path.starts_with('/') && !path.contains('\0')
        }
        fn unique<T: Ord>(items: impl Iterator<Item = T>) -> bool {
            let mut seen = BTreeSet::new();
            items.into_iter().all(|item| seen.insert(item))
        }
        check(self.schema_version.is_none() || self.schema_version == Some(1), "This workspace was saved by a newer Stirro version.")?;
        check(self.roots.iter().all(|root| absolute(root)) && self.tabs.keys().all(|path| absolute(path)), "Workspace paths must be absolute directories.")?;
        check(unique(self.roots.iter()), "Duplicate workspace roots.")?;
        let mut tab_ids = BTreeSet::new();
        let mut pane_ids = BTreeSet::new();
        for records in self.tabs.values() {
            check(records.len() <= 64, "Too many tabs in a workspace.")?;
            for tab in records {
                check(tab_ids.insert(tab.id), "Duplicate tab identity.")?;
                check(!tab.panes.is_empty() && tab.panes.len() <= 64, "A tab must contain between 1 and 64 panes.")?;
                for pane in &tab.panes {
                    check(pane_ids.insert(pane.id), "Duplicate terminal identity.")?;
                }
                if let Some(layout) = &tab.layout {
                    let mut leaves = Vec::new();
                    inspect(layout, 0, &mut leaves)?;
                    let panes: BTreeSet<Id> = tab.panes.iter().map(|pane| pane.id).collect();
                    let leaf_set: BTreeSet<Id> = leaves.iter().copied().collect();
                    check(leaves.len() == tab.panes.len() && leaf_set == panes, "Terminal layout does not match its panes.")?;
                }
            }
        }
        check(unique(self.scripts.iter().map(|script| script.id)), "Duplicate script identity.")
    }
}

fn inspect(node: &SplitNode, depth: usize, leaves: &mut Vec<Id>) -> Result<(), String> {
    if depth > 32 {
        return Err("Terminal layout is too deeply nested.".into());
    }
    match node {
        SplitNode::Pane { id } => leaves.push(*id),
        SplitNode::Split { first, second, .. } => {
            inspect(first, depth + 1, leaves)?;
            inspect(second, depth + 1, leaves)?;
        }
    }
    Ok(())
}

/// Why saved bytes were rejected: not JSON (a decode error) or not valid (a validation error).
#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    Json(String),
    Invalid(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Json(message) | DecodeError::Invalid(message) => formatter.write_str(message),
        }
    }
}

/// Decodes and validates a saved workspace (WorkspacePersistence.decode).
pub fn decode(bytes: &[u8]) -> Result<SavedWorkspace, DecodeError> {
    let state: SavedWorkspace = serde_json::from_slice(bytes).map_err(|error| DecodeError::Json(error.to_string()))?;
    state.validate().map_err(DecodeError::Invalid)?;
    Ok(state)
}

/// Validates and encodes a workspace as JSON.
pub fn encode(state: &SavedWorkspace) -> Result<Vec<u8>, String> {
    state.validate()?;
    serde_json::to_vec_pretty(state).map_err(|error| error.to_string())
}

/// The workspace file, its backup (the last readable version) and the
/// unreadable copy kept when the file cannot be decoded (WorkspacePersistence).
#[derive(Clone, Debug)]
pub struct Store {
    pub path: PathBuf,
}

impl Store {
    pub fn new(path: PathBuf) -> Store {
        Store { path }
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(suffix);
        self.path.with_file_name(name)
    }

    pub fn backup_path(&self) -> PathBuf {
        self.sibling(".backup")
    }

    pub fn unreadable_path(&self) -> PathBuf {
        self.sibling(".unreadable")
    }

    /// `Ok(None)` when nothing is saved yet. `Ok(Some((state, true)))` when the file was unreadable and the backup was used.
    pub fn load(&self) -> Result<Option<(SavedWorkspace, bool)>, String> {
        let data = match fs::read(&self.path) {
            Ok(data) => data,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Could not read the saved workspace at {}: {error}", self.path.display())),
        };
        match decode(&data) {
            Ok(state) => Ok(Some((state, false))),
            Err(error) => {
                // Keep the damaged bytes for recovery; never overwrite them.
                let _ = write_private(&self.unreadable_path(), &data);
                if let Some(state) = fs::read(self.backup_path()).ok().and_then(|backup| decode(&backup).ok()) {
                    return Ok(Some((state, true)));
                }
                Err(format!(
                    "Stirro could not read its saved workspace at {} ({error}). Move that file aside, then start Stirro again. A copy of the unreadable data is kept at {}.",
                    self.path.display(),
                    self.unreadable_path().display()
                ))
            }
        }
    }

    /// A user-chosen reset (WorkspacePersistence.reset): deletes the file and its backup, and the
    /// recovery copy of earlier unreadable data only when asked.
    pub fn reset(&self, delete_recovery_copy: bool) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.backup_path());
        if delete_recovery_copy {
            let _ = fs::remove_file(self.unreadable_path());
        }
    }

    /// Writes the workspace. The previous file becomes the backup when it was readable.
    pub fn save(&self, state: &SavedWorkspace) -> Result<(), String> {
        let data = encode(state)?;
        if let Ok(previous) = fs::read(&self.path) {
            if decode(&previous).is_ok() {
                write_private(&self.backup_path(), &previous)?;
            }
        }
        write_private(&self.path, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_upper_case_and_read_either_case() {
        let id = Id(Uuid::parse_str("7b3e0c2a-5f1d-4c8e-9a11-2d6f0b9e4a10").expect("uuid"));
        assert_eq!(id.upper(), "7B3E0C2A-5F1D-4C8E-9A11-2D6F0B9E4A10");
        let decoded: Id = serde_json::from_str("\"7b3e0c2a-5f1d-4c8e-9a11-2d6f0b9e4a10\"").expect("lower case");
        assert_eq!(decoded, id);
    }
}
