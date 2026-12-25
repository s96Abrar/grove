//! Port of Sources/Stirro/PullRequestSummary.swift: what the sidebar badge
//! shows about a worktree's pull request, parsed from `gh pr view --json`.
//! Kept in memory only.
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const FIELDS: &str = "number,state,isDraft,mergeable,reviewDecision,statusCheckRollup,url";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Merged,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checks {
    None,
    Pending,
    Passing,
    Failing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub number: i64,
    pub state: State,
    pub is_draft: bool,
    pub checks: Checks,
    pub review_decision: Option<String>,
    pub mergeable: Option<String>,
    pub url: Option<String>,
}

/// Parses `gh pr view --json FIELDS` output; None when it is not a pull request object.
pub fn parse(data: &[u8]) -> Option<Summary> {
    let values: Value = serde_json::from_slice(data).ok()?;
    let object = values.as_object()?;
    let number = object.get("number")?.as_i64()?;
    let state = match object.get("state")?.as_str()? {
        "OPEN" => State::Open,
        "MERGED" => State::Merged,
        "CLOSED" => State::Closed,
        _ => return None,
    };
    let review = object.get("reviewDecision").and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_string);
    let rollup = object.get("statusCheckRollup").and_then(Value::as_array).cloned().unwrap_or_default();
    Some(Summary {
        number,
        state,
        is_draft: object.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
        checks: checks(&rollup),
        review_decision: review,
        mergeable: object.get("mergeable").and_then(Value::as_str).map(str::to_string),
        url: object.get("url").and_then(Value::as_str).map(str::to_string),
    })
}

/// CheckRun entries carry status/conclusion; StatusContext entries carry state.
pub fn checks(rollup: &[Value]) -> Checks {
    if rollup.is_empty() {
        return Checks::None;
    }
    const FAILED: [&str; 6] = ["FAILURE", "ERROR", "CANCELLED", "TIMED_OUT", "ACTION_REQUIRED", "STARTUP_FAILURE"];
    let mut pending = false;
    for check in rollup {
        let text = |key: &str| check.get(key).and_then(Value::as_str).unwrap_or("").to_uppercase();
        let (conclusion, state) = (text("conclusion"), text("state"));
        if FAILED.contains(&conclusion.as_str()) || FAILED.contains(&state.as_str()) {
            return Checks::Failing;
        }
        if let Some(status) = check.get("status").and_then(Value::as_str) {
            if status.to_uppercase() != "COMPLETED" {
                pending = true;
            }
        }
        if state == "PENDING" || state == "EXPECTED" {
            pending = true;
        }
    }
    if pending {
        Checks::Pending
    } else {
        Checks::Passing
    }
}

impl Summary {
    /// Whether the badge should stand out: something needs the author.
    pub fn needs_attention(&self) -> bool {
        self.state == State::Open
            && (self.checks == Checks::Failing
                || self.mergeable.as_deref() == Some("CONFLICTING")
                || self.review_decision.as_deref() == Some("CHANGES_REQUESTED"))
    }

    /// One plain sentence for tooltips and screen readers.
    pub fn summary(&self) -> String {
        match self.state {
            State::Merged => format!("Pull request #{} is merged.", self.number),
            State::Closed => format!("Pull request #{} is closed.", self.number),
            State::Open => {
                let mut parts = vec![format!("Pull request #{}{}", self.number, if self.is_draft { " (draft)" } else { "" })];
                match self.checks {
                    Checks::Failing => parts.push("checks failing".into()),
                    Checks::Pending => parts.push("checks running".into()),
                    Checks::Passing => parts.push("checks passing".into()),
                    Checks::None => {}
                }
                if self.mergeable.as_deref() == Some("CONFLICTING") {
                    parts.push("has merge conflicts".into());
                }
                match self.review_decision.as_deref() {
                    Some("APPROVED") => parts.push("approved".into()),
                    Some("CHANGES_REQUESTED") => parts.push("changes requested".into()),
                    Some("REVIEW_REQUIRED") => parts.push("review required".into()),
                    _ => {}
                }
                parts.join(", ") + "."
            }
        }
    }

    /// The badge symbol (the Mac's SF Symbol, as text).
    pub fn symbol(&self) -> &'static str {
        match self.state {
            State::Merged => "⇄",
            State::Closed => "×",
            State::Open if self.checks == Checks::Failing => "×",
            State::Open if self.needs_attention() => "!",
            State::Open if self.checks == Checks::Pending => "…",
            State::Open if self.is_draft => "✎",
            State::Open => "✓",
        }
    }

    /// The badge tone, a CSS class of the design palette (the Mac's badge colours).
    pub fn tone(&self) -> &'static str {
        match self.state {
            State::Merged => "tone-merged",
            State::Closed => "tone-muted",
            State::Open if self.checks == Checks::Failing => "tone-error",
            State::Open if self.needs_attention() => "tone-attention",
            State::Open if self.checks == Checks::Pending || self.is_draft => "tone-muted",
            State::Open => "tone-success",
        }
    }

    /// The URL to open, only when it is https.
    pub fn link(&self) -> Option<&str> {
        self.url.as_deref().filter(|url| url.starts_with("https://"))
    }
}

/// `gh pr view` exits non-zero both for "no pull request" and for real failures; only the first means none.
pub fn is_no_pull_request(output: &str) -> bool {
    output.to_lowercase().contains("no pull requests found")
}

/// Worktrees to look up now: named branches not checked within `interval`, never-checked
/// first, then oldest, at most `limit` (PullRequestSummary.due).
pub fn due(worktrees: &[(String, String)], checked: &BTreeMap<String, Instant>, now: Instant, interval: Duration, limit: usize) -> Vec<String> {
    let mut candidates: Vec<&(String, String)> = worktrees
        .iter()
        .filter(|(path, branch)| branch != "detached HEAD" && checked.get(path).is_none_or(|time| now.saturating_duration_since(*time) >= interval))
        .collect();
    // Stable sort: never-checked (None) sorts before any time, as Swift's distantPast does.
    candidates.sort_by_key(|(path, _)| checked.get(path).copied());
    candidates.into_iter().take(limit).map(|(path, _)| path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_pull_request_with_failing_checks_needs_attention() {
        let json = br#"{"number":12,"state":"OPEN","isDraft":false,"mergeable":"MERGEABLE","reviewDecision":"","statusCheckRollup":[{"status":"COMPLETED","conclusion":"FAILURE"}],"url":"https://github.com/o/r/pull/12"}"#;
        let summary = parse(json).expect("parses");
        assert_eq!(summary.checks, Checks::Failing);
        assert!(summary.needs_attention());
        assert_eq!(summary.summary(), "Pull request #12, checks failing.");
        assert_eq!(summary.link(), Some("https://github.com/o/r/pull/12"));
        assert!(parse(b"[]").is_none());
        assert!(is_no_pull_request("no pull requests found for branch \"x\""));
    }

    #[test]
    fn due_prefers_never_checked_then_oldest() {
        let now = Instant::now();
        let trees: Vec<(String, String)> = ["a", "b", "c", "d"].iter().map(|p| (p.to_string(), p.to_string())).collect();
        let mut checked = BTreeMap::new();
        checked.insert("a".to_string(), now - Duration::from_secs(400));
        checked.insert("b".to_string(), now - Duration::from_secs(10));
        checked.insert("c".to_string(), now - Duration::from_secs(900));
        assert_eq!(due(&trees, &checked, now, Duration::from_secs(300), 3), ["d", "c", "a"]);
    }
}
