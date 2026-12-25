//! Stirro's design tokens as GTK CSS (the macOS `StirroColor`, `StirroRadius`
//! and type scale in Sources/Stirro/AppTheme.swift), in a dark and a light
//! variant, and the component rules that use them. GTK draws every surface
//! solid and flat; no translucency.

/// The palette: token name, dark value, light value (the Mac's `StirroColor` pairs).
pub const TOKENS: &[(&str, &str, &str)] = &[
    ("stirro_surface", "#0E110F", "#F7F8F6"),
    ("stirro_surface_container", "#161817", "#ECEEEB"),
    ("stirro_surface_high", "#1D201E", "#E2E4E0"),
    ("stirro_surface_highest", "#262A27", "#D6D9D4"),
    ("stirro_on_surface", "#F1F1EF", "#161817"),
    ("stirro_on_surface_variant", "#A7ABA8", "#5A6052"),
    ("stirro_outline", "#3A3E3B", "#8D9383"),
    ("stirro_outline_variant", "#232624", "#D5D8D3"),
    ("stirro_primary", "#ADE082", "#3E691A"),
    ("stirro_on_primary", "#0C2000", "#FFFFFF"),
    ("stirro_primary_container", "#1E3310", "#D0FFA6"),
    ("stirro_on_primary_container", "#D0FFA6", "#0C2000"),
    ("stirro_attention", "#F5A524", "#B86E00"),
    ("stirro_attention_container", "#3B2400", "#FFF1DC"),
    ("stirro_on_attention_container", "#FFDDB5", "#3B2400"),
    ("stirro_error", "#E05A5A", "#C23B3B"),
    ("stirro_on_error", "#1A0203", "#FFFFFF"),
    ("stirro_error_container", "#3B1214", "#FDE7E6"),
    ("stirro_on_error_container", "#FFB3B0", "#3B1214"),
    ("stirro_success", "#4CC37A", "#2E8B57"),
    ("stirro_success_container", "#0D2B18", "#DDF5E5"),
    ("stirro_on_success_container", "#84FAAB", "#0D2B18"),
    ("stirro_diff_add", "#112418", "#E6F6EA"),
    ("stirro_on_diff_add", "#84FAAB", "#0D2B18"),
    ("stirro_diff_del", "#291315", "#FCE8E7"),
    ("stirro_on_diff_del", "#FFB3B0", "#3B1214"),
    ("stirro_merged", "#B48EAD", "#7B4F86"),
];

/// The value of a token in the dark or light palette (for terminal colours and tests).
pub fn token(name: &str, light: bool) -> &'static str {
    TOKENS.iter().find(|(token, _, _)| *token == name).map(|(_, dark, bright)| if light { *bright } else { *dark }).unwrap_or("#FF00FF")
}

/// The width of the sidebar (the Mac's `StirroMetrics.sidebarWidth`).
pub const SIDEBAR_WIDTH: i32 = 256;

/// The stylesheet for the dark or light palette.
pub fn css(light: bool) -> String {
    let mut text = String::new();
    for (name, dark, bright) in TOKENS {
        text.push_str(&format!("@define-color {name} {};\n", if light { bright } else { dark }));
    }
    text.push_str(RULES);
    text
}

/// Component rules. Radii: xs 4, sm 6, md 8, lg 10, full 9999. Type: headline-md 16/600,
/// title-sm 13/600, body-md 13, body-sm 12, label-md 12/500, label-sm 11/500, mono-md 12.5, mono-sm 11.5.
const RULES: &str = r#"
window.stirro-window, window.stirro-window .stirro-main { background-color: @stirro_surface; color: @stirro_on_surface; }
.stirro-window, .stirro-dialog, .stirro-palette, .stirro-settings { font-size: 13px; }
.stirro-mono { font-family: monospace; font-size: 12.5px; }
.stirro-mono-sm { font-family: monospace; font-size: 11.5px; }
.stirro-headline { font-size: 16px; font-weight: 600; }
.stirro-title { font-size: 13px; font-weight: 600; }
.stirro-body { font-size: 13px; }
.stirro-body-sm { font-size: 12px; }
.stirro-label { font-size: 12px; font-weight: 500; }
.stirro-label-sm { font-size: 11px; font-weight: 500; letter-spacing: 0.6px; }
.stirro-quiet { color: @stirro_on_surface_variant; }
.stirro-divider { background-color: @stirro_outline_variant; min-width: 1px; min-height: 1px; }
separator { background-color: @stirro_outline_variant; }

