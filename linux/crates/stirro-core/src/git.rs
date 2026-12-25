//! Port of Sources/Stirro/Git.swift: worktree listing, guarded removal and
//! creation, and branch-name rules. Runs `git` from PATH.
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use uuid::Uuid;

const DETACHED: &str = "detached HEAD";

/// One checkout: its absolute path and the branch it has (or "detached HEAD").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
}

/// Runs `git -C at args`. On success returns stdout; on failure, the output (stderr, then stdout).
pub fn run(args: &[&str], at: &str) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(at)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not run git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stdout));
        Err(text)
    }
}

/// The repository's top-level directory, if `path` is inside one.
pub fn toplevel(path: &str) -> Option<String> {
    run(&["rev-parse", "--show-toplevel"], path).ok().map(|out| out.trim().to_string()).filter(|out| !out.is_empty())
}

/// The main checkout of the repository that `path` belongs to, also when
/// `path` is a linked worktree (its common Git directory is `<main>/.git`).
pub fn main_checkout(path: &str) -> Option<String> {
    let common = run(&["rev-parse", "--path-format=absolute", "--git-common-dir"], path).ok()?;
    let common = Path::new(common.trim());
    if common.file_name()? != ".git" {
        return None;
    }
    Some(common.parent()?.to_string_lossy().into_owned())
}

pub fn list(at: &str) -> Result<Vec<Worktree>, String> {
    Ok(parse_porcelain(&run(&["worktree", "list", "--porcelain", "-z"], at)?))
}

/// Parses `git worktree list --porcelain -z` output.
pub fn parse_porcelain(output: &str) -> Vec<Worktree> {
    let mut result = Vec::new();
    let mut current: Option<String> = None;
    let mut branch = DETACHED.to_string();
    for field in output.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            if let Some(previous) = current.take() {
                result.push(Worktree { path: previous, branch: branch.clone() });
            }
            current = Some(path.to_string());
            branch = DETACHED.to_string();
        } else if let Some(name) = field.strip_prefix("branch refs/heads/") {
            branch = name.to_string();
        }
    }
    if let Some(path) = current {
        result.push(Worktree { path, branch });
    }
    result
}

/// What Git ignores in the worktree at `path`; a fully ignored folder is one entry ("node_modules/").
pub fn ignored_entries(path: &str) -> Result<Vec<String>, String> {
    let output = run(&["status", "--porcelain", "--ignored", "-z"], path)?;
    Ok(output.split('\0').filter_map(|entry| entry.strip_prefix("!! ")).map(str::to_string).collect())
}

/// Refusals for removing `tree`: the main checkout, a lock, an unregistered
/// path, uncommitted or untracked files, or ignored files that are not in
/// `confirmed` (the entries the user was shown). Nothing is changed.
pub fn validate_removal(tree: &Worktree, root: &str, confirmed: &[String]) -> Result<(), String> {
    if tree.path == root {
        return Err("The main checkout cannot be removed.".into());
    }
    let output = run(&["worktree", "list", "--porcelain", "-z"], root)?;
    let mut current_path = String::new();
    let mut first_path: Option<String> = None;
    let mut registered = false;
    for field in output.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            current_path = path.to_string();
            if first_path.is_none() {
                first_path = Some(current_path.clone());
            }
            if current_path == tree.path {
                registered = true;
            }
        } else if current_path == tree.path && (field == "locked" || field.starts_with("locked ")) {
            return Err("This worktree is locked. Unlock it in Git before removing it.".into());
        }
    }
    if !registered {
        return Err("This worktree is no longer registered in the repository.".into());
    }
    if first_path.as_deref() == Some(tree.path.as_str()) {
        return Err("The main checkout cannot be removed.".into());
    }
    if !run(&["status", "--porcelain", "--untracked-files=all"], &tree.path)?.is_empty() {
        return Err("This worktree has uncommitted files. Commit or move them before removing it.".into());
    }
    if let Some(entry) = ignored_entries(&tree.path)?.into_iter().find(|entry| !confirmed.contains(entry)) {
        return Err(format!("This worktree has ignored files that were not confirmed for deletion ({entry}). Remove it again to review them."));
    }
    Ok(())
}

