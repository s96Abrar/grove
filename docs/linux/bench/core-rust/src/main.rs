use regex::Regex;
use std::{process::{Command, Stdio}, sync::LazyLock, time::Instant};
static YN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[(]\s*y(es)?\s*/\s*n(o)?\s*[\])]\s*[?:]?$").unwrap());
static CHOICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[❯›▶●➤]\s*\d+[.)]\s+\S").unwrap());
static BRANCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_/-]*$").unwrap());
const BORDER: &str = "│┃║|╭╮╰╯┌┐└┘─━═▌▐\u{00A0}";
fn normalize(r: &str) -> &str { r.trim_matches(|c: char| c == ' ' || c == '\t' || BORDER.contains(c)) }
fn is_busy(l: &str) -> bool { let l = l.to_lowercase(); l.contains("esc to interrupt") || l.contains("ctrl+c to interrupt") || l.contains("ctrl-c to interrupt") }
fn is_prompt(line: &str) -> bool {
    let lower = line.to_lowercase();
    if YN.is_match(&lower) { return true; }
    if lower.ends_with('?') { for o in ["do you want to", "would you like to", "allow ", "approve ", "proceed", "continue"] { if lower.starts_with(o) { return true; } } }
    if lower.contains("press enter to") || lower.contains("press return to") || lower.contains("waiting for your approval") || lower.contains("waiting for your input") { return true; }
    CHOICE.is_match(line)
}
fn looks_like_shell(l: &str) -> bool { l.chars().count() <= 200 && l.chars().last().map_or(false, |m| "$%#❯➜λ".contains(m)) }
fn awaits_input(rows: &[String]) -> bool {
    let lines: Vec<&str> = rows.iter().map(|r| normalize(r)).filter(|s| !s.is_empty()).collect();
    let Some(last) = lines.last() else { return false };
    let tail = &lines[lines.len().saturating_sub(8)..];
    if tail.iter().any(|l| is_busy(l)) { return false; }
    if !is_prompt(last) && looks_like_shell(last) { return false; }
    tail.iter().any(|l| is_prompt(l))
}
struct Worktree { _path: String, _branch: String }
fn parse(out: &str) -> Vec<Worktree> {
    let (mut res, mut cur, mut branch): (Vec<Worktree>, Option<String>, String) = (vec![], None, "detached HEAD".into());
    for f in out.split('\0') {
        if let Some(p) = f.strip_prefix("worktree ") { if let Some(c) = cur.take() { res.push(Worktree { _path: c, _branch: branch.clone() }); } cur = Some(p.into()); branch = "detached HEAD".into(); }
        else if let Some(b) = f.strip_prefix("branch refs/heads/") { branch = b.into(); }
    }
    if let Some(c) = cur { res.push(Worktree { _path: c, _branch: branch }); }
    res
}
fn branch_problem(b: &str) -> Option<&'static str> {
    if b.is_empty() { return None } if b.chars().count() > 100 { return Some("len") } if b.starts_with('-') { return Some("hyphen") }
    if !BRANCH.is_match(b) { return Some("chars") } if b.contains("//") || b.ends_with('/') { return Some("slash") } None
}
fn git_list(path: &str) -> usize {
    let o = Command::new("git").args(["-C", path, "worktree", "list", "--porcelain", "-z"]).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).output().unwrap();
    parse(&String::from_utf8_lossy(&o.stdout)).len()
}
fn bench(name: &str, n: u32, mut f: impl FnMut() -> usize) {
    f(); let t = Instant::now(); let mut acc = 0usize;
    for _ in 0..n { acc = acc.wrapping_add(std::hint::black_box(f())); }
    println!("{:<22} {:>10.2} µs/call (check {})", name, t.elapsed().as_nanos() as f64 / n as f64 / 1000.0, acc);
}
fn main() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let agent = s(&["", "╭──────────────────────────────────────────────╮", "│ Bash command                                 │", "│   npm install --save-dev typescript          │", "│ Do you want to proceed?                      │", "│ ❯ 1. Yes                                     │", "│   2. Yes, and don't ask again                │", "│   3. No, and tell Claude what to do          │", "╰──────────────────────────────────────────────╯", "", "", ""]);
    let mut shell: Vec<String> = (0..11).map(|i| format!("drwxr-xr-x  4 user staff  128 Nov 29 10:4{i} some-directory-name-{i}")).collect(); shell.push("user@host ~/src/stirro (main) $".into());
    let mut busy: Vec<String> = (0..10).map(|i| format!("  ⎿  Reading file Sources/Stirro/File{i}.swift…")).collect(); busy.push("✻ Thinking… (12s · esc to interrupt)".into()); busy.push("".into());
    let mut por = String::new(); for i in 0..20 { por += &format!("worktree /Users/me/src/.stirro-worktrees/stirro/abcd{i}-feature-{i}\0HEAD 0123456789abcdef0123456789abcdef01234567\0branch refs/heads/feature/{i}\0\0"); }
    let repo = std::env::args().nth(1).unwrap();
    bench("prompt-agent-screen", 20000, || awaits_input(&agent) as usize);
    bench("prompt-shell-screen", 20000, || awaits_input(&shell) as usize);
    bench("prompt-busy-screen", 20000, || awaits_input(&busy) as usize);
    bench("parse-20-worktrees", 20000, || parse(&por).len());
    bench("branch-name-check", 20000, || branch_problem("feature/linux-support").is_none() as usize);
    bench("git-worktree-list", 200, || git_list(&repo));
}