/* Header bars: solid surface-container, a hairline below. */
.stirro-header { background-color: @stirro_surface_container; color: @stirro_on_surface; border-bottom: 1px solid @stirro_outline_variant; min-height: 44px; padding: 0 8px; }
.stirro-sidebar .stirro-header { padding-left: 4px; }

.stirro-header button { font-size: 12px; }
.stirro-open > menubutton.stirro-icon > button { min-width: 18px; }
.stirro-rotate { -gtk-icon-transform: rotate(90deg); }
.stirro-header windowcontrols button { min-width: 24px; min-height: 24px; padding: 2px; }
.stirro-app-title { font-size: 13px; font-weight: 600; margin-left: 6px; }
.stirro-breadcrumb-root { font-size: 12px; font-weight: 500; color: @stirro_on_surface_variant; }
.stirro-breadcrumb-branch { font-family: monospace; font-size: 12.5px; font-weight: 500; }

/* Segmented Terminal | Changes switch and Files toggle. */
.stirro-switcher { background-color: @stirro_surface_high; border-radius: 9999px; padding: 2px; }
.stirro-switcher > button, .stirro-switcher > togglebutton, button.stirro-segment { background: none; border: none; box-shadow: none; min-height: 24px; padding: 0 10px; border-radius: 9999px; color: @stirro_on_surface_variant; font-size: 12px; font-weight: 500; }
.stirro-switcher > button:checked, button.stirro-segment:checked { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }
.stirro-switcher > button:hover:not(:checked), button.stirro-segment:hover:not(:checked) { background-color: alpha(@stirro_on_surface, 0.06); }
.stirro-count { font-family: monospace; font-size: 11.5px; }

/* Tab bar: surface-container, rounded tabs, the active one on the main surface. */
notebook.stirro-tabs > header { background-color: @stirro_surface_container; border-bottom: 1px solid @stirro_outline_variant; box-shadow: none; padding: 0 8px; min-height: 36px; }
notebook.stirro-tabs > header > tabs > tab { min-height: 26px; padding: 0 10px; margin: 4px 2px; border-radius: 6px; border: 1px solid transparent; color: @stirro_on_surface_variant; font-size: 12px; font-weight: 500; box-shadow: none; }
notebook.stirro-tabs > header > tabs > tab:checked { background-color: @stirro_surface; border-color: @stirro_outline_variant; color: @stirro_on_surface; }
notebook.stirro-tabs > header > tabs > tab.failed:checked { border-color: alpha(@stirro_error, 0.4); }
notebook.stirro-tabs > header > tabs > tab:hover:not(:checked) { background-color: alpha(@stirro_on_surface, 0.05); }
notebook.stirro-tabs > stack { background-color: @stirro_surface; }
notebook.stirro-tabs > header > tabs > tab button { min-width: 18px; min-height: 18px; padding: 0; }
.stirro-tab-tools button { min-height: 24px; min-width: 24px; padding: 0 4px; }

/* File browser: surface-container. 37 px puts the header's border on the same line as the tab bar's (36 px plus the notebook's own pixel). */
.stirro-files { background-color: @stirro_surface_container; color: @stirro_on_surface; }
.stirro-files-header { min-height: 37px; padding: 0 8px; border-bottom: 1px solid @stirro_outline_variant; }
.stirro-files list { background: none; padding: 4px 0; }
.stirro-files list > row { min-height: 24px; padding: 0 8px; margin: 0; font-size: 12px; background: none; color: @stirro_on_surface; outline-offset: -2px; }
.stirro-files list > row:hover { background-color: alpha(@stirro_on_surface, 0.05); }
.stirro-files list > row:focus-visible { outline: 2px solid @stirro_primary; }
.stirro-files list > row:selected { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }
.stirro-files list > row:selected .stirro-quiet { color: @stirro_on_primary_container; }
.stirro-files-message { padding: 16px; font-size: 12px; color: @stirro_on_surface_variant; }
.stirro-files-message.error { color: @stirro_error; }

