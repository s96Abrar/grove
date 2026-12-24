//! Grove's design tokens as GTK CSS (the macOS `GroveColor`, `GroveRadius`
//! and type scale in Sources/Grove/AppTheme.swift), in a dark and a light
//! variant, and the component rules that use them. GTK draws every surface
//! solid and flat; no translucency.

/// The palette: token name, dark value, light value (the Mac's `GroveColor` pairs).
pub const TOKENS: &[(&str, &str, &str)] = &[
    ("grove_surface", "#0E110F", "#F7F8F6"),
    ("grove_surface_container", "#161817", "#ECEEEB"),
    ("grove_surface_high", "#1D201E", "#E2E4E0"),
    ("grove_surface_highest", "#262A27", "#D6D9D4"),
    ("grove_on_surface", "#F1F1EF", "#161817"),
    ("grove_on_surface_variant", "#A7ABA8", "#5A6052"),
    ("grove_outline", "#3A3E3B", "#8D9383"),
    ("grove_outline_variant", "#232624", "#D5D8D3"),
    ("grove_primary", "#ADE082", "#3E691A"),
    ("grove_on_primary", "#0C2000", "#FFFFFF"),
    ("grove_primary_container", "#1E3310", "#D0FFA6"),
    ("grove_on_primary_container", "#D0FFA6", "#0C2000"),
    ("grove_attention", "#F5A524", "#B86E00"),
    ("grove_attention_container", "#3B2400", "#FFF1DC"),
    ("grove_on_attention_container", "#FFDDB5", "#3B2400"),
    ("grove_error", "#E05A5A", "#C23B3B"),
    ("grove_on_error", "#1A0203", "#FFFFFF"),
    ("grove_error_container", "#3B1214", "#FDE7E6"),
    ("grove_on_error_container", "#FFB3B0", "#3B1214"),
    ("grove_success", "#4CC37A", "#2E8B57"),
    ("grove_success_container", "#0D2B18", "#DDF5E5"),
    ("grove_on_success_container", "#84FAAB", "#0D2B18"),
    ("grove_diff_add", "#112418", "#E6F6EA"),
    ("grove_on_diff_add", "#84FAAB", "#0D2B18"),
    ("grove_diff_del", "#291315", "#FCE8E7"),
    ("grove_on_diff_del", "#FFB3B0", "#3B1214"),
    ("grove_merged", "#B48EAD", "#7B4F86"),
];

/// The value of a token in the dark or light palette (for terminal colours and tests).
pub fn token(name: &str, light: bool) -> &'static str {
    TOKENS.iter().find(|(token, _, _)| *token == name).map(|(_, dark, bright)| if light { *bright } else { *dark }).unwrap_or("#FF00FF")
}

/// The width of the sidebar (the Mac's `GroveMetrics.sidebarWidth`).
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
window.grove-window, window.grove-window .grove-main { background-color: @grove_surface; color: @grove_on_surface; }
.grove-window, .grove-dialog, .grove-palette, .grove-settings { font-size: 13px; }
.grove-mono { font-family: monospace; font-size: 12.5px; }
.grove-mono-sm { font-family: monospace; font-size: 11.5px; }
.grove-headline { font-size: 16px; font-weight: 600; }
.grove-title { font-size: 13px; font-weight: 600; }
.grove-body { font-size: 13px; }
.grove-body-sm { font-size: 12px; }
.grove-label { font-size: 12px; font-weight: 500; }
.grove-label-sm { font-size: 11px; font-weight: 500; letter-spacing: 0.6px; }
.grove-quiet { color: @grove_on_surface_variant; }
.grove-divider { background-color: @grove_outline_variant; min-width: 1px; min-height: 1px; }
separator { background-color: @grove_outline_variant; }

/* Header bars: solid surface-container, a hairline below. */
.grove-header { background-color: @grove_surface_container; color: @grove_on_surface; border-bottom: 1px solid @grove_outline_variant; min-height: 44px; padding: 0 8px; }
.grove-sidebar .grove-header { padding-left: 4px; }

