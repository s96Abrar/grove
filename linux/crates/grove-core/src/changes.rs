//! The Changes view's model (DiffView.swift): file groups for the file list,
//! untracked files from `git status --short`, and the flat list of rows the
//! diff is drawn from. Rows are indices into the parsed files, so a diff of
//! tens of thousands of lines costs only a small vector; GTK builds widgets for
//! the rows on screen only.
use crate::diff::{DiffFile, DiffLine, LineKind};
use std::collections::BTreeSet;

/// File-list sections, in the Mac app's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeGroup {
    Modified,
    Added,
    Deleted,
    Renamed,
}

impl ChangeGroup {
    pub const ALL: [ChangeGroup; 4] = [ChangeGroup::Modified, ChangeGroup::Added, ChangeGroup::Deleted, ChangeGroup::Renamed];

    pub fn of(file: &DiffFile) -> ChangeGroup {
        if file.new_file {
            ChangeGroup::Added
        } else if file.deleted_file {
            ChangeGroup::Deleted
        } else if file.renamed {
            ChangeGroup::Renamed
        } else {
            ChangeGroup::Modified
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ChangeGroup::Modified => "Modified",
            ChangeGroup::Added => "Added",
            ChangeGroup::Deleted => "Deleted",
            ChangeGroup::Renamed => "Renamed",
        }
    }

    /// The heading's colour class. Modified is neutral on Linux: orange means only "waiting for input".
    pub fn tone(self) -> &'static str {
        match self {
            ChangeGroup::Added => "tone-success",
            ChangeGroup::Deleted => "tone-error",
            ChangeGroup::Modified | ChangeGroup::Renamed => "tone-muted",
        }
    }
}

/// The non-empty groups with the indices of their files, in diff order.
pub fn groups(files: &[DiffFile]) -> Vec<(ChangeGroup, Vec<usize>)> {
    ChangeGroup::ALL
        .iter()
        .filter_map(|group| {
            let members: Vec<usize> = files.iter().enumerate().filter(|(_, file)| ChangeGroup::of(file) == *group).map(|(index, _)| index).collect();
            (!members.is_empty()).then_some((*group, members))
        })
        .collect()
}

/// Untracked entries of the status text that the diff does not show (too large, or too many).
/// A folder entry ("new/") counts as shown when the diff has a file in it.
pub fn untracked(status: &str, files: &[DiffFile]) -> Vec<String> {
    status
        .lines()
        .filter_map(|line| line.strip_prefix("?? "))
        .map(|path| crate::diff::decoded_path(path, false))
        .filter(|path| !files.iter().any(|file| file.path == *path || (path.ends_with('/') && file.path.starts_with(path.as_str()))))
        .collect()
}

/// The header's summary: every status line is one change (staged, unstaged or untracked).
pub fn summary(status: &str) -> String {
    if status.trim().is_empty() {
        return "Working tree is clean.".into();
    }
    let total = status.lines().filter(|line| !line.trim().is_empty()).count();
    format!("{total} uncommitted change{}", if total == 1 { "" } else { "s" })
}

/// One row of the diff list. Numbers index `files`, a file's `hunks` and a hunk's `lines`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// A file's header: flags, path, counts; toggles the file.
    File(usize),
    /// "Binary file not shown.", "No text changes." or the file's metadata.
    Note(usize),
    /// A hunk's `@@` header.
    Hunk(usize, usize),
    /// A unified line.
    Line(usize, usize, usize),
    /// A side-by-side row: the old and the new line, either may be missing.
    Split(usize, usize, Option<usize>, Option<usize>),
}

impl Row {
    pub fn file(self) -> usize {
        match self {
            Row::File(file) | Row::Note(file) | Row::Hunk(file, _) | Row::Line(file, _, _) | Row::Split(file, _, _, _) => file,
        }
    }
}

/// Files with more changed lines than this start collapsed (as on macOS), so
/// a huge generated file does not bury the files after it.
pub const LARGE_FILE_LINES: usize = 1_000;

