//! The command palette's matching (Sources/Stirro/PaletteSearch.swift) and
//! keyboard selection. The actions themselves are built by stirro-gtk.

/// Whether every character of `needle` appears in `haystack` in order, ignoring case.
pub fn matches(needle: &str, haystack: &str) -> bool {
    let haystack = haystack.to_lowercase();
    let mut remaining = haystack.chars();
    needle.to_lowercase().chars().all(|wanted| remaining.any(|candidate| candidate == wanted))
}

/// The next selection index after a key: Down/Up step and clamp, Home/End jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Down,
    Up,
    Home,
    End,
}

pub fn moved(selection: usize, count: usize, key: Move) -> usize {
    let last = count.saturating_sub(1);
    match key {
        Move::Down => (selection + 1).min(last),
        Move::Up => selection.saturating_sub(1),
        Move::Home => 0,
        Move::End => last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsequence_matching_ignores_case() {
        assert!(matches("ntt", "New terminal tab"));
        assert!(matches("", "anything"));
        assert!(!matches("tn", "nt"));
        assert_eq!(moved(0, 3, Move::Up), 0);
        assert_eq!(moved(2, 3, Move::Down), 2);
        assert_eq!(moved(1, 0, Move::End), 0);
    }
}
