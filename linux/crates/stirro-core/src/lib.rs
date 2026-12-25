//! Platform-neutral core of the Linux preview. No GTK here: the logic is
//! unit-tested, and the shared fixtures in Checks/fixtures pin it to the
//! macOS Swift code.
pub mod agent_prompt;
pub mod attention;
pub mod changes;
pub mod deeplink;
pub mod diff;
pub mod files;
pub mod git;
pub mod legacy;
pub mod open_target;
pub mod palette;
pub mod paths;
pub mod performance;
pub mod poll;
pub mod process;
pub mod pull_request;
pub mod rows;
pub mod scripts;
pub mod settings;
pub mod state;
pub mod status;
pub mod tmux;
pub mod window_state;
pub mod workspace;
