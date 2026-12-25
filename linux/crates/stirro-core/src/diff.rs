//! Port of `GitDiffParser` (Sources/Stirro/GitDiffParser.swift): parses
//! `git diff` output into files, hunks and numbered lines for the Changes
//! view, and pairs lines for the split view. Pure text processing.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Addition,
    Deletion,
    HunkHeader,
    Meta,
}

impl LineKind {
    /// The fixture name of the kind.
    pub fn name(self) -> &'static str {
        match self {
            LineKind::Context => "context",
            LineKind::Addition => "addition",
            LineKind::Deletion => "deletion",
            LineKind::HunkHeader => "hunkHeader",
            LineKind::Meta => "meta",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub id: usize,
    pub kind: LineKind,
    pub text: String,
    pub old_number: Option<usize>,
    pub new_number: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffHunk {
    pub id: usize,
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffFile {
    pub path: String,
    pub old_path: Option<String>,
    pub binary: bool,
    pub new_file: bool,
    pub deleted_file: bool,
    pub renamed: bool,
    pub hunks: Vec<DiffHunk>,
    pub metadata: Vec<String>,
    pub additions: usize,
    pub deletions: usize,
}

impl DiffFile {
    /// What the file row shows: "old → new" for a rename, the old path for a deletion.
    pub fn title(&self) -> String {
        match (&self.old_path, self.renamed, self.deleted_file) {
            (Some(old), true, _) => format!("{old} → {}", self.path),
            (Some(old), _, true) => old.clone(),
            _ => self.path.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitRow {
    pub id: usize,
    pub left: Option<DiffLine>,
    pub right: Option<DiffLine>,
}

/// Git quotes control and non-ASCII bytes with C escapes; this undoes that, optionally
/// cutting at a tab and dropping an `a/` or `b/` prefix.
pub fn decoded_path(raw: &str, strip_prefix: bool) -> String {
    let mut path = raw.to_string();
    if strip_prefix {
        if let Some(tab) = path.find('\t') {
            path.truncate(tab);
        }
    }
    if path.len() >= 2 && path.starts_with('"') && path.ends_with('"') {
        let bytes = path.as_bytes()[1..path.len() - 1].to_vec();
        let mut output = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            if byte != b'\\' || index >= bytes.len() {
                output.push(byte);
                continue;
            }
            let next = bytes[index];
            if (b'0'..=b'7').contains(&next) {
                let mut value: u32 = 0;
                let mut count = 0;
                while index < bytes.len() && count < 3 && (b'0'..=b'7').contains(&bytes[index]) {
                    value = value * 8 + u32::from(bytes[index] - b'0');
                    index += 1;
                    count += 1;
                }
                output.push((value & 0xff) as u8);
            } else {
                output.push(match next {
                    b'a' => 7,
                    b'b' => 8,
                    b't' => 9,
                    b'n' => 10,
                    b'v' => 11,
                    b'f' => 12,
                    b'r' => 13,
                    other => other,
                });
                index += 1;
            }
        }
        path = String::from_utf8_lossy(&output).into_owned();
    }
    if strip_prefix && (path.starts_with("a/") || path.starts_with("b/")) {
        return path[2..].to_string();
    }
    path
}

/// Quotes a path as Git does when it has control or non-ASCII bytes, quotes or backslashes (the inverse of `decoded_path`).
fn quoted_path(path: &str) -> String {
    if !path.bytes().any(|byte| !(0x20..0x7f).contains(&byte) || byte == b'"' || byte == b'\\') {
        return path.to_string();
    }
    let body: String = path
        .bytes()
        .map(|byte| match byte {
            b'"' | b'\\' => format!("\\{}", byte as char),
            0x20..=0x7e => (byte as char).to_string(),
            _ => format!("\\{byte:03o}"),
        })
        .collect();
    format!("\"{body}\"")
}

/// The `git diff` section of a file that is not in the index yet, and its number of lines.
pub fn new_file_section(path: &str, mode: &str, content: &[u8]) -> (String, usize) {
    let (old, new) = (quoted_path(&format!("a/{path}")), quoted_path(&format!("b/{path}")));
    let mut text = format!("diff --git {old} {new}\nnew file mode {mode}\n");
    // Git's own rule: a NUL byte near the start means binary.
    if content[..content.len().min(8_000)].contains(&0) {
        text.push_str(&format!("Binary files /dev/null and {new} differ\n"));
        return (text, 0);
    }
    if content.is_empty() {
        return (text, 0);
    }
    let content = String::from_utf8_lossy(content);
    let body = content.strip_suffix('\n').unwrap_or(&content);
    let count = body.split('\n').count();
    text.push_str(&format!("--- /dev/null\n+++ {new}\n@@ -0,0 +1,{count} @@\n"));
    for line in body.split('\n') {
        text.push('+');
        text.push_str(line);
        text.push('\n');
    }
    if !content.ends_with('\n') {
        text.push_str("\\ No newline at end of file\n");
    }
    (text, count)
}

fn trim_spaces(text: &str) -> &str {
    text.trim_matches(|c: char| c == ' ' || c == '\t')
}

/// The old and new paths of a `diff --git` header line.
fn header_paths(header: &str) -> (String, String) {
    let text = &header["diff --git ".len().min(header.len())..];
    if text.starts_with('"') {
        let mut escaped = false;
        for (index, character) in text.char_indices().skip(1) {
            if character == '"' && !escaped {
                let after = index + 1;
                return (decoded_path(&text[..after], true), decoded_path(trim_spaces(&text[after..]), true));
            }
            if character == '\\' {
                escaped = !escaped;
            } else {
                escaped = false;
            }
        }
    }
    // Spaces alone are not quoted: try every " b/" boundary and prefer one where both halves agree.
    let mut fallback: Option<(String, String)> = None;
    let mut search = 0;
    while let Some(offset) = text[search..].find(" b/") {
        let boundary = search + offset;
        let pair = (decoded_path(&text[..boundary], true), decoded_path(&text[boundary + 1..], true));
        if pair.0 == pair.1 {
            return pair;
        }
        fallback.get_or_insert(pair);
        search = boundary + 3;
    }
    if let Some(boundary) = text.find(" \"b/") {
        return (decoded_path(&text[..boundary], true), decoded_path(&text[boundary + 1..], true));
    }
    fallback.unwrap_or_default()
}

/// Parses `git diff` output. Anything that does not start with "diff --git" gives no files.
pub fn parse(raw: &str) -> Vec<DiffFile> {
    if !raw.starts_with("diff --git") {
        return Vec::new();
    }
    let lines: Vec<&str> = raw.split('\n').collect();
    let mut files = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].starts_with("diff --git ") {
            index += 1;
            continue;
        }
        let (mut old_path, mut path) = header_paths(lines[index]);
        let (mut binary, mut new_file, mut deleted_file, mut renamed) = (false, false, false, false);
        let mut hunks: Vec<DiffHunk> = Vec::new();
        let mut metadata = Vec::new();
        let mut hunk_header = String::new();
        let mut hunk_lines: Vec<DiffLine> = Vec::new();
        let (mut old_counter, mut new_counter, mut line_id) = (0usize, 0usize, 0usize);
        let (mut additions, mut deletions) = (0usize, 0usize);
        let flush = |hunks: &mut Vec<DiffHunk>, header: &mut String, lines: &mut Vec<DiffLine>| {
            if !lines.is_empty() || !header.is_empty() {
                hunks.push(DiffHunk { id: hunks.len(), header: std::mem::take(header), lines: std::mem::take(lines) });
            }
        };
        index += 1;
        while index < lines.len() {
            let line = lines[index];
            if line.starts_with("diff --git ") {
                break;
            }
            let in_hunk = !hunk_lines.is_empty() || !hunk_header.is_empty();
            if in_hunk && (line.starts_with(' ') || line.starts_with('+') || line.starts_with('-') || line.starts_with('\\')) {
                // A content line (checked first: '+' and '-' can begin content such as "+   +++ b/foo").
                let (mut old_number, mut new_number) = (None, None);
                let body = if line.starts_with('\\') { line.to_string() } else { line[1..].to_string() };
                let kind = match line.as_bytes()[0] {
                    b' ' => {
                        old_number = Some(old_counter);
                        new_number = Some(new_counter);
                        old_counter += 1;
                        new_counter += 1;
                        LineKind::Context
                    }
                    b'+' => {
                        new_number = Some(new_counter);
                        new_counter += 1;
                        additions += 1;
                        LineKind::Addition
                    }
                    b'-' => {
                        old_number = Some(old_counter);
                        old_counter += 1;
                        deletions += 1;
                        LineKind::Deletion
                    }
                    _ => LineKind::Meta,
                };
                hunk_lines.push(DiffLine { id: line_id, kind, text: body, old_number, new_number });
                line_id += 1;
            } else if line.starts_with("@@") {
                flush(&mut hunks, &mut hunk_header, &mut hunk_lines);
                hunk_header = line.to_string();
                let parts: Vec<&str> = line.split(' ').filter(|part| !part.is_empty()).collect();
                if parts.len() >= 3 {
                    let start = |spec: &str| spec.get(1..).and_then(|rest| rest.split(',').next()).and_then(|value| value.parse().ok()).unwrap_or(0);
                    old_counter = start(parts[1]);
                    new_counter = start(parts[2]);
                }
            } else if line.starts_with("old mode ") || line.starts_with("new mode ") {
                metadata.push(line.to_string());
            } else if line.starts_with("new file mode") {
                new_file = true;
            } else if line.starts_with("deleted file mode") {
                deleted_file = true;
            } else if let Some(rest) = line.strip_prefix("rename from ") {
                renamed = true;
                old_path = decoded_path(rest, false);
            } else if let Some(rest) = line.strip_prefix("rename to ") {
                renamed = true;
                path = decoded_path(rest, false);
            } else if line.starts_with("Binary files") || line == "Git binary patch" {
                binary = true;
            } else if let Some(rest) = line.strip_prefix("--- ") {
                if rest != "/dev/null" {
                    old_path = decoded_path(rest, true);
                }
            } else if let Some(rest) = line.strip_prefix("+++ ") {
                if rest != "/dev/null" {
                    path = decoded_path(rest, true);
                }
            }
            index += 1;
        }
        flush(&mut hunks, &mut hunk_header, &mut hunk_lines);
        if path.is_empty() {
            path = if old_path.is_empty() { format!("file-{}", files.len()) } else { old_path.clone() };
        }
        files.push(DiffFile {
            path,
            old_path: (!old_path.is_empty()).then_some(old_path),
            binary,
            new_file,
            deleted_file,
            renamed,
            hunks,
            metadata,
            additions,
            deletions,
        });
    }
    files
}

/// Pairs each deletion with the addition that follows it, for the side-by-side view.
pub fn split_rows(lines: &[DiffLine]) -> Vec<SplitRow> {
    let mut rows = Vec::new();
    let mut pending: std::collections::VecDeque<DiffLine> = std::collections::VecDeque::new();
    let push = |rows: &mut Vec<SplitRow>, left: Option<DiffLine>, right: Option<DiffLine>| {
        let id = rows.len();
        rows.push(SplitRow { id, left, right });
    };
    for line in lines {
        match line.kind {
            LineKind::Context | LineKind::HunkHeader | LineKind::Meta => {
                while let Some(deleted) = pending.pop_front() {
                    push(&mut rows, Some(deleted), None);
                }
                push(&mut rows, Some(line.clone()), Some(line.clone()));
            }
            LineKind::Deletion => pending.push_back(line.clone()),
            LineKind::Addition => {
                let left = pending.pop_front();
                push(&mut rows, left, Some(line.clone()));
            }
        }
    }
    while let Some(deleted) = pending.pop_front() {
        push(&mut rows, Some(deleted), None);
    }
    rows
}

/// Changed-line totals for the sidebar from `git diff --numstat` output (binary files count 0).
pub fn numstat_totals(output: &str) -> (usize, usize) {
    output.lines().fold((0, 0), |(additions, deletions), line| {
        let mut parts = line.split('\t');
        match (parts.next().and_then(|a| a.parse::<usize>().ok()), parts.next().and_then(|d| d.parse::<usize>().ok())) {
            (Some(a), Some(d)) => (additions + a, deletions + d),
            _ => (additions, deletions),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simple_change_is_numbered() {
        let raw = "diff --git a/a.txt b/a.txt\nindex 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n keep\n-old\n+new\n";
        let files = parse(raw);
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!((file.path.as_str(), file.additions, file.deletions), ("a.txt", 1, 1));
        let lines = &file.hunks[0].lines;
        assert_eq!(lines[0].old_number, Some(1));
        assert_eq!(lines[1].kind, LineKind::Deletion);
        assert_eq!(lines[2].new_number, Some(2));
        let rows = split_rows(lines);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].left.as_ref().map(|l| l.text.as_str()), Some("old"));
        assert_eq!(rows[1].right.as_ref().map(|l| l.text.as_str()), Some("new"));
    }

    #[test]
    fn quoted_paths_are_decoded() {
        assert_eq!(decoded_path("\"a/caf\\303\\251.txt\"", true), "café.txt");
        assert_eq!(decoded_path("b/x\ty", true), "x");
        assert_eq!(numstat_totals("3\t1\ta\n-\t-\tbin\n2\t0\tb\n"), (5, 1));
    }
}
