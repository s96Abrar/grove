//! Port of Sources/Grove/Git.swift: worktree listing, guarded removal and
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

/// Refusals for removing `tree`: the main checkout, a lock, an unregistered
/// path, or uncommitted or untracked files. Nothing is changed.
pub fn validate_removal(tree: &Worktree, root: &str) -> Result<(), String> {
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
    if !run(&["status", "--porcelain", "--untracked-files=all", "--ignored"], &tree.path)?.is_empty() {
        return Err("This worktree has uncommitted files. Commit or move them before removing it.".into());
    }
    Ok(())
}

pub fn remove(tree: &Worktree, root: &str) -> Result<(), String> {
    validate_removal(tree, root)?;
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
    let mut chars = branch.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '-')) {
        return Some("Use letters, numbers, slashes, underscores or hyphens, starting with a letter or number.".into());
    }
    if branch.contains("//") || branch.ends_with('/') {
        return Some("Slashes must separate non-empty parts.".into());
    }
    None
}

/// Creates a branch and a checkout from `base_ref` under `<parent>/.grove-worktrees/<repository>/`.
/// Returns the new checkout's top-level path. A failed checkout is cleaned up; the branch is kept.
pub fn create(branch: &str, root: &str, base_ref: &str) -> Result<String, String> {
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
    let commit = run(&["rev-parse", "--verify", &format!("{base_ref}^{{commit}}")], root)?.trim().to_string();
    let root_path = Path::new(root);
    let name = root_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = root_path.parent().unwrap_or(Path::new("/")).join(".grove-worktrees").join(name);
    fs::create_dir_all(&parent).map_err(|error| error.to_string())?;
    let prefix: String = Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let destination = parent.join(format!("{prefix}-{}", branch.replace('/', "-")));
    if destination.exists() {
        return Err("The new checkout destination already exists.".into());
    }
    let destination_text = destination.to_string_lossy().into_owned();
    if let Err(failure) = run(&["worktree", "add", "-b", branch, &destination_text, &commit], root) {
        return Err(cleanup_failed_checkout(&failure, root, &destination, &destination_text));
    }
    run(&["rev-parse", "--show-toplevel"], &destination_text).map(|out| out.trim().to_string())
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
    Path::new(parent).join(format!("grove-clone-{prefix}")).to_string_lossy().into_owned()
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

/// Uncommitted work in a worktree, for the sidebar (DiffSummary).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffSummary {
    pub dirty: bool,
    pub additions: usize,
    pub deletions: usize,
    pub has_line_counts: bool,
}

/// The summary of `path`, or None when it is clean or unreadable. `line_counts` adds `git diff --numstat`.
pub fn diff_summary(path: &str, line_counts: bool) -> Option<DiffSummary> {
    let status = run(&["status", "--porcelain", "-z"], path).ok()?;
    if status.is_empty() {
        return None;
    }
    let mut summary = DiffSummary { dirty: true, ..DiffSummary::default() };
    if line_counts {
        if let Ok(numstat) = run(&["diff", "--numstat", "--no-color", "HEAD", "--"], path) {
            let (additions, deletions) = crate::diff::numstat_totals(&numstat);
            summary = DiffSummary { dirty: true, additions, deletions, has_line_counts: true };
        }
    }
    Some(summary)
}

/// The Changes view's text: `git status --short` and, when asked, the full diff against HEAD.
pub fn changes(path: &str, include_diff: bool) -> Result<(String, Option<String>), String> {
    let status = run(&["status", "--short"], path)?;
    if !include_diff {
        return Ok((status, None));
    }
    let diff = run(&["diff", "--no-ext-diff", "--no-color", "HEAD", "--"], path).unwrap_or_else(|_| "No commits yet.".into());
    Ok((status, Some(diff)))
}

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
        assert!(clone_destination("/tmp").starts_with("/tmp/grove-clone-"));
    }

    #[test]
    fn porcelain_output_gives_paths_and_branches() {
        let output = "worktree /r\0HEAD abc\0branch refs/heads/main\0\0worktree /r/.grove-worktrees/r/x\0HEAD def\0detached\0";
        assert_eq!(
            parse_porcelain(output),
            vec![Worktree { path: "/r".into(), branch: "main".into() }, Worktree { path: "/r/.grove-worktrees/r/x".into(), branch: "detached HEAD".into() },]
        );
    }
}
