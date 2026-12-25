//! What the window shows, decided without GTK: sidebar rows, notebook pages
//! and their split layouts, the toolbar, the title and the notices. stirro-gtk
//! only applies a `WindowState`.
use crate::git::DiffSummary;
use crate::state::{Id, SplitNode};
use crate::status::WorktreeStatus;
use crate::workspace::Workspace;
use std::path::Path;

/// A pull request badge: symbol, tone (a CSS class), number and the sentence for tooltips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    pub symbol: &'static str,
    pub tone: &'static str,
    pub number: i64,
    pub summary: String,
}

/// Whether Move Up and Move Down apply to a row. Both are off while searching, and so is dragging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    pub up: bool,
    pub down: bool,
}

/// One sidebar row. Structure (keys) decides rebuilds; labels update in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarRow {
    Heading {
        root: String,
        name: String,
        collapsed: bool,
        /// Worktrees listed under it (archived ones only while shown), whatever the search.
        count: usize,
        moves: Moves,
    },
    Worktree {
        path: String,
        branch: String,
        status: WorktreeStatus,
        selected: bool,
        pinned: bool,
        archived: bool,
        muted: bool,
        changes: Option<DiffSummary>,
        badge: Option<Badge>,
        compact: bool,
        moves: Moves,
        /// The repository's worktrees are in the user's own order (offer Reset Order).
        manual: bool,
    },
    /// "No worktrees match …" while searching.
    Empty { text: String },
}

impl SidebarRow {
    /// Identity of the row's place in the list: used to decide whether to rebuild.
    pub fn key(&self) -> String {
        match self {
            SidebarRow::Heading { root, .. } => format!("root:{root}"),
            SidebarRow::Worktree { path, .. } => format!("tree:{path}"),
            SidebarRow::Empty { .. } => "empty:".into(),
        }
    }

    /// Pango markup of the row's name: the repository, the branch (italic when archived) or the message.
    pub fn markup(&self) -> String {
        match self {
            SidebarRow::Heading { name, .. } => escape(name),
            SidebarRow::Worktree { branch, archived, .. } => {
                if *archived {
                    format!("<i>{}</i>", escape(branch))
                } else {
                    escape(branch)
                }
            }
            SidebarRow::Empty { text } => escape(text),
        }
    }

    /// The status mark before a branch and its CSS class (colour), or None for other rows.
    pub fn mark(&self) -> Option<(&'static str, &'static str)> {
        match self {
            SidebarRow::Worktree { status, .. } => Some((status.symbol(), status.css_class())),
            _ => None,
        }
    }

    /// The chip after a branch: "?" while waiting for input, "done" when an agent finished, "err" after a failure (the Mac's sidebar chips).
    pub fn chip(&self) -> Option<(&'static str, &'static str)> {
        match self {
            SidebarRow::Worktree { status: WorktreeStatus::AwaitingInput, .. } => Some(("?", "attention")),
            SidebarRow::Worktree { status: WorktreeStatus::Finished, .. } => Some(("done", "success")),
            SidebarRow::Worktree { status: WorktreeStatus::Failed, .. } => Some(("err", "error")),
            _ => None,
        }
    }

    /// Idle and ended worktrees are drawn in the quieter colour.
    pub fn quiet(&self) -> bool {
        matches!(self, SidebarRow::Worktree { status: WorktreeStatus::Idle | WorktreeStatus::Ended, selected: false, .. })
    }

    /// The number shown beside a repository heading.
    pub fn count(&self) -> Option<usize> {
        match self {
            SidebarRow::Heading { count, .. } => Some(*count),
            _ => None,
        }
    }

    /// The dim text after the branch: "+3 −1" (or "•" when compact or without line counts), then
    /// "↑2" for commits since the base.
    pub fn detail(&self) -> String {
        match self {
            SidebarRow::Worktree { changes: Some(summary), compact, .. } => {
                let changed = match summary {
                    DiffSummary { dirty: false, .. } => String::new(),
                    DiffSummary { has_line_counts: true, .. } if !compact => format!("+{} −{}", summary.additions, summary.deletions),
                    _ => "•".into(),
                };
                let ahead = if summary.ahead > 0 { format!("↑{}", summary.ahead) } else { String::new() };
                [changed, ahead].iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(" ")
            }
            _ => String::new(),
        }
    }

    /// The pull request badge text and its tone (a CSS class), or None without one.
    pub fn badge(&self) -> Option<(String, &'static str)> {
        match self {
            SidebarRow::Worktree { badge: Some(badge), .. } => Some((format!("{} #{}", badge.symbol, badge.number), badge.tone)),
            _ => None,
        }
    }

