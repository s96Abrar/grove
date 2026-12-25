//! Port of Sources/Stirro/ScriptPreset.swift and the pure parts of
//! Sources/Stirro/Scripts.swift: presets, which scripts apply where, the launch
//! command, and the reviewed `stirro.json` import. Nothing here runs a command.
use crate::state::{Id, ScriptRecord};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;

/// Script types, in the order the Mac picker shows them.
pub const KINDS: [&str; 7] = ["run", "setup", "test", "deploy", "lint", "format", "custom"];
/// Colour names a script can have (the Mac's `ScriptRecord.tints`).
pub const TINTS: [&str; 6] = ["green", "blue", "orange", "purple", "red", "gray"];
/// The Mac's SF Symbol names, their readable label and the closest freedesktop icon.
pub const ICONS: [(&str, &str, &str); 11] = [
    ("play.fill", "Run", "media-playback-start-symbolic"),
    ("terminal", "Terminal", "utilities-terminal-symbolic"),
    ("hammer", "Build", "applications-engineering-symbolic"),
    ("checkmark.circle", "Test", "emblem-ok-symbolic"),
    ("bolt", "Bolt", "weather-storm-symbolic"),
    ("ladybug", "Debug", "dialog-warning-symbolic"),
    ("folder", "Folder", "folder-symbolic"),
    ("arrow.triangle.branch", "Branch", "media-playlist-shuffle-symbolic"),
    ("paperplane", "Deploy", "mail-send-symbolic"),
    ("checkmark.shield", "Lint", "security-high-symbolic"),
    ("text.alignleft", "Format", "format-justify-left-symbolic"),
];

/// The readable label of an icon symbol; an unknown symbol (from an import) is shown as is.
pub fn icon_label(symbol: &str) -> String {
    ICONS.iter().find(|(name, _, _)| *name == symbol).map(|(_, label, _)| label.to_string()).unwrap_or_else(|| symbol.to_string())
}

/// The freedesktop icon name for a symbol (the run icon when unknown).
pub fn gtk_icon(symbol: &str) -> &'static str {
    ICONS.iter().find(|(name, _, _)| *name == symbol).map(|(_, _, icon)| *icon).unwrap_or("media-playback-start-symbolic")
}

/// A colour for a tint that reads on dark and light backgrounds.
pub fn tint_colour(tint: &str) -> &'static str {
    match tint {
        "blue" => "#5aa9e6",
        "orange" => "#f0a030",
        "purple" => "#b48ead",
        "red" => "#f06060",
        "gray" => "#999999",
        _ => "#7bd88f",
    }
}

/// A Stirro-owned starting point. Choosing one only fills the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub command: &'static str,
    pub icon: &'static str,
    pub tint: &'static str,
}

impl Preset {
    /// The script the preset fills in: its kind is its name when that is a kind, else custom.
    pub fn script(&self) -> ScriptRecord {
        let lower = self.name.to_lowercase();
        let kind = if KINDS.contains(&lower.as_str()) { lower } else { "custom".into() };
        ScriptRecord { id: Id::new(), name: self.name.into(), command: self.command.into(), root: None, icon: self.icon.into(), tint: self.tint.into(), kind }
    }
}

/// The presets, in the Mac's order. The examples name commands that must already be installed.
pub const PRESETS: [Preset; 12] = [
    Preset { name: "Run", command: "", icon: "play.fill", tint: "green" },
    Preset { name: "Setup", command: "", icon: "hammer", tint: "orange" },
    Preset { name: "Test", command: "", icon: "checkmark.circle", tint: "blue" },
    Preset { name: "Deploy", command: "", icon: "paperplane", tint: "purple" },
    Preset { name: "Lint", command: "", icon: "checkmark.shield", tint: "orange" },
    Preset { name: "Format", command: "", icon: "text.alignleft", tint: "blue" },
    Preset { name: "Custom", command: "", icon: "terminal", tint: "gray" },
    Preset { name: "Example: Cargo build", command: "cargo build", icon: "hammer", tint: "orange" },
    Preset { name: "Example: Cargo tests", command: "cargo test", icon: "checkmark.circle", tint: "blue" },
    Preset { name: "Example: npm development server", command: "npm run dev", icon: "bolt", tint: "green" },
    Preset { name: "Example: npm tests", command: "npm test", icon: "checkmark.circle", tint: "blue" },
    Preset { name: "Example: Stirro Linux checks", command: "bash scripts/check-linux.sh", icon: "checkmark.shield", tint: "orange" },
];