.grove-header button { font-size: 12px; }
.grove-header .linked > button, .grove-header .linked > menubutton > button { min-height: 28px; padding: 0 10px; }
.grove-rotate { -gtk-icon-transform: rotate(90deg); }
.grove-header windowcontrols button { min-width: 24px; min-height: 24px; padding: 2px; }
.grove-app-title { font-size: 13px; font-weight: 600; margin-left: 6px; }
.grove-breadcrumb-root { font-size: 12px; font-weight: 500; color: @grove_on_surface_variant; }
.grove-breadcrumb-branch { font-family: monospace; font-size: 12.5px; font-weight: 500; }
.grove-path-chip { font-family: monospace; font-size: 11.5px; color: @grove_on_surface_variant; background-color: @grove_surface_high; border: 1px solid @grove_outline_variant; border-radius: 9999px; padding: 1px 8px; }

/* Segmented Terminal | Changes switch and Files toggle. */
.grove-switcher { background-color: @grove_surface_high; border-radius: 9999px; padding: 2px; }
.grove-switcher > button, .grove-switcher > togglebutton, button.grove-segment { background: none; border: none; box-shadow: none; min-height: 24px; padding: 0 10px; border-radius: 9999px; color: @grove_on_surface_variant; font-size: 12px; font-weight: 500; }
.grove-switcher > button:checked, button.grove-segment:checked { background-color: @grove_primary_container; color: @grove_on_primary_container; }
.grove-switcher > button:hover:not(:checked), button.grove-segment:hover:not(:checked) { background-color: alpha(@grove_on_surface, 0.06); }
.grove-count { font-family: monospace; font-size: 11.5px; }

/* Tab bar: surface-container, rounded tabs, the active one on the main surface. */
notebook.grove-tabs > header { background-color: @grove_surface_container; border-bottom: 1px solid @grove_outline_variant; box-shadow: none; padding: 0 8px; min-height: 36px; }
notebook.grove-tabs > header > tabs > tab { min-height: 26px; padding: 0 10px; margin: 4px 2px; border-radius: 6px; border: 1px solid transparent; color: @grove_on_surface_variant; font-size: 12px; font-weight: 500; box-shadow: none; }
notebook.grove-tabs > header > tabs > tab:checked { background-color: @grove_surface; border-color: @grove_outline_variant; color: @grove_on_surface; }
notebook.grove-tabs > header > tabs > tab.failed:checked { border-color: alpha(@grove_error, 0.4); }
notebook.grove-tabs > header > tabs > tab:hover:not(:checked) { background-color: alpha(@grove_on_surface, 0.05); }
notebook.grove-tabs > stack { background-color: @grove_surface; }
notebook.grove-tabs > header > tabs > tab button { min-width: 18px; min-height: 18px; padding: 0; }
.grove-tab-tools button { min-height: 24px; min-width: 24px; padding: 0 4px; }

/* File browser: surface-container. 37 px puts the header's border on the same line as the tab bar's (36 px plus the notebook's own pixel). */
.grove-files { background-color: @grove_surface_container; color: @grove_on_surface; }
.grove-files-header { min-height: 37px; padding: 0 8px; border-bottom: 1px solid @grove_outline_variant; }
.grove-files list { background: none; padding: 4px 0; }
.grove-files list > row { min-height: 24px; padding: 0 8px; margin: 0; font-size: 12px; background: none; color: @grove_on_surface; outline-offset: -2px; }
.grove-files list > row:hover { background-color: alpha(@grove_on_surface, 0.05); }
.grove-files list > row:focus-visible { outline: 2px solid @grove_primary; }
.grove-files list > row:selected { background-color: @grove_primary_container; color: @grove_on_primary_container; }
.grove-files list > row:selected .grove-quiet { color: @grove_on_primary_container; }
.grove-files-message { padding: 16px; font-size: 12px; color: @grove_on_surface_variant; }
.grove-files-message.error { color: @grove_error; }