    pub fn tooltip(&self) -> String {
        match self {
            SidebarRow::Heading { root, .. } => format!("{root}\nClick to show or hide its worktrees. Right-click for more."),
            SidebarRow::Worktree { path, status, badge, .. } => {
                let mut text = format!("{path}\n{}", status.label());
                if let Some(badge) = badge {
                    text.push('\n');
                    text.push_str(&badge.summary);
                }
                text
            }
            SidebarRow::Empty { text } => text.clone(),
        }
    }

    pub fn accessible_label(&self) -> String {
        match self {
            SidebarRow::Heading { name, collapsed, .. } => {
                if *collapsed {
                    format!("{name}, collapsed")
                } else {
                    name.clone()
                }
            }
            SidebarRow::Worktree { branch, status, pinned, archived, muted, changes, badge, .. } => {
                let mut label = format!("{branch}, {}", status.label());
                if changes.is_some_and(|summary| summary.dirty) {
                    label.push_str(", uncommitted changes");
                }
                if let Some(ahead) = changes.map(|summary| summary.ahead).filter(|ahead| *ahead > 0) {
                    label.push_str(&format!(", {ahead} commit{} ahead of its base", if ahead == 1 { "" } else { "s" }));
                }
                if let Some(badge) = badge {
                    label.push_str(", ");
                    label.push_str(&badge.summary);
                }
                if *pinned {
                    label.push_str(", pinned");
                }
                if *archived {
                    label.push_str(", archived");
                }
                if *muted {
                    label.push_str(", notifications muted");
                }
                label
            }
            SidebarRow::Empty { text } => text.clone(),
        }
    }

    pub fn pinned(&self) -> bool {
        matches!(self, SidebarRow::Worktree { pinned: true, .. })
    }
}

/// True when two sidebars have the same rows in the same order (labels may still differ).
pub fn same_rows(current: &[SidebarRow], desired: &[SidebarRow]) -> bool {
    current.len() == desired.len() && current.iter().zip(desired).all(|(a, b)| a.key() == b.key())
}

/// A sidebar row being dragged: a repository's root or a worktree's path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraggedRow {
    Repository(String),
    Worktree(String),
}

impl DraggedRow {
    /// What dragging `row` moves; None for a message.
    pub fn from_row(row: &SidebarRow) -> Option<DraggedRow> {
        match row {
            SidebarRow::Heading { root, .. } => Some(DraggedRow::Repository(root.clone())),
            SidebarRow::Worktree { path, .. } => Some(DraggedRow::Worktree(path.clone())),
            SidebarRow::Empty { .. } => None,
        }
    }
}

/// Where a dragged row would land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    /// The row that shows the line, and whether the line is on its lower edge.
    pub line: usize,
    pub below: bool,
    /// The repository moved to, or the repository of the worktree moved to.
    pub root: String,
    /// The worktree moved to; None when a repository moves.
    pub tree: Option<String>,
}

/// Where `dragged` lands when it is dropped on row `over`, or None where it cannot be dropped. A
/// row lands below the one it is dropped on when it comes from above. A repository dragged over a
/// worktree counts as over that worktree's repository. Worktrees stay in their repository and
/// among the pinned or the unpinned ones.
pub fn landing(rows: &[SidebarRow], dragged: &DraggedRow, over: usize) -> Option<Landing> {
    let is_heading = |row: &SidebarRow| matches!(row, SidebarRow::Heading { .. });
    let heading = rows.get(..=over)?.iter().rposition(is_heading)?;
    let end = rows.iter().skip(heading + 1).position(is_heading).map_or(rows.len(), |next| heading + 1 + next);
    let SidebarRow::Heading { root, .. } = &rows[heading] else { return None };
    match dragged {
        DraggedRow::Repository(moved) => {
            let from = rows.iter().position(|row| matches!(row, SidebarRow::Heading { root, .. } if root == moved))?;
            let below = from < heading;
            (from != heading).then(|| Landing { line: if below { end - 1 } else { heading }, below, root: root.clone(), tree: None })
        }
        DraggedRow::Worktree(moved) => {
            let SidebarRow::Worktree { path, pinned, .. } = &rows[over] else { return None };
            let from = (heading + 1..end).find(|&index| matches!(&rows[index], SidebarRow::Worktree { path, .. } if path == moved))?;
            (from != over && rows[from].pinned() == *pinned).then(|| Landing { line: over, below: from < over, root: root.clone(), tree: Some(path.clone()) })
        }
    }
}

