//! What the window shows, decided without GTK: sidebar rows, notebook pages,
//! the title and the notices. grove-gtk only applies a `WindowState`.
use crate::state::Id;
use crate::status::WorktreeStatus;
use crate::workspace::Workspace;
use std::path::Path;

/// One sidebar row. Structure (keys) decides rebuilds; labels update in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarRow {
    Heading {
        root: String,
        name: String,
    },
    Worktree {
        path: String,
        branch: String,
        status: WorktreeStatus,
        selected: bool,
    },
}

impl SidebarRow {
    /// Identity of the row's place in the list: used to decide whether to rebuild.
    pub fn key(&self) -> String {
        match self {
            SidebarRow::Heading { root, .. } => format!("root:{root}"),
            SidebarRow::Worktree { path, .. } => format!("tree:{path}"),
        }
    }

    /// Pango markup: a coloured status mark, then the branch (or the repository name).
    pub fn markup(&self) -> String {
        match self {
            SidebarRow::Heading { name, .. } => format!("<b>{}</b>", escape(name)),
            SidebarRow::Worktree { branch, status, .. } => {
                let (mark, colour) = status_mark(*status);
                format!("<span foreground=\"{colour}\">{mark}</span> {}", escape(branch))
            }
        }
    }

    pub fn tooltip(&self) -> String {
        match self {
            SidebarRow::Heading { root, .. } => root.clone(),
            SidebarRow::Worktree { path, status, .. } => format!("{path}\n{}", status.label()),
        }
    }

    pub fn accessible_label(&self) -> String {
        match self {
            SidebarRow::Heading { name, .. } => name.clone(),
            SidebarRow::Worktree { branch, status, .. } => format!("{branch}, {}", status.label()),
        }
    }
}

/// True when two sidebars have the same rows in the same order (labels may still differ).
pub fn same_rows(current: &[SidebarRow], desired: &[SidebarRow]) -> bool {
    current.len() == desired.len() && current.iter().zip(desired).all(|(a, b)| a.key() == b.key())
}

fn status_mark(status: WorktreeStatus) -> (&'static str, &'static str) {
    match status {
        WorktreeStatus::AwaitingInput => ("?", "#f0a030"),
        WorktreeStatus::Failed => ("!", "#f06060"),
        WorktreeStatus::Completed => ("✓", "#7bd88f"),
        WorktreeStatus::Running => ("▶", "#b5e48c"),
        WorktreeStatus::Idle => ("•", "#888888"),
        WorktreeStatus::Ended => ("◦", "#888888"),
        WorktreeStatus::Starting => ("◌", "#888888"),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    pub id: Id,
    pub name: String,
    pub pane: Id,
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
    pub notice: Option<String>,
    pub persistent_notice: Option<String>,
}

impl From<&Workspace> for WindowState {
    fn from(workspace: &Workspace) -> WindowState {
        let mut sidebar = Vec::new();
        for root in workspace.roots() {
            let name = Path::new(root)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.clone());
            sidebar.push(SidebarRow::Heading { root: root.clone(), name });
            for tree in workspace.visible_trees(root) {
                let selected = workspace.selected.as_ref().is_some_and(|current| current.path == tree.path);
                sidebar.push(SidebarRow::Worktree {
                    status: workspace.stable_status(&tree.path),
                    path: tree.path,
                    branch: tree.branch,
                    selected,
                });
            }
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
                        })
                    })
                    .collect();
                let active = workspace.active_tab_id(path).and_then(|id| tabs.iter().position(|tab| tab.id == id));
                (path.clone(), views, active)
            })
            .collect();
        WindowState {
            title: workspace.title(),
            sidebar,
            notebooks,
            selected: workspace.selected.as_ref().map(|tree| tree.path.clone()),
            header: workspace.selected.as_ref().map(|tree| (tree.branch.clone(), tree.path.clone())),
            notice: workspace.notice.clone(),
            persistent_notice: workspace.persistent_notice.clone(),
        }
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
    let mut ops: Vec<PageOp> = (0..current.len())
        .rev()
        .filter(|&index| !desired.contains(&current[index]))
        .map(PageOp::Remove)
        .collect();
    let remaining: Vec<Id> = current.iter().filter(|id| desired.contains(id)).copied().collect();
    ops.extend(desired.iter().filter(|id| !remaining.contains(id)).map(|id| PageOp::Append(*id)));
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_plan_removes_then_appends() {
        let (a, b, c, d) = (Id::new(), Id::new(), Id::new(), Id::new());
        assert_eq!(plan_pages(&[a, b, c], &[a, c, d]), vec![PageOp::Remove(1), PageOp::Append(d)]);
        assert_eq!(plan_pages(&[a], &[a]), Vec::<PageOp>::new());
    }

    #[test]
    fn rows_compare_by_key_and_escape_markup() {
        let row = SidebarRow::Worktree {
            path: "/r/a".into(),
            branch: "a<b".into(),
            status: WorktreeStatus::AwaitingInput,
            selected: false,
        };
        assert!(row.markup().contains("a&lt;b"));
        assert_eq!(row.accessible_label(), "a<b, Awaiting input");
        let changed = SidebarRow::Worktree {
            path: "/r/a".into(),
            branch: "other".into(),
            status: WorktreeStatus::Idle,
            selected: true,
        };
        assert!(same_rows(std::slice::from_ref(&row), std::slice::from_ref(&changed)));
        assert!(!same_rows(std::slice::from_ref(&row), &[]));
    }
}
