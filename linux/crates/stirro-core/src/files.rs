//! The file browser's pure parts: Git status markers (Sources/Stirro/GitStatus.swift),
//! a status index by absolute path, listing a folder, and which files can run
//! code and so ask before opening.
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Porcelain v1 `-z` output to relative path → two-letter status code.
/// Renames and copies carry the original path as an extra field.
pub fn parse_status(output: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut fields = output.split('\0').filter(|field| !field.is_empty());
    while let Some(field) = fields.next() {
        if field.chars().count() <= 3 {
            continue;
        }
        let code: String = field.chars().take(2).collect();
        let path: String = field.chars().skip(3).collect();
        let renamed = code.contains('R') || code.contains('C');
        result.insert(path, code);
        if renamed {
            fields.next();
        }
    }
    result
}

/// The marker shown beside a changed file: symbol and description (GitStatus.marker).
pub fn marker(code: &str) -> (&'static str, &'static str) {
    const CONFLICTS: [&str; 7] = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"];
    if CONFLICTS.contains(&code) {
        ("!", "Merge conflict")
    } else if code == "??" {
        ("U", "Untracked")
    } else if code.contains('R') {
        ("R", "Renamed")
    } else if code.contains('A') || code.contains('C') {
        ("A", "Added")
    } else if code.contains('D') {
        ("D", "Deleted")
    } else {
        ("M", "Modified")
    }
}

/// A colour for a marker symbol.
pub fn marker_colour(symbol: &str) -> &'static str {
    match symbol {
        "!" | "D" => "#f06060",
        "U" | "A" => "#7bd88f",
        "R" => "#5aa9e6",
        _ => "#f0a030",
    }
}

/// Changed files and the folders that contain them, by absolute path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusIndex {
    pub files: BTreeMap<String, String>,
    pub folders: BTreeSet<String>,
}

impl StatusIndex {
    /// `paths` are relative to `top`, the repository's top-level folder.
    pub fn new(top: &str, paths: &BTreeMap<String, String>) -> StatusIndex {
        let mut index = StatusIndex::default();
        for (relative, code) in paths {
            let absolute = format!("{top}/{relative}");
            let mut folder = Path::new(&absolute).parent().map(Path::to_path_buf);
            index.files.insert(absolute, code.clone());
            while let Some(current) = folder {
                let text = current.to_string_lossy().into_owned();
                if text.len() <= top.len() || !index.folders.insert(text) {
                    break;
                }
                folder = current.parent().map(Path::to_path_buf);
            }
        }
        index
    }

    /// A file's own marker, or "•" for a folder that contains changes. `root` is the listed
    /// root; Git reports real paths, so the listed path is also tried under the real root.
    pub fn marker_for(&self, file: &str, root: &str) -> Option<(&'static str, &'static str)> {
        if self.files.is_empty() {
            return None;
        }
        let mut candidates = vec![file.to_string()];
        if let Some(rest) = file.strip_prefix(&format!("{root}/")) {
            if let Ok(real) = std::fs::canonicalize(root) {
                let real = real.to_string_lossy().into_owned();
                if real != root {
                    candidates.push(format!("{real}/{rest}"));
                }
            }
        }
        if let Some(code) = candidates.iter().find_map(|candidate| self.files.get(candidate)) {
            return Some(marker(code));
        }
        candidates.iter().any(|candidate| self.folders.contains(candidate)).then_some(("•", "Contains changes"))
    }
}

/// `directory` from the worktree's own folder down, e.g. "stirro/Sources" (FileBrowser.location).
pub fn location(directory: &str, root: &str) -> String {
    let name = crate::window_state::display_name(root);
    match directory.strip_prefix(root) {
        Some("") => name,
        Some(rest) if rest.starts_with('/') => format!("{name}{rest}"),
        _ => crate::window_state::display_name(directory),
    }
}

/// One entry of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub directory: bool,
}

/// The visible entries of `directory` (hidden files skipped), folders and files mixed and sorted by name.
pub fn list(directory: &str) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = std::fs::read_dir(directory)
        .map_err(|error| format!("Could not read {directory}: {error}"))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let path = entry.path();
            let directory = path.is_dir();
            Some(Entry { path: path.to_string_lossy().into_owned(), name, directory })
        })
        .collect();
    entries.sort_by(|a, b| crate::workspace::standard_compare(&a.name, &b.name));
    Ok(entries)
}

/// The folder above `directory`, but never above `root`.
pub fn parent_within(directory: &str, root: &str) -> Option<String> {
    if directory == root {
        return None;
    }
    let parent = Path::new(directory).parent()?.to_string_lossy().into_owned();
    parent.starts_with(root).then_some(parent)
}

/// Launchers, scripts, installers and executables. Files checked out with Git are opened
/// by whatever handles them, so these ask first.
pub const CODE_EXTENSIONS: [&str; 30] = [
    "desktop",
    "sh",
    "bash",
    "zsh",
    "fish",
    "csh",
    "ksh",
    "py",
    "rb",
    "pl",
    "php",
    "js",
    "mjs",
    "jar",
    "appimage",
    "run",
    "bin",
    "deb",
    "rpm",
    "flatpakref",
    "flatpak",
    "snap",
    "exe",
    "msi",
    "bat",
    "cmd",
    "ps1",
    "url",
    "webloc",
    "command",
];

/// Whether opening `path` can run code: a code extension or an executable file.
pub fn may_run_code(path: &Path) -> bool {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if CODE_EXTENSIONS.contains(&extension.as_str()) {
        return true;
    }
    match std::fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

/// The real path of `path`, or the path itself.
pub fn real_path(path: &str) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_skip_their_original_path() {
        let parsed = parse_status(" M a.txt\0R  new.txt\0old.txt\0?? dir/u.txt\0");
        assert_eq!(parsed.get("a.txt").map(String::as_str), Some(" M"));
        assert_eq!(parsed.get("new.txt").map(String::as_str), Some("R "));
        assert!(!parsed.contains_key("old.txt"));
        let index = StatusIndex::new("/top", &parsed);
        assert!(index.folders.contains("/top/dir"));
        assert!(!index.folders.contains("/top"));
        assert_eq!(index.marker_for("/top/dir", "/top"), Some(("•", "Contains changes")));
        assert_eq!(index.marker_for("/top/a.txt", "/top"), Some(("M", "Modified")));
        assert_eq!(marker("UU"), ("!", "Merge conflict"));
    }

    #[test]
    fn the_location_starts_at_the_worktree_folder() {
        assert_eq!(location("/src/stirro", "/src/stirro"), "stirro");
        assert_eq!(location("/src/stirro/Sources/Stirro", "/src/stirro"), "stirro/Sources/Stirro");
        // Only at a component boundary, and a folder elsewhere shows its own name.
        assert_eq!(location("/src/stirro-other/x", "/src/stirro"), "x");
    }

    #[test]
    fn scripts_and_executables_ask_first() {
        assert!(may_run_code(Path::new("/x/install.sh")));
        assert!(may_run_code(Path::new("/x/app.desktop")));
        assert!(!may_run_code(Path::new("/definitely/missing/readme.md")));
        assert_eq!(parent_within("/r/a/b", "/r"), Some("/r/a".into()));
        assert_eq!(parent_within("/r", "/r"), None);
    }
}