/// Removes the checkout, with the ignored files in `confirmed`. Git itself still refuses changed or untracked files.
pub fn remove(tree: &Worktree, root: &str, confirmed: &[String]) -> Result<(), String> {
    validate_removal(tree, root, confirmed)?;
    run(&["worktree", "remove", "--", &tree.path], root).map(|_| ())
}

/// Deletes a branch only if Git considers it merged. Never forces.
pub fn delete_merged_branch(branch: &str, root: &str) -> Result<(), String> {
    if branch.is_empty() || branch.starts_with('-') || branch == DETACHED {
        return Err("There is no branch to delete.".into());
    }
    run(&["branch", "-d", "--", branch], root).map(|_| ())
}

/// Why a new branch name is not accepted, or None when it is (an empty name is "not finished yet").
pub fn branch_name_problem(branch: &str) -> Option<String> {
    if branch.is_empty() {
        return None;
    }
    if branch.chars().count() > 100 {
        return Some("Use at most 100 characters.".into());
    }
    if branch.starts_with('-') {
        return Some("A branch name cannot start with a hyphen.".into());
    }
    if branch.chars().any(|c| c.is_control() || " ~^:?*[\\".contains(c)) {
        return Some("A branch name cannot contain spaces or any of ~ ^ : ? * [ \\.".into());
    }
    if branch.split('/').any(str::is_empty) {
        return Some("Slashes must separate non-empty parts.".into());
    }
    if branch.contains("..") || branch.contains("@{") || branch.ends_with('.') {
        return Some("A branch name cannot contain “..” or “@{”, or end with a dot.".into());
    }
    if branch.split('/').any(|part| part.starts_with('.') || part.ends_with(".lock")) {
        return Some("No part of a branch name can start with a dot or end with “.lock”.".into());
    }
    if branch == "@" || branch == "HEAD" {
        return Some("Git reserves this name.".into());
    }
    None
}

/// The folder name of a new checkout: the prefix and the branch with anything but letters, digits,
/// dots, underscores and hyphens replaced, cut to a length every file system accepts.
pub fn checkout_folder(prefix: &str, branch: &str) -> String {
    let name: String = branch.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).take(80).collect();
    format!("{prefix}-{name}")
}

/// A checkout made by `create`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub path: String,
    /// The branch was already there: "local", or the remote branch it now follows (for example "origin/fix").
    pub existing: Option<String>,
    /// How many ignored files `.worktreeinclude` brought along, or why copying stopped.
    pub included: Result<usize, String>,
}

/// Where a branch to open comes from: None (a new branch), "local", or one remote-tracking branch.
fn existing_branch(branch: &str, root: &str) -> Result<Option<String>, String> {
    if run(&["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")], root).is_ok() {
        return Ok(Some("local".into()));
    }
    // A name Git accepts has no wildcards, so only the remote's name is matched by "*".
    let listed = run(&["for-each-ref", "--format=%(refname)", &format!("refs/remotes/*/{branch}")], root)?;
    let remotes: Vec<&str> = listed.lines().filter_map(|line| line.strip_prefix("refs/remotes/")).collect();
    let origin = format!("origin/{branch}");
    match remotes.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(only.to_string())),
        several if several.contains(&origin.as_str()) => Ok(Some(origin)),
        several => Err(format!("Several remotes have this branch ({}). Create it in a terminal with git switch --track first.", several.join(", "))),
    }
}

/// Creates a checkout under `<parent>/.stirro-worktrees/<repository>/`: of the branch when it already
/// exists (here or on a remote), otherwise of a new branch from `base_ref`. A failed checkout is
/// cleaned up; the branch is kept.
pub fn create(branch: &str, root: &str, base_ref: &str) -> Result<Created, String> {
    if branch.is_empty() {
        return Err("Enter a branch name.".into());
    }
    if let Some(problem) = branch_name_problem(branch) {
        return Err(problem);
    }
    run(&["check-ref-format", "--branch", branch], root)?;
    if base_ref.starts_with('-') || base_ref.is_empty() {
        return Err("Choose a valid base reference.".into());
    }
    let existing = existing_branch(branch, root)?;
    let commit = match existing {
        Some(_) => String::new(),
        None => run(&["rev-parse", "--verify", &format!("{base_ref}^{{commit}}")], root)?.trim().to_string(),
    };
    let root_path = Path::new(root);
    let name = root_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = root_path.parent().unwrap_or(Path::new("/")).join(".stirro-worktrees").join(name);
    fs::create_dir_all(&parent).map_err(|error| error.to_string())?;
    let prefix: String = Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let destination = parent.join(checkout_folder(&prefix, branch));
    if destination.exists() {
        return Err("The new checkout destination already exists.".into());
    }
    let destination_text = destination.to_string_lossy().into_owned();
    let arguments = match existing.as_deref() {
        None => vec!["worktree", "add", "-b", branch, &destination_text, &commit],
        Some("local") => vec!["worktree", "add", &destination_text, branch],
        Some(remote) => vec!["worktree", "add", "--track", "-b", branch, &destination_text, remote],
    };
    if let Err(failure) = run(&arguments, root) {
        return Err(cleanup_failed_checkout(&failure, root, &destination, &destination_text));
    }
    let path = run(&["rev-parse", "--show-toplevel"], &destination_text)?.trim().to_string();
    let included = copy_included(root, &path);
    Ok(Created { path, existing, included })
}