pub fn is_large(file: &DiffFile) -> bool {
    file.additions + file.deletions > LARGE_FILE_LINES
}

/// `toggled` holds the paths the user flipped from their default state
/// (large files collapsed, the rest expanded).
pub fn is_collapsed(file: &DiffFile, toggled: &BTreeSet<String>) -> bool {
    toggled.contains(&file.path) != is_large(file)
}

/// The rows to draw. Collapsed files show only their header.
pub fn rows(files: &[DiffFile], split: bool, toggled: &BTreeSet<String>) -> Vec<Row> {
    let mut rows = Vec::with_capacity(files.iter().map(|file| file.hunks.iter().map(|hunk| hunk.lines.len() + 1).sum::<usize>() + 1).sum());
    for (index, file) in files.iter().enumerate() {
        rows.push(Row::File(index));
        if is_collapsed(file, toggled) {
            continue;
        }
        if file.binary || file.hunks.is_empty() {
            rows.push(Row::Note(index));
            continue;
        }
        for (hunk_index, hunk) in file.hunks.iter().enumerate() {
            rows.push(Row::Hunk(index, hunk_index));
            if split {
                rows.extend(split_pairs(&hunk.lines).into_iter().map(|(left, right)| Row::Split(index, hunk_index, left, right)));
            } else {
                rows.extend((0..hunk.lines.len()).map(|line| Row::Line(index, hunk_index, line)));
            }
        }
    }
    rows
}

/// The text of a file's note row.
pub fn note(file: &DiffFile) -> String {
    if file.binary {
        "Binary file not shown.".into()
    } else if file.metadata.is_empty() {
        "No text changes.".into()
    } else {
        file.metadata.join("\n")
    }
}

/// Pairs deletions with the additions that follow them (GitDiffParser.splitRows), as line indices.
pub fn split_pairs(lines: &[DiffLine]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let mut pending = std::collections::VecDeque::new();
    for (index, line) in lines.iter().enumerate() {
        match line.kind {
            LineKind::Context | LineKind::HunkHeader | LineKind::Meta => {
                rows.extend(pending.drain(..).map(|deleted| (Some(deleted), None)));
                rows.push((Some(index), Some(index)));
            }
            LineKind::Deletion => pending.push_back(index),
            LineKind::Addition => rows.push((pending.pop_front(), Some(index))),
        }
    }
    rows.extend(pending.drain(..).map(|deleted| (Some(deleted), None)));
    rows
}

/// The prefix drawn before a line's text.
pub fn prefix(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Addition => "+ ",
        LineKind::Deletion => "- ",
        LineKind::Context => "  ",
        LineKind::HunkHeader | LineKind::Meta => "",
    }
}

/// The accessible name of a diff line (UnifiedLineRow.accessibilityText).
pub fn line_label(line: &DiffLine) -> String {
    match line.kind {
        LineKind::Addition => format!("Added line {}: {}", line.new_number.unwrap_or(0), line.text),
        LineKind::Deletion => format!("Removed line {}: {}", line.old_number.unwrap_or(0), line.text),
        LineKind::Context => format!("Line {}: {}", line.old_number.unwrap_or(0), line.text),
        LineKind::HunkHeader => format!("Hunk: {}", line.text),
        LineKind::Meta => line.text.clone(),
    }
}