/// Scripts offered for a worktree of `root`: its repository's scripts first, then the global ones (availableScripts).
pub fn available(scripts: &[ScriptRecord], root: Option<&str>) -> Vec<ScriptRecord> {
    let scoped = scripts.iter().filter(|script| script.root.is_some() && script.applies(root));
    let global = scripts.iter().filter(|script| script.root.is_none());
    scoped.chain(global).cloned().collect()
}

/// The first Run-type script that applies (primaryScript).
pub fn primary(scripts: &[ScriptRecord], root: Option<&str>) -> Option<ScriptRecord> {
    available(scripts, root).into_iter().find(|script| script.kind == "run")
}

/// Setup scripts that run on their own when Stirro creates a worktree in `root`, in Settings order; empty commands are skipped.
pub fn setup(scripts: &[ScriptRecord], root: &str) -> Vec<ScriptRecord> {
    let scoped = scripts.iter().filter(|script| script.root.as_deref() == Some(root));
    let global = scripts.iter().filter(|script| script.root.is_none());
    scoped.chain(global).filter(|script| script.kind == "setup" && !script.command.trim().is_empty()).cloned().collect()
}

/// Whether a script can be saved from the editor: a name, a command, and a repository when it is repository-only.
pub fn editor_problem(name: &str, command: &str, repository_only: bool, root: Option<&str>) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a script name.")
    } else if command.trim().is_empty() {
        Some("Enter a shell command.")
    } else if repository_only && root.is_none() {
        Some("Select a repository or folder first.")
    } else {
        None
    }
}

/// The shell command a script pane runs (ScriptLaunch.command with this login shell): the user's
/// command quoted as one argument, its exit status printed, then an interactive shell.
pub fn launch_command(shell: &str, command: &str) -> String {
    let quoted = format!("'{}'", command.replace('\'', "'\\''"));
    format!("{shell} -l -c {quoted}; stirro_status=$?; printf '\\n[Stirro script exited: %s]\\n' \"$stirro_status\"; exec {shell} -l")
}

/// The context variables a script tab exports (scriptEnvironment). Every Linux pane gets them.
pub fn environment(tab: Id, root: Option<&str>, branch: Option<&str>, script: Option<Id>) -> Vec<(String, String)> {
    let mut values = vec![("STIRRO_TAB_ID".to_string(), tab.upper())];
    if let Some(root) = root {
        values.push(("STIRRO_ROOT_PATH".into(), root.into()));
    }
    if let Some(branch) = branch {
        values.push(("STIRRO_BRANCH".into(), branch.into()));
    }
    if let Some(script) = script {
        values.push(("STIRRO_SCRIPT_ID".into(), script.upper()));
    }
    values
}

const MAX_CONFIGURATION_BYTES: u64 = 1_048_576;

#[derive(Deserialize)]
struct Configuration {
    version: i64,
    scripts: Vec<ScriptRecord>,
}

/// Reads `<root>/stirro.json` (or `grove.json`) for review (ScriptConfiguration.load). It must be a regular file (not
/// a symbolic link) under 1 MB, version 1, with at most 64 scripts, unique ids, names and no NUL.
/// Every script gets `root`. Nothing is run.
pub fn load_configuration(root: &str) -> Result<Vec<ScriptRecord>, String> {
    let (new, old) = (Path::new(root).join("stirro.json"), Path::new(root).join("grove.json"));
    // The file had the app's old name before 0.6.
    let path = if fs::symlink_metadata(&new).is_err() && fs::symlink_metadata(&old).is_ok() { old } else { new };
    let metadata = fs::symlink_metadata(&path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    if !metadata.file_type().is_file() {
        return Err("stirro.json must be a regular file, not a symlink or special file.".into());
    }
    if metadata.len() > MAX_CONFIGURATION_BYTES {
        return Err("stirro.json must be smaller than 1 MB.".into());
    }
    let mut data = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(MAX_CONFIGURATION_BYTES + 1).read_to_end(&mut data))
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    parse_configuration(&data, root)
}

