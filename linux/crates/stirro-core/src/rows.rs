//! Screen rows for prompt detection without tmux: VTE text re-wrapped to the
//! column count (soft-wrapped lines become separate rows).

/// Splits `text` into rows no wider than `columns`, then keeps the bottom `rows`.
pub fn rewrap(text: &str, columns: usize, rows: usize) -> Vec<String> {
    let columns = columns.max(1);
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let mut current = String::new();
        let mut width = 0;
        for c in line.chars() {
            let w = cell_width(c);
            if width + w > columns {
                out.push(std::mem::take(&mut current));
                width = 0;
            }
            current.push(c);
            width += w;
        }
        out.push(current);
    }
    while out.last().is_some_and(|row| row.is_empty()) && out.len() > rows {
        out.pop();
    }
    bottom(out, rows)
}

/// The rows a prompt scan reads: up to `count` rows ending at the last row
/// that has text, so blank rows below the cursor do not push a prompt out of
/// the window. Only the Linux preview scans this way; the Mac scans the bottom
/// 12 screen rows (see docs/LINUX.md, "Known gaps and differences").
pub fn scan_window(rows: &[String], count: usize) -> Vec<String> {
    let end = rows.iter().rposition(|row| !row.trim().is_empty()).map_or(0, |index| index + 1);
    let start = end.saturating_sub(count);
    rows[start..end].to_vec()
}

/// The last `rows` entries, padded with "" at the top to exactly `rows`.
pub fn bottom(mut all: Vec<String>, rows: usize) -> Vec<String> {
    if all.len() > rows {
        all.drain(..all.len() - rows);
    }
    let mut padded = vec![String::new(); rows - all.len()];
    padded.extend(all);
    padded
}

/// Approximate terminal cell width: East Asian wide and emoji ranges take two cells.
fn cell_width(c: char) -> usize {
    let v = c as u32;
    let wide = matches!(
        v,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD
    );
    if wide {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrap_splits_soft_wrapped_lines_by_width() {
        assert_eq!(rewrap("abcdef\nxy", 4, 3), vec!["abcd", "ef", "xy"]);
        assert_eq!(rewrap("漢字", 3, 2), vec!["漢", "字"]);
    }

    fn screen(rows: usize, at: &[(usize, &str)]) -> Vec<String> {
        let mut screen = vec![String::new(); rows];
        for (index, text) in at {
            screen[*index] = text.to_string();
        }
        screen
    }

    #[test]
    fn a_prompt_near_the_top_of_a_fresh_tab_is_detected() {
        let rows = screen(40, &[(1, "Continue? [y/N] ")]);
        let window = scan_window(&rows, crate::agent_prompt::ROWS_TO_SCAN);
        assert!(crate::agent_prompt::awaits_input(&window));
    }

    #[test]
    fn a_prompt_with_thirty_lines_of_output_after_it_is_not_detected() {
        let mut lines: Vec<String> = vec!["Continue? [y/N] ".into()];
        lines.extend((0..30).map(|n| format!("output line {n}")));
        let rows = bottom(lines, 40);
        let window = scan_window(&rows, crate::agent_prompt::ROWS_TO_SCAN);
        assert!(!crate::agent_prompt::awaits_input(&window));
    }

    #[test]
    fn a_shell_prompt_after_the_question_is_not_detected() {
        let rows = screen(40, &[(1, "Continue? [y/N] "), (2, "user@host:~$ ")]);
        let window = scan_window(&rows, crate::agent_prompt::ROWS_TO_SCAN);
        assert!(!crate::agent_prompt::awaits_input(&window));
    }

    #[test]
    fn bottom_pads_at_the_top() {
        assert_eq!(bottom(vec!["a".into(), "b".into()], 4), vec!["", "", "a", "b"]);
        assert_eq!(bottom(vec!["a".into(), "b".into(), "c".into()], 2), vec!["b", "c"]);
    }
}