/// The last component of a path (the whole path when it has none).
pub fn display_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// `path` with the home folder shown as `~` (the Mac's `abbreviatingWithTildeInPath`).
pub fn abbreviate_home(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return path.to_string();
    }
    match path.strip_prefix(home) {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// "1 change" / "N changes" (the Changes view's summary).
pub fn change_count_label(count: usize) -> String {
    if count == 1 {
        "1 change".into()
    } else {
        format!("{count} changes")
    }
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    pub id: Id,
    pub name: String,
    /// The first pane (what a one-pane tab shows).
    pub pane: Id,
    pub panes: Vec<Id>,
    pub layout: SplitNode,
    pub script: Option<Id>,
    /// The rollup of the tab's panes, shown as a dot: orange only while waiting for input.
    pub status: WorktreeStatus,
}

/// The toolbar of the selected worktree.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Toolbar {
    /// The active tab runs a script: show Stop and Restart.
    pub script_tab: bool,
    /// Scripts for the Scripts menu: id, name and icon symbol.
    pub scripts: Vec<(Id, String, String)>,
    /// Plain folders have no Git: no Changes view, no new worktree.
    pub folder: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct WindowState {
    pub title: String,
    pub sidebar: Vec<SidebarRow>,
    /// One notebook per worktree path: its tabs and the active tab index.
    pub notebooks: Vec<(String, Vec<TabView>, Option<usize>)>,
    pub selected: Option<String>,
    /// Branch and full path of the selected worktree.
    pub header: Option<(String, String)>,
    /// The selected worktree's repository or folder name, for the header breadcrumb.
    pub breadcrumb: Option<String>,
    /// Lines of `git status --short` of the selected worktree (the Changes switch's count).
    pub changes: usize,
    /// Visible worktrees that failed or wait for input (the count beside the header's warning mark).
    pub attention: usize,
    pub toolbar: Toolbar,
    /// The sidebar is filtered: rows cannot be dragged.
    pub searching: bool,
    pub notice: Option<String>,
    pub persistent_notice: Option<String>,
    /// A running clone or fetch, shown with Cancel.
    pub progress: Option<String>,
}

/// What the sidebar shows, from the workspace and two display settings.
pub struct SidebarOptions {
    pub compact: bool,
    pub pull_requests: bool,
}

impl WindowState {
    pub fn build(workspace: &Workspace, options: &SidebarOptions) -> WindowState {
        let search = workspace.search.trim().to_lowercase();
        let mut sidebar = Vec::new();
        let mut matched = false;
        let roots = workspace.roots();
        for (place, root) in roots.iter().enumerate() {
            let name = display_name(root);
            // While searching, every repository is expanded so matches are visible.
            let collapsed = search.is_empty() && workspace.is_collapsed(root);
            let trees = workspace.visible_trees(root);
            let moves = Moves { up: search.is_empty() && place > 0, down: search.is_empty() && place + 1 < roots.len() };
            sidebar.push(SidebarRow::Heading { root: root.clone(), name, collapsed, count: trees.len(), moves });
            let manual = workspace.has_manual_order(root);
            let pins: Vec<bool> = trees.iter().map(|tree| workspace.saved.pinned.contains(&tree.path)).collect();
            for (place, tree) in trees.into_iter().enumerate() {
                if !search.is_empty() && !tree.branch.to_lowercase().contains(&search) {
                    continue;
                }
                matched = true;
                if collapsed {
                    continue;
                }
                let selected = workspace.selected.as_ref().is_some_and(|current| current.path == tree.path);
                let badge = options.pull_requests.then(|| workspace.pull_requests.get(&tree.path)).flatten().map(|summary| Badge {
                    symbol: summary.symbol(),
                    tone: summary.tone(),
                    number: summary.number,
                    summary: summary.summary(),
                });
                let pinned = pins[place];
                let moves =
                    Moves { up: search.is_empty() && place > 0 && pins[place - 1] == pinned, down: search.is_empty() && pins.get(place + 1) == Some(&pinned) };
                sidebar.push(SidebarRow::Worktree {
                    status: workspace.stable_status(&tree.path),
                    selected,
                    pinned,
                    archived: workspace.saved.archived.contains(&tree.path),
                    muted: workspace.is_muted(&tree.path),
                    changes: workspace.diff_stats.get(&tree.path).copied(),
                    badge,
                    compact: options.compact,
                    moves,
                    manual,
                    path: tree.path,
                    branch: tree.branch,
                });
            }
        }
        if !search.is_empty() && !matched {
            sidebar.push(SidebarRow::Empty { text: format!("No worktrees match “{}”.", workspace.search.trim()) });
        }
        let notebooks = workspace
            .saved
            .tabs
            .iter()
            .map(|(path, tabs)| {
                let views = tabs
                    .iter()
                    .filter_map(|tab| {
                        Some(TabView {
                            id: tab.id,
                            name: tab.name.clone(),
                            pane: tab.panes.first()?.id,
                            panes: tab.panes.iter().map(|pane| pane.id).collect(),
                            layout: tab.effective_layout()?,
                            script: tab.script_id,
                            status: workspace.tab_status(tab.id),
                        })
                    })
                    .collect();
                let active = workspace.active_tab_id(path).and_then(|id| tabs.iter().position(|tab| tab.id == id));
                (path.clone(), views, active)
            })
            .collect();
        let toolbar = match &workspace.selected {
            Some(tree) => Toolbar {
                script_tab: workspace.active_tab(&tree.path).is_some_and(|tab| tab.script_id.is_some()),
                scripts: workspace.available_scripts().into_iter().map(|script| (script.id, script.name, script.icon)).collect(),
                folder: workspace.root_for(tree).is_some_and(|root| Workspace::is_folder(&root)),
            },
            None => Toolbar::default(),
        };
        WindowState {
            title: workspace.title(),
            sidebar,
            notebooks,
            selected: workspace.selected.as_ref().map(|tree| tree.path.clone()),
            header: workspace.selected.as_ref().map(|tree| (tree.branch.clone(), tree.path.clone())),
            breadcrumb: workspace.selected.as_ref().and_then(|tree| workspace.root_for(tree)).map(|root| display_name(&root)),
            changes: if workspace.selected.is_some() { workspace.status_text.lines().filter(|line| !line.trim().is_empty()).count() } else { 0 },
            attention: workspace
                .roots()
                .iter()
                .flat_map(|root| workspace.visible_trees(root))
                .filter(|tree| workspace.stable_status(&tree.path).needs_attention())
                .count(),
            toolbar,
            searching: !search.is_empty(),
            notice: workspace.notice.clone().or_else(|| workspace.background_error.clone()),
            persistent_notice: workspace.persistent_notice.clone(),
            progress: workspace.progress.clone(),
        }
    }
}

impl From<&Workspace> for WindowState {
    fn from(workspace: &Workspace) -> WindowState {
        WindowState::build(workspace, &SidebarOptions { compact: false, pull_requests: false })
    }
}

/// A change to a notebook's pages, applied in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageOp {
    /// Remove the page at this index (indices are valid when applied in order).
    Remove(usize),
    /// Append the page of this tab.
    Append(Id),
}