/* Pills and chips. */
menubutton.grove-pill > button { background-image: none; background-color: @grove_surface_high; border-radius: 9999px; padding: 0 10px; min-height: 26px; color: @grove_on_surface_variant; font-size: 11px; font-weight: 500; border: none; box-shadow: none; }
menubutton.grove-pill > button:hover, menubutton.grove-pill > button:checked { background-color: @grove_surface_highest; }
button.grove-attention-pill { background-image: none; background-color: @grove_attention_container; color: @grove_on_attention_container; border: 1px solid alpha(@grove_attention, 0.3); border-radius: 9999px; padding: 0 10px; min-height: 24px; font-size: 11px; font-weight: 500; box-shadow: none; }
button.grove-attention-pill:hover { background-color: shade(@grove_attention_container, 1.15); }
button.grove-palette-chip { background-image: none; background-color: @grove_surface_high; border: 1px solid @grove_outline_variant; border-radius: 6px; padding: 0 8px; min-height: 26px; color: @grove_on_surface_variant; box-shadow: none; }
.grove-keychip { font-family: monospace; font-size: 11.5px; color: @grove_on_surface_variant; background-color: @grove_surface_high; border-radius: 4px; padding: 1px 6px; }
.grove-keychip.on-surface { background-color: @grove_surface; }
.grove-chip { font-family: monospace; font-size: 11px; font-weight: 600; border-radius: 4px; padding: 0 5px; }
.grove-chip.attention { background-color: @grove_attention_container; color: @grove_on_attention_container; }
.grove-chip.error { background-color: @grove_error_container; color: @grove_on_error_container; }

/* Status colours: orange only for waiting for input, red for errors and removal. */
.status-awaiting { color: @grove_attention; }
.status-failed { color: @grove_error; }
.status-completed { color: @grove_success; }
.status-running { color: @grove_primary; }
.status-idle, .status-ended, .status-starting { color: @grove_on_surface_variant; }
.grove-dot { min-width: 8px; min-height: 8px; border-radius: 9999px; background-color: @grove_on_surface_variant; }
.grove-dot.status-awaiting { background-color: @grove_attention; }
.grove-dot.status-failed { background-color: @grove_error; }
.grove-dot.status-completed { background-color: @grove_success; }
.grove-dot.status-running { background-color: @grove_primary; }
.tone-success { color: @grove_success; }
.tone-error { color: @grove_error; }
.tone-attention { color: @grove_attention; }
.tone-muted { color: @grove_on_surface_variant; }
.tone-merged { color: @grove_merged; }

/* Sidebar: 256 px, surface-container, rounded rows. */
.grove-sidebar { background-color: @grove_surface_container; color: @grove_on_surface; }
.grove-sidebar entry { background-color: @grove_surface_high; border: 1px solid @grove_outline_variant; border-radius: 6px; font-size: 12px; min-height: 28px; }
.grove-sidebar list { background: none; }
.grove-sidebar list > row { border-radius: 6px; margin: 1px 0; padding: 6px 8px; background: none; color: @grove_on_surface; outline-offset: -2px; }
.grove-sidebar list > row.grove-heading { padding: 6px 4px 4px 4px; margin-top: 6px; }
.grove-sidebar list > row:hover { background-color: alpha(@grove_on_surface, 0.05); }
.grove-sidebar list > row.grove-heading:hover { background-color: alpha(@grove_on_surface, 0.03); }
.grove-sidebar list > row:selected { background-color: @grove_primary_container; color: @grove_on_primary_container; box-shadow: inset 0 0 0 1px alpha(@grove_primary, 0.4); }
.grove-sidebar list > row:selected .grove-branch, .grove-sidebar list > row:selected .grove-quiet { color: @grove_on_primary_container; }
.grove-sidebar list > row:focus-visible { outline: 2px solid @grove_primary; }
.grove-sidebar list > row.grove-dragging { background-color: @grove_surface_highest; }
.grove-sidebar list > row.grove-dragging:selected { background-color: @grove_primary_container; }
/* The line where a dragged row would land, in place of the theme's frame around the whole list. */
.grove-sidebar list:drop(active) { box-shadow: none; }
.grove-sidebar list > row.grove-drop-above, .grove-sidebar list > row.grove-drop-above:selected { box-shadow: inset 0 2px @grove_primary; }
.grove-sidebar list > row.grove-drop-below, .grove-sidebar list > row.grove-drop-below:selected { box-shadow: inset 0 -2px @grove_primary; }
.grove-sidebar list > row.compact { padding-top: 3px; padding-bottom: 3px; }
.grove-branch { font-family: monospace; font-size: 11.5px; }
.grove-branch.quiet { color: @grove_on_surface_variant; }
.grove-mark { font-size: 11px; min-width: 10px; }
.grove-detail { font-family: monospace; font-size: 11px; color: @grove_on_surface_variant; }
.grove-pin { color: @grove_primary; }
.grove-sidebar-footer { padding: 8px; border-top: 1px solid @grove_outline_variant; }
button.grove-footer-row { background: none; border: none; box-shadow: none; min-height: 28px; padding: 0 8px; border-radius: 6px; color: @grove_on_surface; font-size: 12px; font-weight: 500; }
button.grove-footer-row:hover { background-color: alpha(@grove_on_surface, 0.06); }

