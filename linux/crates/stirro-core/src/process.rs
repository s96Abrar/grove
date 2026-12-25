//! Running a command that the user can cancel (the Mac's ProcessHandle), for
//! clone and fetch. The child gets its own process group, so cancelling stops
//! helpers such as git-remote-https as well.
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Default, Debug)]
struct Inner {
    group: Option<i32>,
    cancelled: bool,
}

/// Shared between the main thread (which cancels) and the worker (which runs).
#[derive(Clone, Default, Debug)]
pub struct Cancel {
    inner: Arc<Mutex<Inner>>,
}

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.lock().map(|inner| inner.cancelled).unwrap_or(true)
    }

    /// Stops the running command's process group; a command not started yet is stopped as soon as it starts.
    pub fn cancel(&self) {
        let group = match self.inner.lock() {
            Ok(mut inner) => {
                inner.cancelled = true;
                inner.group
            }
            Err(_) => None,
        };
        if let Some(group) = group {
            // SAFETY: signals our own child's process group only.
            unsafe { libc::kill(-group, libc::SIGTERM) };
        }
    }

    fn attach(&self, group: i32) -> bool {
        match self.inner.lock() {
            Ok(mut inner) => {
                inner.group = Some(group);
                !inner.cancelled
            }
            Err(_) => false,
        }
    }

    fn detach(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.group = None;
        }
    }
}

/// Runs `program args` in `directory` with prompts disabled. Returns combined output, or an error
/// with that output. A cancelled run returns `Err` and `cancel.is_cancelled()` is true.
pub fn run(program: &str, args: &[&str], directory: &str, cancel: &Cancel) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(directory)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| format!("Could not run {program}: {error}"))?;
    let group = child.id() as i32;
    if !cancel.attach(group) {
        // SAFETY: our own child's new process group.
        unsafe { libc::kill(-group, libc::SIGTERM) };
    }
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stderr) = stderr.as_mut() {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut output);
    }
    let status = child.wait().map_err(|error| error.to_string());
    cancel.detach();
    output.push_str(&reader.join().unwrap_or_default());
    match status {
        Ok(status) if status.success() && !cancel.is_cancelled() => Ok(output),
        Ok(_) if cancel.is_cancelled() => Err("Cancelled.".into()),
        Ok(_) => Err(output),
        Err(error) => Err(error),
    }
}

/// Runs a command without a cancel handle (gh lookups). Returns (success, combined output).
pub fn output(program: &str, args: &[&str], directory: &str) -> (bool, String) {
    match Command::new(program).args(args).current_dir(directory).env("GIT_TERMINAL_PROMPT", "0").env("GH_PROMPT_DISABLED", "1").stdin(Stdio::null()).output() {
        Ok(output) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            (output.status.success(), text)
        }
        Err(error) => (false, format!("Could not run {program}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_cancelled_command_stops_with_its_children() {
        let cancel = Cancel::new();
        let worker = cancel.clone();
        let started = Instant::now();
        let handle = std::thread::spawn(move || run("/bin/sh", &["-c", "sleep 30 & sleep 30; wait"], "/", &worker));
        std::thread::sleep(Duration::from_millis(300));
        cancel.cancel();
        let result = handle.join().expect("thread");
        assert_eq!(result, Err("Cancelled.".into()));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn output_and_failures_are_returned() {
        assert_eq!(run("/bin/sh", &["-c", "printf ok"], "/", &Cancel::new()), Ok("ok".into()));
        assert_eq!(run("/bin/sh", &["-c", "printf bad >&2; exit 3"], "/", &Cancel::new()), Err("bad".into()));
        let cancelled = Cancel::new();
        cancelled.cancel();
        assert!(run("/bin/sh", &["-c", "sleep 5"], "/", &cancelled).is_err());
    }
}
