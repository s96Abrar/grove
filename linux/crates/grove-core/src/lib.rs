//! Platform-neutral core of the Linux preview. No GTK here: the logic is
//! unit-tested, and the shared fixtures in Checks/fixtures pin it to the
//! macOS Swift code.
pub mod agent_prompt;
pub mod attention;
pub mod git;
pub mod paths;
pub mod rows;
pub mod settings;
pub mod state;
pub mod status;
pub mod tmux;
pub mod window_state;
pub mod workspace;