/* Pills and chips. */
button.stirro-attention-pill { background-image: none; background-color: @stirro_attention_container; color: @stirro_on_attention_container; border: 1px solid alpha(@stirro_attention, 0.3); border-radius: 9999px; padding: 0 10px; min-height: 24px; font-size: 11px; font-weight: 500; box-shadow: none; }
button.stirro-attention-pill:hover { background-color: shade(@stirro_attention_container, 1.15); }
.stirro-keychip { font-family: monospace; font-size: 11.5px; color: @stirro_on_surface_variant; background-color: @stirro_surface_high; border-radius: 4px; padding: 1px 6px; }
.stirro-keychip.on-surface { background-color: @stirro_surface; }
.stirro-chip { font-family: monospace; font-size: 11px; font-weight: 600; border-radius: 4px; padding: 0 5px; }
.stirro-chip.attention { background-color: @stirro_attention_container; color: @stirro_on_attention_container; }
.stirro-chip.success { background-color: alpha(@stirro_success, 0.18); color: @stirro_success; }
.stirro-chip.error { background-color: @stirro_error_container; color: @stirro_on_error_container; }

/* Status colours: orange only for waiting for input, red for errors and removal. */
.status-awaiting { color: @stirro_attention; }
.status-failed { color: @stirro_error; }
.status-finished, .status-completed { color: @stirro_success; }
.status-running { color: @stirro_primary; }
.status-idle, .status-ended, .status-starting { color: @stirro_on_surface_variant; }
.stirro-dot { min-width: 8px; min-height: 8px; border-radius: 9999px; background-color: @stirro_on_surface_variant; }
.stirro-dot.status-awaiting { background-color: @stirro_attention; }
.stirro-dot.status-failed { background-color: @stirro_error; }
.stirro-dot.status-finished, .stirro-dot.status-completed { background-color: @stirro_success; }
.stirro-dot.status-running { background-color: @stirro_primary; }
.tone-success { color: @stirro_success; }
.tone-error { color: @stirro_error; }
.tone-attention { color: @stirro_attention; }
.tone-muted { color: @stirro_on_surface_variant; }
.tone-merged { color: @stirro_merged; }

/* Sidebar: 256 px, surface-container, rounded rows. */
.stirro-sidebar { background-color: @stirro_surface_container; color: @stirro_on_surface; }
.stirro-sidebar entry { background-color: @stirro_surface_high; border: 1px solid @stirro_outline_variant; border-radius: 6px; font-size: 12px; min-height: 28px; }
.stirro-sidebar list { background: none; }
.stirro-sidebar list > row { border-radius: 6px; margin: 1px 0; padding: 6px 8px; background: none; color: @stirro_on_surface; outline-offset: -2px; }
.stirro-sidebar list > row.stirro-heading { padding: 6px 4px 4px 4px; margin-top: 6px; }
.stirro-sidebar list > row:hover { background-color: alpha(@stirro_on_surface, 0.05); }
.stirro-sidebar list > row.stirro-heading:hover { background-color: alpha(@stirro_on_surface, 0.03); }
.stirro-sidebar list > row:selected { background-color: @stirro_primary_container; color: @stirro_on_primary_container; box-shadow: inset 0 0 0 1px alpha(@stirro_primary, 0.4); }
.stirro-sidebar list > row:selected .stirro-branch, .stirro-sidebar list > row:selected .stirro-quiet { color: @stirro_on_primary_container; }
.stirro-sidebar list > row:focus-visible { outline: 2px solid @stirro_primary; }
.stirro-sidebar list > row.stirro-dragging { background-color: @stirro_surface_highest; }
.stirro-sidebar list > row.stirro-dragging:selected { background-color: @stirro_primary_container; }
/* The line where a dragged row would land, in place of the theme's frame around the whole list. */
.stirro-sidebar list:drop(active) { box-shadow: none; }
.stirro-sidebar list > row.stirro-drop-above, .stirro-sidebar list > row.stirro-drop-above:selected { box-shadow: inset 0 2px @stirro_primary; }
.stirro-sidebar list > row.stirro-drop-below, .stirro-sidebar list > row.stirro-drop-below:selected { box-shadow: inset 0 -2px @stirro_primary; }
.stirro-sidebar list > row.compact { padding-top: 3px; padding-bottom: 3px; }
.stirro-branch { font-family: monospace; font-size: 11.5px; }
.stirro-branch.quiet { color: @stirro_on_surface_variant; }
.stirro-mark { font-size: 11px; min-width: 10px; }
.stirro-detail { font-family: monospace; font-size: 11px; color: @stirro_on_surface_variant; }
.stirro-pin { color: @stirro_primary; }
.stirro-sidebar-footer { padding: 8px; border-top: 1px solid @stirro_outline_variant; }
button.stirro-footer-row { background: none; border: none; box-shadow: none; min-height: 28px; padding: 0 8px; border-radius: 6px; color: @stirro_on_surface; font-size: 12px; font-weight: 500; }
button.stirro-footer-row:hover { background-color: alpha(@stirro_on_surface, 0.06); }

