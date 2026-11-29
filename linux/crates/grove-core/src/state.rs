//! The saved workspace. The JSON shape is Swift's synthesized Codable for
//! `SavedWorkspace` (Sources/Grove/WorkspaceState.swift), so a file written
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
        PaneRecord {
            id: Id::new(),
            title: "Shell".into(),
            command: None,
            environment: BTreeMap::new(),
        }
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
        TabRecord {
            id: Id::new(),
            name: "Terminal".into(),
            vertical: true,
            panes,
            layout: None,
            script_id: None,
        }
    }

    /// The default tab: one fresh pane.
    pub fn default_tab() -> TabRecord {
        TabRecord::new(vec![PaneRecord::new()])
    }
}

/// Split layout tree: `{"pane":{"_0":"UUID"}}` or `{"split":{"vertical":…,"first":…,"second":…}}`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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
}

impl SavedWorkspace {
    /// An empty workspace, written with the same schema version as Swift's default.
    pub fn new() -> SavedWorkspace {
        SavedWorkspace {
            schema_version: Some(1),
            ..Default::default()
        }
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
        check(
            self.schema_version.is_none() || self.schema_version == Some(1),
            "This workspace was saved by a newer Grove version.",
        )?;
        check(
            self.roots.iter().all(|root| absolute(root)) && self.tabs.keys().all(|path| absolute(path)),
            "Workspace paths must be absolute directories.",
        )?;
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
                    check(
                        leaves.len() == tab.panes.len() && leaf_set == panes,
                        "Terminal layout does not match its panes.",
                    )?;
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
                    "Grove could not read its saved workspace at {} ({error}). Move that file aside, then start Grove again. A copy of the unreadable data is kept at {}.",
                    self.path.display(),
                    self.unreadable_path().display()
                ))
            }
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