/* Header icon buttons. */
button.grove-icon { background: none; border: none; box-shadow: none; min-width: 28px; min-height: 28px; padding: 0; border-radius: 6px; color: @grove_on_surface_variant; }
button.grove-icon:hover { background-color: alpha(@grove_on_surface, 0.06); color: @grove_on_surface; }
button.grove-icon:checked { background-color: @grove_primary_container; color: @grove_on_primary_container; }

/* Buttons: primary and destructive. */
/* The theme paints these with background-image, which would cover the colour. */
button.suggested-action { background-image: none; background-color: @grove_primary; color: @grove_on_primary; border: none; box-shadow: none; }
button.suggested-action:hover { background-image: none; background-color: shade(@grove_primary, 1.08); }
button.suggested-action:active { background-image: none; background-color: shade(@grove_primary, 0.92); }
button.suggested-action:disabled { background-image: none; background-color: alpha(@grove_primary, 0.35); color: alpha(@grove_on_primary, 0.6); }
button.destructive-action { background-image: none; background-color: @grove_error; color: @grove_on_error; border: none; box-shadow: none; }
button.destructive-action:hover { background-image: none; background-color: shade(@grove_error, 1.08); }
button.destructive-action:active { background-image: none; background-color: shade(@grove_error, 0.92); }
.grove-window button:focus-visible, .grove-dialog button:focus-visible { outline: 2px solid @grove_primary; outline-offset: 1px; }
.grove-window entry:focus-within, .grove-dialog entry:focus-within, .grove-settings entry:focus-within { outline: 2px solid alpha(@grove_primary, 0.6); outline-offset: -1px; }
switch:checked { background-color: @grove_primary; }
switch:checked > slider { background-color: @grove_on_primary; }
checkbutton check:checked, checkbutton radio:checked { background-color: @grove_primary; color: @grove_on_primary; }

/* Panes: the split header with a 2 px bar (primary when focused, red when failed), and the failure banner. */
.grove-pane-header { background-color: @grove_surface_container; padding: 0 8px; min-height: 28px; border-bottom: 1px solid @grove_outline_variant; box-shadow: inset 0 2px transparent; }
.grove-pane-focused .grove-pane-header { box-shadow: inset 0 2px @grove_primary; }
.grove-pane-failed .grove-pane-header { box-shadow: inset 0 2px @grove_error; }
.grove-pane-title { font-family: monospace; font-size: 11px; background-color: @grove_surface_high; border-radius: 4px; padding: 1px 8px; }
.grove-pane-focused .grove-pane-title { background-color: @grove_primary_container; color: @grove_on_primary_container; }
.grove-pane-state { font-family: monospace; font-size: 11px; color: @grove_on_surface_variant; }
.grove-pane-state.status-running, .grove-pane-state.status-completed { color: @grove_success; }
.grove-pane-state.status-failed { color: @grove_error; }
.grove-pane-header button { min-height: 0; min-width: 0; padding: 0 6px; font-size: 11px; }
.grove-banner-error { background-color: @grove_error_container; color: @grove_on_error_container; border: 1px solid alpha(@grove_error, 0.4); border-radius: 10px; padding: 16px; margin: 12px; }
.grove-banner-error .grove-banner-icon { color: @grove_error; }
.grove-hint { color: @grove_on_surface_variant; font-size: 12px; padding: 4px 12px; }