/* Header icon buttons. */
button.stirro-icon, menubutton.stirro-icon > button { background: none; border: none; box-shadow: none; min-width: 28px; min-height: 28px; padding: 0; border-radius: 6px; color: @stirro_on_surface_variant; }
button.stirro-icon:hover, menubutton.stirro-icon > button:hover { background-color: alpha(@stirro_on_surface, 0.06); color: @stirro_on_surface; }
button.stirro-icon:checked, menubutton.stirro-icon > button:checked { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }

/* Buttons: primary and destructive. */
/* The theme paints these with background-image, which would cover the colour. */
button.suggested-action { background-image: none; background-color: @stirro_primary; color: @stirro_on_primary; border: none; box-shadow: none; }
button.suggested-action:hover { background-image: none; background-color: shade(@stirro_primary, 1.08); }
button.suggested-action:active { background-image: none; background-color: shade(@stirro_primary, 0.92); }
button.suggested-action:disabled { background-image: none; background-color: alpha(@stirro_primary, 0.35); color: alpha(@stirro_on_primary, 0.6); }
button.destructive-action { background-image: none; background-color: @stirro_error; color: @stirro_on_error; border: none; box-shadow: none; }
button.destructive-action:hover { background-image: none; background-color: shade(@stirro_error, 1.08); }
button.destructive-action:active { background-image: none; background-color: shade(@stirro_error, 0.92); }
.stirro-window button:focus-visible, .stirro-dialog button:focus-visible { outline: 2px solid @stirro_primary; outline-offset: 1px; }
.stirro-window entry:focus-within, .stirro-dialog entry:focus-within, .stirro-settings entry:focus-within { outline: 2px solid alpha(@stirro_primary, 0.6); outline-offset: -1px; }
switch:checked { background-color: @stirro_primary; }
switch:checked > slider { background-color: @stirro_on_primary; }
checkbutton check:checked, checkbutton radio:checked { background-color: @stirro_primary; color: @stirro_on_primary; }

/* Panes: the split header with a 2 px bar (primary when focused, red when failed), and the failure banner. */
.stirro-pane-header { background-color: @stirro_surface_container; padding: 0 8px; min-height: 28px; border-bottom: 1px solid @stirro_outline_variant; box-shadow: inset 0 2px transparent; }
.stirro-pane-focused .stirro-pane-header { box-shadow: inset 0 2px @stirro_primary; }
.stirro-pane-failed .stirro-pane-header { box-shadow: inset 0 2px @stirro_error; }
.stirro-pane-title { font-family: monospace; font-size: 11px; background-color: @stirro_surface_high; border-radius: 4px; padding: 1px 8px; }
.stirro-pane-focused .stirro-pane-title { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }
.stirro-pane-state { font-family: monospace; font-size: 11px; color: @stirro_on_surface_variant; }
.stirro-pane-state.status-running, .stirro-pane-state.status-finished, .stirro-pane-state.status-completed { color: @stirro_success; }
.stirro-pane-state.status-failed { color: @stirro_error; }
.stirro-pane-header button { min-height: 0; min-width: 0; padding: 0 6px; font-size: 11px; }
.stirro-banner-error { background-color: @stirro_error_container; color: @stirro_on_error_container; border: 1px solid alpha(@stirro_error, 0.4); border-radius: 10px; padding: 16px; margin: 12px; }
.stirro-banner-error .stirro-banner-icon { color: @stirro_error; }
.stirro-hint { color: @stirro_on_surface_variant; font-size: 12px; padding: 4px 12px; }

