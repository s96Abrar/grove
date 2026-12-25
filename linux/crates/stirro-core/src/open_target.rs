//! "Open in" targets for Linux (the Mac's OpenTarget): editors and terminals
//! found on PATH, and the file manager. A target gets the worktree path as an
//! argument or as its working directory; nothing goes through a shell.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    VsCode,
    VsCodium,
    Zed,
    Terminal,
    Files,
}

pub const ALL: [Target; 5] = [Target::VsCode, Target::VsCodium, Target::Zed, Target::Terminal, Target::Files];

impl Target {
    pub fn id(self) -> &'static str {
        match self {
            Target::VsCode => "vscode",
            Target::VsCodium => "vscodium",
            Target::Zed => "zed",
            Target::Terminal => "terminal",
            Target::Files => "files",
        }
    }

    pub fn from_id(id: &str) -> Option<Target> {
        ALL.into_iter().find(|target| target.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Target::VsCode => "VS Code",
            Target::VsCodium => "VSCodium",
            Target::Zed => "Zed",
            Target::Terminal => "Terminal",
            Target::Files => "Files",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Target::VsCode | Target::VsCodium | Target::Zed => "text-editor-symbolic",
            Target::Terminal => "utilities-terminal-symbolic",
            Target::Files => "folder-open-symbolic",
        }
    }

    /// Executable names to look for, in order. The file manager is opened through GTK instead.
    pub fn executables(self) -> &'static [&'static str] {
        match self {
            Target::VsCode => &["code"],
            Target::VsCodium => &["codium"],
            Target::Zed => &["zed", "zeditor"],
            Target::Terminal => &["x-terminal-emulator", "gnome-terminal", "kgx", "ptyxis", "konsole", "xfce4-terminal", "alacritty", "kitty", "foot", "xterm"],
            Target::Files => &[],
        }
    }

    /// Editors get the path as an argument; terminals start in it.
    pub fn passes_path(self) -> bool {
        !matches!(self, Target::Terminal)
    }
}

fn executable(path: &Path) -> bool {
    std::fs::metadata(path).map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// The executable for `target` on `search_path` (a PATH value), or None when it is not installed.
pub fn resolve(target: Target, search_path: &str) -> Option<PathBuf> {
    for name in target.executables() {
        for directory in search_path.split(':').filter(|dir| dir.starts_with('/')) {
            let candidate = Path::new(directory).join(name);
            if executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Whether the target can be used: the file manager always, others when installed.
pub fn available(target: Target, search_path: &str) -> bool {
    target == Target::Files || resolve(target, search_path).is_some()
}

/// The preferred target if available, else the first available one (the file manager last of all).
pub fn primary(preferred: &str, search_path: &str) -> Target {
    match Target::from_id(preferred) {
        Some(target) if available(target, search_path) => target,
        _ => ALL.into_iter().find(|target| *target != Target::Files && available(*target, search_path)).unwrap_or(Target::Files),
    }
}

/// The program, its arguments and the working directory for opening `worktree` with `target`.
pub fn command(target: Target, program: &Path, worktree: &str) -> (PathBuf, Vec<String>, String) {
    let args = if target.passes_path() { vec![worktree.to_string()] } else { Vec::new() };
    (program.to_path_buf(), args, worktree.to_string())
}

/// Checks that the worktree is an existing directory before anything is launched.
pub fn check_directory(path: &str) -> Result<(), String> {
    if Path::new(path).is_dir() {
        Ok(())
    } else {
        Err(format!("Could not open this worktree: {path} is not a folder any more."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_editors_fall_back_to_the_file_manager() {
        assert_eq!(primary("vscode", "/definitely/missing"), Target::Files);
        assert_eq!(Target::from_id("zed"), Some(Target::Zed));
        let (_, args, cwd) = command(Target::Terminal, Path::new("/usr/bin/xterm"), "/w");
        assert!(args.is_empty());
        assert_eq!(cwd, "/w");
        let (_, args, _) = command(Target::VsCode, Path::new("/usr/bin/code"), "/w");
        assert_eq!(args, ["/w"]);
    }

    #[test]
    fn resolve_finds_executables_on_the_search_path() {
        let dir = std::env::temp_dir().join(format!("stirro-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let code = dir.join("code");
        std::fs::write(&code, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&code, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(resolve(Target::VsCode, dir.to_str().expect("utf8")), Some(code));
        assert_eq!(primary("zed", dir.to_str().expect("utf8")), Target::VsCode);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