/// The accessible name of a file header.
pub fn file_label(file: &DiffFile, collapsed: bool) -> String {
    format!("File {}, {} additions, {} deletions{}", file.title(), file.additions, file.deletions, if collapsed { ", collapsed" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::{parse, split_rows};

    const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs
index 1..2 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,3 @@
 keep
-old
+new
 tail
diff --git a/added.txt b/added.txt
new file mode 100644
index 0..1
--- /dev/null
+++ b/added.txt
@@ -0,0 +1 @@
+hello
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index 1..0
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/logo.png b/logo.png
index 1..2 100644
Binary files a/logo.png and b/logo.png differ
";

    #[test]
    fn files_are_grouped_in_the_mac_order() {
        let files = parse(DIFF);
        let groups = groups(&files);
        let titles: Vec<&str> = groups.iter().map(|(group, _)| group.title()).collect();
        assert_eq!(titles, ["Modified", "Added", "Deleted"]);
        assert_eq!(groups[0].1, vec![0, 3], "the binary file is modified");
        assert_eq!(ChangeGroup::Deleted.tone(), "tone-error");
        assert_ne!(ChangeGroup::Modified.tone(), "tone-attention", "orange means only waiting for input");
    }

    #[test]
    fn untracked_files_and_the_summary_come_from_the_status() {
        let status = " M src/app.rs\n?? notes.md\n?? \"with space.txt\"\nA  added.txt\n";
        assert_eq!(untracked(status, &[]), ["notes.md", "with space.txt"]);
        let shown = parse(&crate::diff::new_file_section("notes.md", "100644", b"x\n").0);
        assert_eq!(untracked(status, &shown), ["with space.txt"], "a file the diff shows is not listed twice");
        let inside = parse(&crate::diff::new_file_section("new/a.txt", "100644", b"x").0);
        assert!(untracked("?? new/\n", &inside).is_empty());
        assert_eq!(summary(status), "4 uncommitted changes");
        assert_eq!(summary("?? a\n"), "1 uncommitted change");
        assert_eq!(summary(""), "Working tree is clean.");
    }

    #[test]
    fn rows_follow_layout_and_collapsed_files() {
        let files = parse(DIFF);
        let unified = rows(&files, false, &BTreeSet::new());
        assert_eq!(&unified[..6], &[Row::File(0), Row::Hunk(0, 0), Row::Line(0, 0, 0), Row::Line(0, 0, 1), Row::Line(0, 0, 2), Row::Line(0, 0, 3)]);
        assert_eq!(unified.last(), Some(&Row::Note(3)));
        assert_eq!(note(&files[3]), "Binary file not shown.");
        let split = rows(&files, true, &BTreeSet::new());
        assert!(split.contains(&Row::Split(0, 0, Some(1), Some(2))), "the deletion pairs with the addition");
        let collapsed = rows(&files, false, &BTreeSet::from(["src/app.rs".to_string()]));
        assert_eq!(&collapsed[..2], &[Row::File(0), Row::File(1)]);
        assert!(collapsed.iter().all(|row| row.file() != 0 || *row == Row::File(0)));
    }

    #[test]
    fn split_pairs_match_the_shared_split_rows() {
        for file in parse(DIFF) {
            for hunk in &file.hunks {
                let pairs = split_pairs(&hunk.lines);
                let rows = split_rows(&hunk.lines);
                assert_eq!(pairs.len(), rows.len());
                for ((left, right), row) in pairs.iter().zip(&rows) {
                    assert_eq!(left.map(|i| &hunk.lines[i]), row.left.as_ref());
                    assert_eq!(right.map(|i| &hunk.lines[i]), row.right.as_ref());
                }
            }
        }
    }

    #[test]
    fn a_large_diff_builds_its_rows_quickly() {
        let mut text = String::from("diff --git a/big.txt b/big.txt\nindex 1..2 100644\n--- a/big.txt\n+++ b/big.txt\n@@ -1,60000 +1,60000 @@\n");
        for n in 0..60_000 {
            if n % 2 == 1 {
                text.push_str(&format!("-original line {n}\n+changed line {n}\n"));
            } else {
                text.push_str(&format!(" original line {n}\n"));
            }
        }
        let started = std::time::Instant::now();
        let files = parse(&text);
        assert!(is_large(&files[0]));
        assert_eq!(rows(&files, true, &BTreeSet::new()), [Row::File(0)], "large files start collapsed");
        let rows = rows(&files, true, &BTreeSet::from(["big.txt".to_string()]));
        assert_eq!(rows.len(), 60_001 + 1);
        assert!(started.elapsed().as_secs() < 3, "{:?}", started.elapsed());
    }
}