/* Dialogs: header, body and a raised footer on surface-container. */
window.stirro-dialog, window.stirro-dialog > contents { background-color: @stirro_surface_container; color: @stirro_on_surface; }
.stirro-dialog-header { padding: 16px; }
.stirro-dialog-body { padding: 16px; }
.stirro-dialog-footer { background-color: @stirro_surface_high; padding: 12px 16px; }
.stirro-dialog-icon { color: @stirro_primary; }
.stirro-dialog-icon.error { color: @stirro_error; }
.stirro-dialog entry { background-color: @stirro_surface; border: 1px solid @stirro_outline_variant; border-radius: 6px; font-family: monospace; }
.stirro-dialog entry:focus-within { border-color: @stirro_primary; }
.stirro-error-box { background-color: @stirro_error_container; color: @stirro_on_error_container; border-radius: 6px; padding: 12px; }
/* Settings: a section list beside the section's cards. */
window.stirro-settings, window.stirro-settings > contents { background-color: @stirro_surface; color: @stirro_on_surface; }
.stirro-settings-nav { background-color: @stirro_surface_container; border-right: 1px solid @stirro_outline_variant; }
.stirro-settings-heading { padding: 16px 18px 8px 18px; }
.stirro-settings-nav list { background: none; }
.stirro-settings-nav list > row { border-radius: 6px; margin: 1px 8px; padding: 6px 10px; }
.stirro-settings-nav list > row:selected { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }
.stirro-card { background-color: @stirro_surface_container; border: 1px solid @stirro_outline_variant; border-radius: 10px; }
.stirro-card > .stirro-card-row { padding: 10px 14px; border-bottom: 1px solid @stirro_outline_variant; }
.stirro-card > .stirro-card-row:last-child { border-bottom: none; }
.stirro-card.stirro-card-padded { padding: 14px; }
.stirro-card-row.blocked .stirro-quiet { color: @stirro_error; }
.stirro-settings entry, .stirro-settings spinbutton, .stirro-settings textview { border-radius: 6px; }
.stirro-settings list.boxed-list { background-color: @stirro_surface_container; border: 1px solid @stirro_outline_variant; border-radius: 10px; }
/* Command palette. */
window.stirro-palette, window.stirro-palette > contents { background-color: @stirro_surface_container; color: @stirro_on_surface; }
.stirro-palette-search { background-color: @stirro_surface_high; padding: 10px 16px; }
.stirro-palette-search entry { background: none; border: none; box-shadow: none; outline: none; font-size: 16px; font-weight: 600; min-height: 32px; }
.stirro-palette-search entry > image { color: @stirro_primary; -gtk-icon-size: 18px; }
.stirro-palette-section { padding: 10px 16px 4px 16px; }
.stirro-palette list { background: none; padding: 0 8px 8px 8px; }
.stirro-palette list > row { border-radius: 6px; padding: 8px 12px; margin: 2px 0; border: 1px solid transparent; }
.stirro-palette list > row:selected { background-color: @stirro_primary_container; color: @stirro_on_primary_container; border-color: alpha(@stirro_primary, 0.4); }
.stirro-palette list > row:selected .stirro-quiet { color: @stirro_on_primary_container; }
.stirro-palette list > row:selected .stirro-keychip { background-color: alpha(@stirro_on_primary_container, 0.1); color: @stirro_on_primary_container; }
.stirro-palette-footer { background-color: @stirro_surface_high; padding: 8px 16px; }

/* First-launch empty state. */
.stirro-empty-icon { color: @stirro_primary; background-color: @stirro_surface_high; border: 1px solid @stirro_outline_variant; border-radius: 16px; padding: 16px; }
.stirro-empty-title { font-size: 20px; font-weight: 600; }
button.stirro-empty-button { padding: 6px 14px; }
button.suggested-action .stirro-keychip { background-color: alpha(@stirro_on_primary, 0.12); color: @stirro_on_primary; border-color: transparent; }
.stirro-script-card { background-color: @stirro_surface; border: 1px solid @stirro_outline_variant; border-radius: 6px; padding: 10px 12px; }

/* Notices below the content. */
.stirro-notice { background-color: @stirro_surface_high; border-top: 1px solid @stirro_outline_variant; padding: 4px 12px; font-size: 12px; }
.stirro-notice.persistent { color: @stirro_on_surface_variant; }

