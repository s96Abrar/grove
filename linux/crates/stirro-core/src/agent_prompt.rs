//! Port of Sources/Stirro/AgentPrompt.swift. Recognises a terminal program that
//! waits for the user, from the bottom rows of its visible screen. Pure text
//! matching: nothing is stored or sent.
use regex::Regex;
use std::sync::OnceLock;

/// How many bottom rows callers should pass in (the Mac uses the same).
pub const ROWS_TO_SCAN: usize = 12;

/// Box-drawing borders agents draw around dialogs, plus the no-break space.
const BORDER: &str = "│┃║|╭╮╰╯┌┐└┘─━═▌▐\u{00A0}";

/// Swift `CharacterSet.whitespaces`: tab and the Unicode Zs category.
fn is_whitespace(c: char) -> bool {
    c == '\t' || matches!(c, ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// `rows` are visible screen rows, top to bottom.
pub fn awaits_input(rows: &[String]) -> bool {
    let lines: Vec<String> = rows.iter().map(|row| normalize(row)).filter(|line| !line.is_empty()).collect();
    let Some(last) = lines.last() else { return false };
    let tail = &lines[lines.len().saturating_sub(8)..];
    // Agents show an interrupt hint while they are still working.
    if tail.iter().any(|line| is_busy(line)) {
        return false;
    }
    if is_secret_prompt(last) || agent_asks(rows) {
        return true;
    }
    // A shell prompt below the text means the program already finished.
    if !is_prompt(last) && looks_like_shell_prompt(last) {
        return false;
    }
    tail.iter().any(|line| is_prompt(line))
}

/// Trims whitespace and the box-drawing borders around a row.
pub fn normalize(row: &str) -> String {
    row.trim_matches(|c: char| is_whitespace(c) || BORDER.contains(c)).to_string()
}

/// Whether an agent on these rows says it is working (it offers a key to interrupt it).
pub fn is_working(rows: &[String]) -> bool {
    rows.iter().any(|row| is_busy(row))
}

pub fn is_busy(line: &str) -> bool {
    let lower = line.to_lowercase();
    // "(esc to cancel, 12s)" is Gemini working; "Esc to cancel" alone is how a dialog is closed.
    ["esc to interrupt", "ctrl+c to interrupt", "ctrl-c to interrupt", "esc interrupt", "ctrl+c to stop", "(esc to cancel, "]
        .iter()
        .any(|hint| lower.contains(hint))
}

/// The last line asks for a password, a passphrase, a login name or a host key confirmation.
pub fn is_secret_prompt(line: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(\[sudo\] )?(password|passphrase|enter passphrase|enter password|username|verification code)\b[^:]*(:|: )$|^(username|password) for '.+':$|^\S+'s password:$|^\[sudo\] password for [^:]+:$|\(yes/no/\[fingerprint\]\)\?$|^please type 'yes', 'no' or the fingerprint:$")
            .expect("valid pattern")
    })
    .is_match(&line.to_lowercase())
}

/// Where an agent's empty or half-written input field is: a "❯", "›" or ">" row under a drawn border,
/// or one above a footer that agents show. A shell prompt has neither.
fn input_field(rows: &[String]) -> Option<usize> {
    let index = rows.iter().rposition(|row| {
        let line = normalize(row);
        let mut chars = line.chars();
        chars.next().is_some_and(|c| "❯›>".contains(c)) && chars.next().is_none_or(is_whitespace) && !choice().is_match(&line)
    })?;
    let border = |row: &String| row.chars().filter(|c| "─━═".contains(*c)).count() >= 10 && normalize(row).is_empty();
    let above = rows[..index].iter().rev().find(|row| !row.trim().is_empty()).is_some_and(border);
    let footer = rows[index + 1..].iter().any(|row| {
        let lower = row.to_lowercase();
        lower.contains("? for shortcuts") || lower.contains("context left")
    });
    (above || footer).then_some(index)
}

/// An agent stopped with a question in plain text above its input field, or at a usage limit.
fn agent_asks(rows: &[String]) -> bool {
    let Some(index) = input_field(rows) else { return false };
    let above: Vec<String> = rows[..index].iter().map(|row| normalize(row)).filter(|line| !line.is_empty()).collect();
    let question = above.last().is_some_and(|line| line.ends_with(['?', '？']) && line.chars().any(char::is_alphabetic));
    question || rows.iter().any(|row| usage_limit().is_match(&row.to_lowercase()))
}

fn usage_limit() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(usage|session|weekly|5-hour|rate) limit (reached|exceeded|hit)|(hit|reached) your ([a-z0-9-]+ )?limit").expect("valid pattern")
    })
}

/// How long an agent must be quiet before it counts as finished: it also pauses between steps.
pub const QUIET_MILLISECONDS: u64 = 2_000;

/// Follows one terminal: an agent that was working and has now been quiet for a moment is finished,
/// until the user looks at it or it works again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentActivity {
    worked: bool,
    quiet_since: Option<u64>,
    finished: bool,
}

impl AgentActivity {
    /// One sample at `now` (milliseconds). `viewed`: the user has this worktree in front of them. Returns whether it is finished.
    pub fn update(&mut self, now: u64, working: bool, awaiting: bool, viewed: bool) -> bool {
        if working || awaiting {
            *self = AgentActivity { worked: self.worked || working, quiet_since: None, finished: false };
        } else if self.worked {
            let since = *self.quiet_since.get_or_insert(now);
            if now.saturating_sub(since) >= QUIET_MILLISECONDS {
                *self = AgentActivity { worked: false, quiet_since: None, finished: true };
            }
        }
        if viewed {
            self.finished = false;
        }
        self.finished
    }
}

pub fn is_prompt(line: &str) -> bool {
    let lower = line.to_lowercase();
    if yes_no().is_match(&lower) {
        return true;
    }
    if lower.ends_with('?')
        && ["do you want to", "would you like to", "allow ", "approve ", "proceed", "continue"].iter().any(|opening| lower.starts_with(opening))
    {
        return true;
    }
    if ["press enter to", "press return to", "waiting for your approval", "waiting for your input"].iter().any(|phrase| lower.contains(phrase)) {
        return true;
    }
    // A highlighted numbered choice, e.g. "❯ 1. Yes" or "› 2) No".
    choice().is_match(line)
}

/// zsh/bash/fish/starship prompts end with one of these marks.
pub fn looks_like_shell_prompt(line: &str) -> bool {
    if line.chars().count() > 200 {
        return false;
    }
    line.chars().last().is_some_and(|mark| "$%#❯➜λ".contains(mark))
}

fn yes_no() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // (y/n), [Y/n], (yes/no) at the end of the line, optionally followed by ? or :
    RE.get_or_init(|| Regex::new(r"[\[(]\s*y(?:es)?\s*/\s*n(?:o)?\s*[\])]\s*[?:]?$").expect("valid pattern"))
}

fn choice() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[❯›▶●➤]\s*\d+[.)]\s+\S").expect("valid pattern"))
}