/// The checks of `load_configuration` on bytes already read.
pub fn parse_configuration(data: &[u8], root: &str) -> Result<Vec<ScriptRecord>, String> {
    if data.len() as u64 > MAX_CONFIGURATION_BYTES {
        return Err("stirro.json must be smaller than 1 MB.".into());
    }
    let configuration: Configuration = serde_json::from_slice(data).map_err(|error| format!("stirro.json is not valid: {error}"))?;
    if configuration.version != 1 || configuration.scripts.len() > 64 {
        return Err("Unsupported stirro.json version or more than 64 scripts.".into());
    }
    let unique = configuration.scripts.iter().map(|script| script.id).collect::<BTreeSet<_>>().len() == configuration.scripts.len();
    let valid = configuration.scripts.iter().all(|script| !script.name.trim().is_empty() && !script.command.contains('\0'));
    if !unique || !valid {
        return Err("stirro.json contains duplicate identities or invalid scripts.".into());
    }
    Ok(configuration
        .scripts
        .into_iter()
        .map(|mut script| {
            script.root = Some(root.to_string());
            script
        })
        .collect())
}

/// Replaces `root`'s saved scripts with the reviewed import. An imported id that another
/// repository's or a global script already uses gets a new id.
pub fn import(scripts: &mut Vec<ScriptRecord>, root: &str, imported: Vec<ScriptRecord>) {
    let others: BTreeSet<Id> = scripts.iter().filter(|script| script.root.as_deref() != Some(root)).map(|script| script.id).collect();
    scripts.retain(|script| script.root.as_deref() != Some(root));
    scripts.extend(imported.into_iter().map(|mut script| {
        if others.contains(&script.id) {
            script.id = Id::new();
        }
        script
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str, root: Option<&str>, kind: &str, command: &str) -> ScriptRecord {
        let mut record = ScriptRecord::new(name, command);
        record.root = root.map(str::to_string);
        record.kind = kind.into();
        record
    }

    #[test]
    fn repository_scripts_come_first_and_setup_skips_empty_commands() {
        let scripts = vec![
            script("global run", None, "run", "make"),
            script("repo test", Some("/r"), "test", "make test"),
            script("other", Some("/o"), "run", "x"),
            script("empty setup", Some("/r"), "setup", "  "),
            script("setup", None, "setup", "npm ci"),
        ];
        let names: Vec<String> = available(&scripts, Some("/r")).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["repo test", "empty setup", "global run", "setup"]);
        assert_eq!(primary(&scripts, Some("/o")).map(|s| s.name).as_deref(), Some("other"));
        assert_eq!(setup(&scripts, "/r").into_iter().map(|s| s.name).collect::<Vec<_>>(), ["setup"]);
    }

    #[test]
    fn presets_choose_their_kind() {
        assert_eq!(PRESETS[1].script().kind, "setup");
        assert_eq!(PRESETS[7].script().kind, "custom");
        assert_eq!(icon_label("hammer"), "Build");
        assert_eq!(icon_label("sparkles"), "sparkles");
    }

    #[test]
    fn import_replaces_this_repository_and_renews_clashing_ids() {
        let mut scripts = vec![script("keep", None, "run", "a"), script("old", Some("/r"), "run", "b")];
        let mut clash = script("clash", None, "run", "c");
        clash.id = scripts[0].id;
        clash.root = Some("/r".into());
        import(&mut scripts, "/r", vec![clash]);
        assert_eq!(scripts.len(), 2);
        assert_eq!(scripts[1].name, "clash");
        assert_ne!(scripts[1].id, scripts[0].id);
    }

    #[test]
    fn the_editor_needs_a_name_a_command_and_a_repository() {
        assert_eq!(editor_problem("", "x", false, None), Some("Enter a script name."));
        assert_eq!(editor_problem("a", " ", false, None), Some("Enter a shell command."));
        assert_eq!(editor_problem("a", "x", true, None), Some("Select a repository or folder first."));
        assert_eq!(editor_problem("a", "x", true, Some("/r")), None);
    }
}
