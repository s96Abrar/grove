//! Port of Sources/Grove/AgentPrompt.swift. Recognises a terminal program that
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
    c == '\t'
        || matches!(
            c,
            ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
        )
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

pub fn is_busy(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("esc to interrupt") || lower.contains("ctrl+c to interrupt") || lower.contains("ctrl-c to interrupt")
}

pub fn is_prompt(line: &str) -> bool {
    let lower = line.to_lowercase();
    if yes_no().is_match(&lower) {
        return true;
    }
    if lower.ends_with('?')
        && ["do you want to", "would you like to", "allow ", "approve ", "proceed", "continue"]
            .iter()
            .any(|opening| lower.starts_with(opening))
    {
        return true;
    }
    if ["press enter to", "press return to", "waiting for your approval", "waiting for your input"]
        .iter()
        .any(|phrase| lower.contains(phrase))
    {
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