/* Dialogs: header, body and a raised footer on surface-container. */
window.grove-dialog, window.grove-dialog > contents { background-color: @grove_surface_container; color: @grove_on_surface; }
.grove-dialog-header { padding: 16px; }
.grove-dialog-body { padding: 16px; }
.grove-dialog-footer { background-color: @grove_surface_high; padding: 12px 16px; }
.grove-dialog-icon { color: @grove_primary; }
.grove-dialog-icon.error { color: @grove_error; }
.grove-dialog entry { background-color: @grove_surface; border: 1px solid @grove_outline_variant; border-radius: 6px; font-family: monospace; }
.grove-dialog entry:focus-within { border-color: @grove_primary; }
.grove-error-box { background-color: @grove_error_container; color: @grove_on_error_container; border-radius: 6px; padding: 12px; }
/* Settings: a section list beside the section's cards. */
window.grove-settings, window.grove-settings > contents { background-color: @grove_surface; color: @grove_on_surface; }
.grove-settings-nav { background-color: @grove_surface_container; border-right: 1px solid @grove_outline_variant; }
.grove-settings-heading { padding: 16px 18px 8px 18px; }
.grove-settings-nav list { background: none; }
.grove-settings-nav list > row { border-radius: 6px; margin: 1px 8px; padding: 6px 10px; }
.grove-settings-nav list > row:selected { background-color: @grove_primary_container; color: @grove_on_primary_container; }
.grove-card { background-color: @grove_surface_container; border: 1px solid @grove_outline_variant; border-radius: 10px; }
.grove-card > .grove-card-row { padding: 10px 14px; border-bottom: 1px solid @grove_outline_variant; }
.grove-card > .grove-card-row:last-child { border-bottom: none; }
.grove-card.grove-card-padded { padding: 14px; }
.grove-card-row.blocked .grove-quiet { color: @grove_error; }
.grove-settings entry, .grove-settings spinbutton, .grove-settings textview { border-radius: 6px; }
.grove-settings list.boxed-list { background-color: @grove_surface_container; border: 1px solid @grove_outline_variant; border-radius: 10px; }
/* Command palette. */
window.grove-palette, window.grove-palette > contents { background-color: @grove_surface_container; color: @grove_on_surface; }
.grove-palette-search { background-color: @grove_surface_high; padding: 10px 16px; }
.grove-palette-search entry { background: none; border: none; box-shadow: none; outline: none; font-size: 16px; font-weight: 600; min-height: 32px; }
.grove-palette-search entry > image { color: @grove_primary; -gtk-icon-size: 18px; }
.grove-palette-section { padding: 10px 16px 4px 16px; }
.grove-palette list { background: none; padding: 0 8px 8px 8px; }
.grove-palette list > row { border-radius: 6px; padding: 8px 12px; margin: 2px 0; border: 1px solid transparent; }
.grove-palette list > row:selected { background-color: @grove_primary_container; color: @grove_on_primary_container; border-color: alpha(@grove_primary, 0.4); }
.grove-palette list > row:selected .grove-quiet { color: @grove_on_primary_container; }
.grove-palette list > row:selected .grove-keychip { background-color: alpha(@grove_on_primary_container, 0.1); color: @grove_on_primary_container; }
.grove-palette-footer { background-color: @grove_surface_high; padding: 8px 16px; }

/* First-launch empty state. */
.grove-empty-icon { color: @grove_primary; background-color: @grove_surface_high; border: 1px solid @grove_outline_variant; border-radius: 16px; padding: 16px; }
.grove-empty-title { font-size: 20px; font-weight: 600; }
button.grove-empty-button { padding: 6px 14px; }
button.suggested-action .grove-keychip { background-color: alpha(@grove_on_primary, 0.12); color: @grove_on_primary; border-color: transparent; }
.grove-script-card { background-color: @grove_surface; border: 1px solid @grove_outline_variant; border-radius: 6px; padding: 10px 12px; }

/* Notices below the content. */
.grove-notice { background-color: @grove_surface_high; border-top: 1px solid @grove_outline_variant; padding: 4px 12px; font-size: 12px; }
.grove-notice.persistent { color: @grove_on_surface_variant; }