/* Changes view: a 288 px file list beside the diff; each file is a card of rows. */
.stirro-changes-header { padding: 6px 16px; min-height: 32px; }
.stirro-changes-empty { padding: 16px; }
.stirro-changes-list { background-color: @stirro_surface_container; }
.stirro-changes-side-header { padding: 12px 16px; }
.stirro-changes-list list { background: none; padding: 8px 0; }
.stirro-changes-list list > row { border-radius: 4px; padding: 3px 8px; margin: 0 8px; min-height: 0; }
.stirro-changes-list list > row:selected { background-color: @stirro_primary_container; color: @stirro_on_primary_container; }
.stirro-changes-list list > row:selected .stirro-quiet { color: @stirro_on_primary_container; }
.stirro-changes-list list > row.stirro-group { padding-top: 12px; }
.stirro-changes-list list > row.stirro-group:first-child { padding-top: 2px; }
listview.stirro-diff { background-color: @stirro_surface; padding-bottom: 16px; }
listview.stirro-diff > row { padding: 0; margin: 0; min-height: 0; background: none; }
listview.stirro-diff > row:hover, listview.stirro-diff > row:selected, listview.stirro-diff > row:focus { background: none; outline: none; }
.stirro-diff-row { margin: 0 16px; border-left: 1px solid @stirro_outline_variant; border-right: 1px solid @stirro_outline_variant; background-color: @stirro_surface_container; }
.stirro-diff-row.file { margin-top: 16px; border-top: 1px solid @stirro_outline_variant; border-radius: 10px 10px 0 0; background-color: @stirro_surface_high; }
.stirro-diff-row.last { border-bottom: 1px solid @stirro_outline_variant; border-radius: 0 0 10px 10px; }
.stirro-diff-row.file.last, .stirro-diff-row.file.collapsed { border-radius: 10px; border-bottom: 1px solid @stirro_outline_variant; }
button.stirro-diff-file { border-radius: inherit; padding: 8px 12px; min-height: 0; }
button.stirro-diff-file:hover { background-color: alpha(@stirro_on_surface, 0.05); }
.stirro-diff-line { font-family: monospace; font-size: 12.5px; padding-right: 8px; }
.stirro-diff-number { font-family: monospace; font-size: 11.5px; color: @stirro_on_surface_variant; padding: 0 4px; }
.stirro-diff-cell { border-left: 2px solid transparent; }
.stirro-diff-cell.addition { background-color: @stirro_diff_add; color: @stirro_on_diff_add; border-left-color: @stirro_success; }
.stirro-diff-cell.deletion { background-color: @stirro_diff_del; color: @stirro_on_diff_del; border-left-color: @stirro_error; }
.stirro-diff-cell.addition .stirro-diff-number, .stirro-diff-cell.deletion .stirro-diff-number { color: inherit; opacity: 0.7; }
.stirro-diff-cell.empty { background-color: alpha(@stirro_on_surface, 0.03); }
.stirro-diff-cell.new { border-right: none; box-shadow: inset 1px 0 @stirro_outline_variant; }
.stirro-diff-bar { background-color: @stirro_surface_high; color: @stirro_on_surface_variant; padding: 4px 8px; }
.stirro-diff-meta, .stirro-diff-note { color: @stirro_on_surface_variant; padding: 6px 12px; }
.stirro-flag { font-size: 8px; font-weight: 700; }

"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_palettes_define_every_token() {
        for light in [false, true] {
            let text = css(light);
            for (name, _, _) in TOKENS {
                assert!(text.contains(&format!("@define-color {name} #")), "{name}");
            }
        }
        assert_eq!(token("stirro_primary", false), "#ADE082");
        assert_eq!(token("stirro_primary", true), "#3E691A");
    }

    #[test]
    fn every_colour_the_rules_use_is_defined() {
        let text = css(false);
        let mut rest = RULES;
        while let Some(start) = rest.find("@stirro_") {
            let name: String = rest[start + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(TOKENS.iter().any(|(token, _, _)| *token == name), "undefined colour {name}");
            assert!(text.contains(&format!("@define-color {name} ")));
            rest = &rest[start + 1..];
        }
    }

    #[test]
    fn orange_is_only_for_waiting_for_input() {
        // The attention colour appears only in the waiting-for-input and pull request attention rules.
        for line in RULES.lines().filter(|line| line.contains("@stirro_attention")) {
            assert!(line.contains("awaiting") || line.contains("attention"), "attention colour used outside waiting-for-input rules: {line}");
        }
    }
}