/// Most files copied into one new worktree.
const MAX_INCLUDED_FILES: usize = 2_000;

/// Copies the ignored files that the repository's `.worktreeinclude` names (gitignore syntax, for
/// example `.env`) from the main checkout at `root` into the new checkout. Only untracked files that
/// Git ignores are copied, and nothing is overwritten. Returns how many were copied.
pub fn copy_included(root: &str, destination: &str) -> Result<usize, String> {
    if !fs::symlink_metadata(Path::new(root).join(".worktreeinclude")).is_ok_and(|meta| meta.is_file()) {
        return Ok(0);
    }
    let listed = run(&["ls-files", "-z", "--others", "--ignored", "--exclude-from=.worktreeinclude"], root)?;
    let wanted: Vec<&str> = listed.split('\0').filter(|path| !path.is_empty()).collect();
    if wanted.len() > MAX_INCLUDED_FILES {
        return Err(format!(
            ".worktreeinclude matches {} files; Stirro copies at most {MAX_INCLUDED_FILES}. Use a Setup script for large folders.",
            wanted.len()
        ));
    }
    let real_destination = fs::canonicalize(destination).map_err(|error| error.to_string())?;
    let mut copied = 0;
    for chunk in wanted.chunks(200) {
        let mut arguments = vec!["--literal-pathspecs", "ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--"];
        arguments.extend(chunk);
        for path in run(&arguments, root)?.split('\0').filter(|path| !path.is_empty()) {
            let (source, target) = (Path::new(root).join(path), real_destination.join(path));
            let failed = |error: std::io::Error| format!("{path}: {error}");
            if !fs::symlink_metadata(&source).map_err(failed)?.is_file() || fs::symlink_metadata(&target).is_ok() {
                continue;
            }
            let Some(parent) = target.parent() else { continue };
            // A link inside the new checkout must not lead the copy out of it: look at what exists before making folders.
            let inside = parent.ancestors().find_map(|folder| fs::canonicalize(folder).ok()).is_some_and(|folder| folder.starts_with(&real_destination));
            if !inside {
                continue;
            }
            fs::create_dir_all(parent).map_err(failed)?;
            fs::copy(&source, &target).map_err(failed)?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn cleanup_failed_checkout(failure: &str, root: &str, destination: &Path, destination_text: &str) -> String {
    let physical = fs::canonicalize(destination).unwrap_or_else(|_| destination.to_path_buf());
    let registered =
        list(root).map(|trees| trees.iter().any(|tree| fs::canonicalize(&tree.path).unwrap_or_else(|_| tree.path.clone().into()) == physical)).unwrap_or(false);
    let cleanup = if registered {
        run(&["worktree", "remove", "--force", "--", destination_text], root).map(|_| ())
    } else if destination.exists() {
        fs::remove_dir_all(destination).map_err(|error| error.to_string())
    } else {
        Ok(())
    };
    match cleanup {
        Ok(()) => format!("{failure}\nThe failed checkout was cleaned up. Any created branch was kept; inspect it before retrying."),
        Err(error) => format!("{failure}\nCheckout cleanup is incomplete: {error}"),
    }
}

/// Renames the branch checked out at `path` (Git.rename): Git checks the name first.
pub fn rename(branch: &str, path: &str) -> Result<(), String> {
    if let Some(problem) = branch_name_problem(branch) {
        return Err(problem);
    }
    if branch.is_empty() {
        return Err("Enter a branch name.".into());
    }
    run(&["check-ref-format", "--branch", branch], path)?;
    run(&["branch", "-m", "--", branch], path).map(|_| ())
}

/// Why a clone URL is not accepted, or None when it is (or is still empty) (Git.cloneURLProblem).
pub fn clone_url_problem(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    if !(url.starts_with("https://") || url.starts_with("git@") || url.starts_with("ssh://")) {
        return Some("Use an HTTPS or SSH Git URL (https://…, git@…, ssh://…).".into());
    }
    if url.chars().any(char::is_whitespace) {
        return Some("Remove spaces from the URL.".into());
    }
    None
}

/// A new, unique folder for a clone under `parent`.
pub fn clone_destination(parent: &str) -> String {
    let prefix: String = Uuid::new_v4().simple().to_string().to_uppercase().chars().take(8).collect();
    Path::new(parent).join(format!("stirro-clone-{prefix}")).to_string_lossy().into_owned()
}

/// `git clone` arguments: the transfer stops if it stays below 1 KB/s for a minute.
pub fn clone_args<'a>(url: &'a str, destination: &'a str) -> Vec<&'a str> {
    vec!["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60", "clone", "--", url, destination]
}

/// `git fetch --prune` arguments for `root`, with the same stall limit as clone.
pub fn fetch_args(root: &str) -> Vec<&str> {
    vec!["-C", root, "-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60", "fetch", "--prune"]
}

/// Commits on HEAD that its upstream does not have, or None without an upstream.
pub fn unpushed_count(path: &str) -> Option<usize> {
    run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"], path).ok()?;
    run(&["rev-list", "--count", "@{u}..HEAD"], path).ok()?.trim().parse().ok()
}

/// Work in a worktree that is not on its base yet, for the sidebar (DiffSummary).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffSummary {
    pub dirty: bool,
    pub additions: usize,
    pub deletions: usize,
    pub has_line_counts: bool,
    /// Commits since the base.
    pub ahead: usize,
}

/// What a worktree is compared with: the repository's main checkout and the configured base reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub root: String,
    pub reference: String,
}

/// The commit where the worktree at `path` left its base, or None when there is nothing to compare
/// with. The base is the configured reference; for "HEAD" it is the main checkout's commit, and for
/// the main checkout itself its upstream.
pub fn base_commit(path: &str, base: &Base) -> Option<String> {
    let commit = |reference: &str, at: &str| run(&["rev-parse", "--verify", "--quiet", &format!("{reference}^{{commit}}")], at).ok();
    if base.reference.starts_with('-') || base.reference.is_empty() {
        return None;
    }
    let target = match (path == base.root, base.reference.as_str()) {
        (true, "HEAD") => commit("@{upstream}", path)?,
        (_, reference) => commit(reference, &base.root)?,
    };
    let found = run(&["merge-base", target.trim(), "HEAD"], path).ok()?.trim().to_string();
    (!found.is_empty()).then_some(found)
}

/// The summary of `path`, or None when it is clean and level with its base, or unreadable.
/// `line_counts` adds the changed lines, new files included.
pub fn diff_summary(path: &str, line_counts: bool, base: Option<&Base>) -> Option<DiffSummary> {
    let status = run(&["status", "--porcelain", "-z"], path).ok()?;
    let mut summary = DiffSummary { dirty: !status.is_empty(), ..DiffSummary::default() };
    if let Some(commit) = base.and_then(|base| base_commit(path, base)) {
        summary.ahead = run(&["rev-list", "--count", &format!("{commit}..HEAD")], path).ok().and_then(|count| count.trim().parse().ok()).unwrap_or(0);
    }
    if summary.dirty && line_counts {
        if let Ok(numstat) = run(&["diff", "--numstat", "--no-color", "HEAD", "--"], path) {
            let (additions, deletions) = crate::diff::numstat_totals(&numstat);
            let new = if status.split('\0').any(|entry| entry.starts_with("?? ")) { untracked_diff(path).1 } else { 0 };
            summary = DiffSummary { additions: additions + new, deletions, has_line_counts: true, ..summary };
        }
    }
    (summary.dirty || summary.ahead > 0).then_some(summary)
}

/// Limits for showing new files: their number, one file's size and the size of all together.
const MAX_NEW_FILES: usize = 500;
const MAX_NEW_FILE_BYTES: u64 = 1_000_000;
const MAX_NEW_BYTES: u64 = 5_000_000;

/// New files that are not in the index as `git diff` text (which leaves them out), and their number
/// of lines. Files over the limits, folders and special files are left out; links show their target.
pub fn untracked_diff(path: &str) -> (String, usize) {
    let listed = run(&["ls-files", "--others", "--exclude-standard", "-z"], path).unwrap_or_default();
    let (mut text, mut lines, mut total) = (String::new(), 0, 0);
    for name in listed.split('\0').filter(|name| !name.is_empty() && !name.ends_with('/')).take(MAX_NEW_FILES) {
        let file = Path::new(path).join(name);
        let Ok(meta) = fs::symlink_metadata(&file) else { continue };
        let link = meta.file_type().is_symlink();
        if !(link || meta.is_file()) || meta.len() > MAX_NEW_FILE_BYTES || total + meta.len() > MAX_NEW_BYTES {
            continue;
        }
        let content = if link { fs::read_link(&file).map(|target| target.as_os_str().as_encoded_bytes().to_vec()) } else { fs::read(&file) };
        let Ok(content) = content else { continue };
        total += meta.len();
        #[cfg(unix)]
        let executable = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o100 != 0;
        let mode = if link {
            "120000"
        } else if executable {
            "100755"
        } else {
            "100644"
        };
        let (section, count) = crate::diff::new_file_section(name, mode, &content);
        text.push_str(&section);
        lines += count;
    }
    (text, lines)
}

/// The Changes view's text: `git status --short` and, when asked, the diff against HEAD, or against
/// the base (committed and uncommitted work together), with new files at the end.
pub fn changes(path: &str, include_diff: bool, base: Option<&Base>) -> Result<(String, Option<String>), String> {
    let status = run(&["status", "--short"], path)?;
    if !include_diff {
        return Ok((status, None));
    }
    let from = match base {
        Some(base) => match base_commit(path, base) {
            Some(commit) => commit,
            None => return Ok((status, Some(NO_BASE.into()))),
        },
        None => "HEAD".to_string(),
    };
    let mut diff = run(&["diff", "--no-ext-diff", "--no-color", &from, "--"], path).unwrap_or_else(|_| "No commits yet.".into());
    let (new, _) = untracked_diff(path);
    if !new.is_empty() {
        // Without commits there is no diff to add to: the new files are the changes.
        diff = if diff.starts_with("diff --git") { format!("{}\n{new}", diff.trim_end_matches('\n')) } else { new };
    }
    Ok((status, Some(diff)))
}

/// Shown when "Since base" has nothing to compare with.
pub const NO_BASE: &str = "There is no base to compare with. Set a base reference in Settings, or push this branch so it has an upstream.";

/// The file browser's status index for `root` (empty outside a repository).
pub fn status_index(root: &str) -> crate::files::StatusIndex {
    let (Some(top), Ok(output)) = (toplevel(root), run(&["status", "--porcelain=v1", "-z", "--untracked-files=all"], root)) else {
        return crate::files::StatusIndex::default();
    };
    crate::files::StatusIndex::new(&top, &crate::files::parse_status(&output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clone_urls_must_be_https_or_ssh_without_spaces() {
        assert_eq!(clone_url_problem(""), None);
        assert_eq!(clone_url_problem("git@github.com:o/r.git"), None);
        assert!(clone_url_problem("http://example.test/r").is_some_and(|p| p.starts_with("Use an HTTPS")));
        assert_eq!(clone_url_problem("https://x/ y").as_deref(), Some("Remove spaces from the URL."));
        assert!(clone_destination("/tmp").starts_with("/tmp/stirro-clone-"));
    }

    #[test]
    fn porcelain_output_gives_paths_and_branches() {
        let output = "worktree /r\0HEAD abc\0branch refs/heads/main\0\0worktree /r/.stirro-worktrees/r/x\0HEAD def\0detached\0";
        assert_eq!(
            parse_porcelain(output),
            vec![Worktree { path: "/r".into(), branch: "main".into() }, Worktree { path: "/r/.stirro-worktrees/r/x".into(), branch: "detached HEAD".into() },]
        );
    }
}