/// Removes pages that are no longer wanted (last first), then appends missing ones.
pub fn plan_pages(current: &[Id], desired: &[Id]) -> Vec<PageOp> {
    let mut ops: Vec<PageOp> = (0..current.len()).rev().filter(|&index| !desired.contains(&current[index])).map(PageOp::Remove).collect();
    let remaining: Vec<Id> = current.iter().filter(|id| desired.contains(id)).copied().collect();
    ops.extend(desired.iter().filter(|id| !remaining.contains(id)).map(|id| PageOp::Append(*id)));
    ops
}

/// Where each existing page must move so the notebook follows `desired` (after `plan_pages`).
pub fn reorder(current: &[Id], desired: &[Id]) -> Vec<(Id, usize)> {
    desired.iter().enumerate().filter(|(index, id)| current.get(*index) != Some(id)).map(|(index, id)| (*id, index)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_row(branch: &str) -> SidebarRow {
        SidebarRow::Worktree {
            path: "/r/a".into(),
            branch: branch.into(),
            status: WorktreeStatus::AwaitingInput,
            selected: false,
            pinned: false,
            archived: false,
            muted: false,
            changes: None,
            badge: None,
            compact: false,
            moves: Moves::default(),
            manual: false,
        }
    }

    fn sidebar_rows() -> Vec<SidebarRow> {
        let heading = |root: &str| SidebarRow::Heading { root: root.into(), name: root.into(), collapsed: false, count: 0, moves: Moves::default() };
        let tree = |path: &str, pin: bool| {
            let mut row = tree_row(path);
            if let SidebarRow::Worktree { path: own, pinned, .. } = &mut row {
                *own = path.into();
                *pinned = pin;
            }
            row
        };
        // web: a pinned one, then two; api: collapsed; docs: one.
        vec![heading("web"), tree("w/main", true), tree("w/a", false), tree("w/b", false), heading("api"), heading("docs"), tree("d/main", false)]
    }

    #[test]
    fn a_dragged_worktree_stays_in_its_repository_and_group() {
        let rows = sidebar_rows();
        let at = |path: &str, over: usize| landing(&rows, &DraggedRow::Worktree(path.into()), over);
        let to = |line: usize, below: bool, tree: &str| Some(Landing { line, below, root: "web".into(), tree: Some(tree.into()) });
        assert_eq!(at("w/a", 3), to(3, true, "w/b"), "down: below the target");
        assert_eq!(at("w/b", 2), to(2, false, "w/a"), "up: above the target");
        assert_eq!(at("w/a", 2), None, "on itself");
        assert_eq!(at("w/a", 1), None, "a pinned worktree");
        assert_eq!(at("w/main", 2), None, "a pinned worktree over an unpinned one");
        assert_eq!(at("w/a", 0), None, "a heading");
        assert_eq!(at("w/a", 6), None, "another repository");
        assert_eq!(at("w/a", 99), None, "past the end");
        assert_eq!(at("gone", 2), None, "a worktree that is no longer listed");
    }

    #[test]
    fn a_dragged_repository_moves_past_whole_sections() {
        let rows = sidebar_rows();
        let at = |root: &str, over: usize| landing(&rows, &DraggedRow::Repository(root.into()), over);
        let to = |line: usize, below: bool, root: &str| Some(Landing { line, below, root: root.into(), tree: None });
        assert_eq!(at("web", 5), to(6, true, "docs"), "the line is under the section, not under its heading");
        assert_eq!(at("web", 4), to(4, true, "api"), "a collapsed section is its heading");
        assert_eq!(at("docs", 3), to(0, false, "web"), "over a worktree counts as over its repository");
        assert_eq!(at("web", 2), None, "over its own section");
        assert_eq!(DraggedRow::from_row(&rows[1]), Some(DraggedRow::Worktree("w/main".into())));
        assert_eq!(DraggedRow::from_row(&SidebarRow::Empty { text: String::new() }), None);
    }

    #[test]
    fn home_is_abbreviated_only_at_a_component_boundary() {
        assert_eq!(abbreviate_home("/home/ana/src/app", "/home/ana"), "~/src/app");
        assert_eq!(abbreviate_home("/home/ana", "/home/ana/"), "~");
        assert_eq!(abbreviate_home("/home/anabel/x", "/home/ana"), "/home/anabel/x");
        assert_eq!(abbreviate_home("/srv/x", ""), "/srv/x");
        assert_eq!(change_count_label(1), "1 change");
        assert_eq!(change_count_label(0), "0 changes");
    }

    #[test]
    fn page_plan_removes_then_appends() {
        let (a, b, c, d) = (Id::new(), Id::new(), Id::new(), Id::new());
        assert_eq!(plan_pages(&[a, b, c], &[a, c, d]), vec![PageOp::Remove(1), PageOp::Append(d)]);
        assert_eq!(plan_pages(&[a], &[a]), Vec::<PageOp>::new());
        assert_eq!(reorder(&[a, b], &[b, a]), vec![(b, 0), (a, 1)]);
    }

    #[test]
    fn rows_compare_by_key_and_escape_markup() {
        let row = tree_row("a<b");
        assert!(row.markup().contains("a&lt;b"));
        assert_eq!(row.accessible_label(), "a<b, Awaiting input");
        assert_eq!(row.chip(), Some(("?", "attention")));
        assert!(!row.quiet());
        let changed = tree_row("other");
        assert!(same_rows(std::slice::from_ref(&row), std::slice::from_ref(&changed)));
        assert!(!same_rows(std::slice::from_ref(&row), &[]));
    }

    #[test]
    fn details_and_badges_describe_the_worktree() {
        let summary = DiffSummary { dirty: true, additions: 3, deletions: 1, has_line_counts: true, ahead: 2 };
        let badge = Badge { symbol: "✓", tone: "tone-success", number: 7, summary: "Pull request #7, checks passing.".into() };
        let row = SidebarRow::Worktree {
            path: "/r/a".into(),
            branch: "a".into(),
            status: WorktreeStatus::Idle,
            selected: false,
            pinned: true,
            archived: false,
            muted: false,
            changes: Some(summary),
            badge: Some(badge),
            compact: false,
            moves: Moves::default(),
            manual: false,
        };
        assert_eq!(row.detail(), "+3 −1 ↑2");
        assert_eq!(row.badge(), Some(("✓ #7".to_string(), "tone-success")));
        assert_eq!(row.mark(), Some(("•", "status-idle")));
        assert!(row.chip().is_none());
        assert_eq!(row.accessible_label(), "a, Idle, uncommitted changes, 2 commits ahead of its base, Pull request #7, checks passing., pinned");
    }
}