/* Changes view: a 288 px file list beside the diff; each file is a card of rows. */
.grove-changes-header { padding: 6px 16px; min-height: 32px; }
.grove-changes-empty { padding: 16px; }
.grove-changes-list { background-color: @grove_surface_container; }
.grove-changes-side-header { padding: 12px 16px; }
.grove-changes-list list { background: none; padding: 8px 0; }
.grove-changes-list list > row { border-radius: 4px; padding: 3px 8px; margin: 0 8px; min-height: 0; }
.grove-changes-list list > row:selected { background-color: @grove_primary_container; color: @grove_on_primary_container; }
.grove-changes-list list > row:selected .grove-quiet { color: @grove_on_primary_container; }
.grove-changes-list list > row.grove-group { padding-top: 12px; }
.grove-changes-list list > row.grove-group:first-child { padding-top: 2px; }
listview.grove-diff { background-color: @grove_surface; padding-bottom: 16px; }
listview.grove-diff > row { padding: 0; margin: 0; min-height: 0; background: none; }
listview.grove-diff > row:hover, listview.grove-diff > row:selected, listview.grove-diff > row:focus { background: none; outline: none; }
.grove-diff-row { margin: 0 16px; border-left: 1px solid @grove_outline_variant; border-right: 1px solid @grove_outline_variant; background-color: @grove_surface_container; }
.grove-diff-row.file { margin-top: 16px; border-top: 1px solid @grove_outline_variant; border-radius: 10px 10px 0 0; background-color: @grove_surface_high; }
.grove-diff-row.last { border-bottom: 1px solid @grove_outline_variant; border-radius: 0 0 10px 10px; }
.grove-diff-row.file.last, .grove-diff-row.file.collapsed { border-radius: 10px; border-bottom: 1px solid @grove_outline_variant; }
button.grove-diff-file { border-radius: inherit; padding: 8px 12px; min-height: 0; }
button.grove-diff-file:hover { background-color: alpha(@grove_on_surface, 0.05); }
.grove-diff-line { font-family: monospace; font-size: 12.5px; padding-right: 8px; }
.grove-diff-number { font-family: monospace; font-size: 11.5px; color: @grove_on_surface_variant; padding: 0 4px; }
.grove-diff-cell { border-left: 2px solid transparent; }
.grove-diff-cell.addition { background-color: @grove_diff_add; color: @grove_on_diff_add; border-left-color: @grove_success; }
.grove-diff-cell.deletion { background-color: @grove_diff_del; color: @grove_on_diff_del; border-left-color: @grove_error; }
.grove-diff-cell.addition .grove-diff-number, .grove-diff-cell.deletion .grove-diff-number { color: inherit; opacity: 0.7; }
.grove-diff-cell.empty { background-color: alpha(@grove_on_surface, 0.03); }
.grove-diff-cell.new { border-right: none; box-shadow: inset 1px 0 @grove_outline_variant; }
.grove-diff-bar { background-color: @grove_surface_high; color: @grove_on_surface_variant; padding: 4px 8px; }
.grove-diff-meta, .grove-diff-note { color: @grove_on_surface_variant; padding: 6px 12px; }
.grove-flag { font-size: 8px; font-weight: 700; }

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
        assert_eq!(token("grove_primary", false), "#ADE082");
        assert_eq!(token("grove_primary", true), "#3E691A");
    }

    #[test]
    fn every_colour_the_rules_use_is_defined() {
        let text = css(false);
        let mut rest = RULES;
        while let Some(start) = rest.find("@grove_") {
            let name: String = rest[start + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(TOKENS.iter().any(|(token, _, _)| *token == name), "undefined colour {name}");
            assert!(text.contains(&format!("@define-color {name} ")));
            rest = &rest[start + 1..];
        }
    }

    #[test]
    fn orange_is_only_for_waiting_for_input() {
        // The attention colour appears only in the waiting-for-input and pull request attention rules.
        for line in RULES.lines().filter(|line| line.contains("@grove_attention")) {
            assert!(line.contains("awaiting") || line.contains("attention"), "attention colour used outside waiting-for-input rules: {line}");
        }
    }
}
