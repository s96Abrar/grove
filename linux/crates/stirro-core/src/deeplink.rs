//! `stirro://` links (the Mac's Workspace.handleURL), used by `scripts/stirro`
//! and the desktop file's URL handler. Parsing only: adding a folder that is
//! not in the workspace, or creating a worktree, is confirmed by the user.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Select a known worktree, re-add a known root, or ask to add a new folder.
    Open { path: String },
    /// Select a worktree.
    Select { path: String },
    /// New tab in `path` (or the selected worktree).
    NewTab { path: Option<String> },
    /// Split the active tab: `vertical` means left / right.
    Split { path: Option<String>, vertical: bool },
    /// Ask to create a worktree from `path` (or the selected worktree).
    NewWorktree { branch: String, path: Option<String> },
}

/// Decodes %XX escapes. '+' stays '+', as Foundation's URLComponents reads it.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(value) = hex {
                output.push(value);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

/// Encodes a query value (RFC 3986 unreserved characters and '/' are kept).
pub fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Parses a `stirro://action?key=value` link. Unknown actions and missing values are errors.
pub fn parse(url: &str) -> Result<Link, String> {
    let rest = url.strip_prefix("stirro://").or_else(|| url.strip_prefix("grove://")).ok_or("Not a Stirro link (it must start with stirro://).")?;
    let (action, query) = rest.split_once('?').unwrap_or((rest, ""));
    let action = action.trim_end_matches('/');
    let mut values = std::collections::BTreeMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        // The last value of a repeated key wins, as on the Mac.
        values.insert(percent_decode(key), percent_decode(value));
    }
    let path = values.get("path").cloned().filter(|path| !path.is_empty());
    if let Some(path) = &path {
        if !path.starts_with('/') {
            return Err("A Stirro link path must be absolute.".into());
        }
    }
    match action {
        "open" => path.map(|path| Link::Open { path }).ok_or_else(|| "stirro://open needs a path.".into()),
        "select" => path.map(|path| Link::Select { path }).ok_or_else(|| "stirro://select needs a path.".into()),
        "new-tab" => Ok(Link::NewTab { path }),
        "split" => Ok(Link::Split { path, vertical: values.get("direction").map(String::as_str) == Some("vertical") }),
        "new-worktree" => match values.get("branch").filter(|branch| !branch.is_empty()) {
            Some(branch) => Ok(Link::NewWorktree { branch: branch.clone(), path }),
            None => Err("stirro://new-worktree needs a branch.".into()),
        },
        _ => Err("Unknown Stirro URL action.".into()),
    }
}

/// Builds a link, for tests and the CLI.
pub fn build(action: &str, values: &[(&str, &str)]) -> String {
    let query: Vec<String> = values.iter().map(|(key, value)| format!("{key}={}", percent_encode(value))).collect();
    if query.is_empty() {
        format!("stirro://{action}")
    } else {
        format!("stirro://{action}?{}", query.join("&"))
    }
}

/// Lexically normalises an absolute path ("." and ".." removed), like Foundation's standardizedFileURL.
pub fn standardized(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_round_trip() {
        let url = build("open", &[("path", "/home/me/my repo é")]);
        assert_eq!(parse(&url), Ok(Link::Open { path: "/home/me/my repo é".into() }));
        assert_eq!(parse("grove://split?direction=vertical"), Ok(Link::Split { path: None, vertical: true }), "links made for Grove");
        assert_eq!(parse("stirro://split?direction=vertical"), Ok(Link::Split { path: None, vertical: true }));
        assert_eq!(parse("stirro://new-worktree?branch=a%2Bb&path=/r"), Ok(Link::NewWorktree { branch: "a+b".into(), path: Some("/r".into()) }));
        assert_eq!(parse("stirro://new-tab"), Ok(Link::NewTab { path: None }));
        assert!(parse("stirro://explode").is_err());
        assert!(parse("stirro://open?path=relative").is_err());
        assert!(parse("https://example.test").is_err());
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(standardized("/a/./b/../c/"), "/a/c");
    }
}
