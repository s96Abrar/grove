#!/usr/bin/env python3
"""Drives the real Linux preview under Xvfb (run by scripts/check-linux.sh).

  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/stirro

Each step prints one "ok" line. The first failing step prints FAIL and exits 1.
Everything runs with temporary XDG directories, a fixture repository whose
name has an accented letter and an apostrophe, LANG=C.UTF-8 and GTK_A11Y=none.
Pointer-only actions (selecting a worktree, menu actions) go through the
verification-only control file; keyboard flows use xdotool. The app's own
verification snapshot is <verify>/stirro-runtime.json.
"""
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import tempfile
import time
import urllib.parse

CHECKS = 39
if len(sys.argv) != 2:
    sys.exit("usage: linux_app_check.py PATH_TO_STIRRO_BINARY")
STIRRO = pathlib.Path(sys.argv[1]).resolve()
if not STIRRO.is_file():
    sys.exit(f"missing binary: {STIRRO}")
CLOCK_TICKS = os.sysconf("SC_CLK_TCK")
PASSED = 0
tmux_sessions_seen = set()


class Failure(Exception):
    pass


def expect(condition, message):
    if not condition:
        raise Failure(message)


def step(number, text):
    global PASSED
    PASSED += 1
    print(f"ok    {number:2d} {text}", flush=True)


def wait_for(predicate, timeout, message, interval=0.25):
    deadline = time.monotonic() + timeout
    value = None
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(interval)
    raise Failure(f"{message} (last value: {value!r})")


def clean_env(extra=None):
    """The environment the check and its own tmux calls use: no multiplexer leak."""
    env = {key: value for key, value in os.environ.items() if key not in ("TMUX", "TMUX_PANE", "TMUX_TMPDIR", "STY")}
    env.update(extra or {})
    return env


def tmux(*args, check=True):
    result = subprocess.run(["tmux", "-L", "stirro", *args], env=clean_env(), capture_output=True, text=True, timeout=20)
    if check and result.returncode != 0:
        raise Failure(f"tmux {' '.join(args)}: {result.stderr.strip()}")
    return result


def session_name(pane_id):
    return f"stirro-{pane_id}"


def has_session(name):
    return tmux("has-session", "-t", f"={name}", check=False).returncode == 0


def pane_pid(name):
    return int(tmux("display-message", "-p", "-t", f"={name}:", "#{pane_pid}").stdout.strip())


def process_alive(pid):
    """True for a running process. A zombie counts as ended: the container's PID 1 may not reap children."""
    try:
        with open(f"/proc/{pid}/stat", encoding="utf-8") as handle:
            state = handle.read().rsplit(")", 1)[1].split()[0]
    except OSError:
        return False
    return state != "Z"


def cpu_seconds(pid):
    with open(f"/proc/{pid}/stat", encoding="utf-8") as handle:
        fields = handle.read().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / CLOCK_TICKS


def git(path, *args):
    result = subprocess.run(["git", "-C", str(path), "-c", "user.name=Check", "-c", "user.email=check@example.test", *args], env=clean_env(), capture_output=True, text=True, timeout=60)
    if result.returncode != 0:
        raise Failure(f"git {' '.join(args)} in {path}: {result.stderr.strip()}")
    return result.stdout


class Scenario:
    """One temporary directory tree: repository, XDG directories, verification directory."""

    def __init__(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="stirro-linux-check-"))
        self.home = self.root / "home"
        self.state = self.root / "xdg-state"
        self.config = self.root / "xdg-config"
        self.runtime = self.root / "xdg-runtime"
        self.verify = self.root / "verify"
        for directory in (self.home, self.state, self.config, self.runtime, self.verify):
            directory.mkdir(parents=True, exist_ok=True)
        os.chmod(self.runtime, 0o700)
        self.repo = self.root / "repo é 'quoted'"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", "initial")
        self.marker = self.root / "marker"
        self.launches = []

    def env(self, verify=True, extra=None):
        env = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "DISPLAY": os.environ["DISPLAY"],
            "XAUTHORITY": os.environ.get("XAUTHORITY", ""),
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "GTK_A11Y": "none",
            "SHELL": "/bin/bash",
            "XDG_STATE_HOME": str(self.state),
            "XDG_CONFIG_HOME": str(self.config),
            "XDG_RUNTIME_DIR": str(self.runtime),
            # The parent's multiplexer context must not leak into panes.
            "TMUX": "/tmp/leaked",
        }
        if verify:
            env["STIRRO_VERIFY_PATH"] = str(self.verify)
        env.update(extra or {})
        return env

    def launch(self, args=(), verify=True, extra=None):
        launch = Launch(self, list(args), self.env(verify, extra), verify)
        self.launches.append(launch)
        return launch

    def state_file(self):
        return self.state / "stirro" / "workspace.json"

    def saved(self):
        return json.loads(self.state_file().read_text(encoding="utf-8"))

    def close(self):
        for launch in self.launches:
            launch.kill()
        for name in tmux_sessions_seen:
            tmux("kill-session", "-t", f"={name}", check=False)
        tmux_sessions_seen.clear()
        subprocess.run(["rm", "-rf", str(self.root)], check=False)


class Launch:
    def __init__(self, scenario, args, env, verify):
        self.scenario = scenario
        self.verify = verify
        self.process = subprocess.Popen([str(STIRRO), *args], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    @property
    def pid(self):
        return self.process.pid

    def runtime(self):
        if not self.verify:
            return None
        try:
            return json.loads((self.scenario.verify / "stirro-runtime.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return None

    def wait_runtime(self, predicate, timeout, message):
        last = {}

        def check():
            snapshot = self.runtime()
            if snapshot is not None:
                last["snapshot"] = snapshot
            return snapshot if snapshot and predicate(snapshot) else None

        try:
            return wait_for(check, timeout, message)
        except Failure:
            snapshot = last.get("snapshot") or {}
            summary = {key: snapshot.get(key) for key in ("title", "selected", "panes", "sidebar")}
            raise Failure(f"{message}; last snapshot: {json.dumps(summary)}") from None

    def windows(self):
        result = subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(self.pid)], env=clean_env(), capture_output=True, text=True, timeout=20)
        return sorted(int(token) for token in result.stdout.split())

    def focus(self, newest=False):
        ids = wait_for(lambda: self.windows(), 10, "a Stirro window is visible")
        window = ids[-1] if newest else ids[0]
        subprocess.run(["xdotool", "windowfocus", "--sync", str(window)], env=clean_env(), check=False, capture_output=True, timeout=20)
        time.sleep(0.2)

    def keys(self, *combos, newest=False):
        self.focus(newest=newest)
        for combo in combos:
            subprocess.run(["xdotool", "key", "--delay", "60", combo], env=clean_env(), check=True, timeout=20)
            time.sleep(0.15)

    def type_line(self, text, newest=False):
        self.focus(newest=newest)
        subprocess.run(["xdotool", "type", "--delay", "12", "--", text], env=clean_env(), check=True, timeout=60)
        subprocess.run(["xdotool", "key", "Return"], env=clean_env(), check=True, timeout=20)

    def control(self, *lines):
        with open(self.scenario.verify / "stirro-control", "a", encoding="utf-8") as handle:
            for line in lines:
                handle.write(line + "\n")

    def named_windows(self, name):
        result = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", f"^{re.escape(name)}$"], env=clean_env(), capture_output=True, text=True, timeout=20)
        return sorted(int(token) for token in result.stdout.split())

    def exit_status(self, timeout):
        """Waits for the process to end on its own; returns (status, stderr)."""
        try:
            _, stderr = self.process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            raise Failure(f"process {self.pid} did not exit within {timeout} s") from None
        return self.process.returncode, stderr or ""

    def stop(self, sig=signal.SIGTERM, timeout=15):
        if self.process.poll() is None:
            self.process.send_signal(sig)
        try:
            return self.process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self.process.kill()
            return self.process.wait(timeout=5)

    def kill(self):
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait(timeout=5)


def pane_of(snapshot, path):
    """The first pane of the selected worktree's active tab, from the runtime snapshot."""
    return next((pane for pane in snapshot["panes"] if pane["id"] == path), None)


def selected_row(snapshot):
    return next((row for row in snapshot["sidebar"] if row.get("key", "").startswith("tree:") and row.get("selected")), None)


def row_for(snapshot, branch):
    return next((row for row in snapshot["sidebar"] if row["accessible"].startswith(branch + ", ")), None)


def row_for_path(snapshot, path):
    return next((row for row in snapshot["sidebar"] if row["key"] == f"tree:{path}"), {"accessible": "", "detail": ""})


def title_of(snapshot):
    return snapshot["title"]


def tab_count(snapshot, path):
    for entry in snapshot["tabsPerWorktree"]:
        if entry["path"] == path:
            return entry["tabs"]
    return 0


def main():
    scenario = Scenario()
    global_stops = []
    try:
        # 1. Help, version and a bad argument work with no display.
        no_display = {key: value for key, value in os.environ.items() if key != "DISPLAY"}
        no_display.update({"LANG": "C.UTF-8", "GTK_A11Y": "none", "HOME": str(scenario.home), "XDG_RUNTIME_DIR": str(scenario.runtime)})
        help_result = subprocess.run([str(STIRRO), "--help"], env=no_display, capture_output=True, text=True, timeout=20)
        version_result = subprocess.run([str(STIRRO), "--version"], env=no_display, capture_output=True, text=True, timeout=20)
        bogus = subprocess.run([str(STIRRO), "--bogus"], env=no_display, capture_output=True, text=True, timeout=20)
        expect(help_result.returncode == 0 and "Shortcuts:" in help_result.stdout, f"--help exits 0 with shortcuts (got {help_result.returncode})")
        expect(version_result.returncode == 0 and version_result.stdout.startswith("Stirro "), "--version exits 0")
        expect(bogus.returncode == 2 and "unknown argument" in bogus.stderr, f"an unknown argument exits 2 (got {bogus.returncode})")
        step(1, "--help and --version exit 0, --bogus exits 2, all without a display")

        # Set up: a second worktree to select while the first one waits for input.
        other = scenario.root / "other-worktree"
        git(scenario.repo, "worktree", "add", "-q", "-b", "other", str(other))

        # Launch A: add the fixture repository by command line.
        launch_a = scenario.launch(["--add", str(scenario.repo)])
        global_stops.append(launch_a)
        snapshot = launch_a.wait_runtime(lambda s: s.get("selected") == str(scenario.repo) and s["panes"] and s["panes"][0]["state"] != "Starting", 30, "the repository is added and selected")
        pane = snapshot["panes"][0]
        name = pane["session"]
        tmux_sessions_seen.add(name)
        expect(name, "the pane has a tmux session name")
        # The pane's shell starts first; its wrapper then creates the tmux session.
        wait_for(lambda: has_session(name), 15, "the pane runs inside a tmux session")
        expect(pane["state"] == "Shell", f"the pane is a live shell (state {pane['state']!r})")
        step(5, "--add with a folder that has é and an apostrophe adds it and selects it")
        step(2, "the window opens and the pane runs inside tmux")

        # 3. Idle CPU.
        before = cpu_seconds(launch_a.pid)
        time.sleep(5)
        used = (cpu_seconds(launch_a.pid) - before) / 5
        expect(used < 0.15, f"idle CPU {used:.1%} is at or above 15% of one core")
        step(3, f"idle CPU is {used:.1%} of one core (limit 15%)")

        # 4. SIGTERM and relaunch: the same shell, the marker is not rewritten, one session, saved tabs unchanged.
        launch_a.type_line(f"echo first > '{scenario.marker}'")
        wait_for(lambda: scenario.marker.exists(), 10, "the marker command ran in the shell")
        shell_before = pane_pid(name)
        marker_before = scenario.marker.stat().st_mtime_ns
        tabs_before = scenario.saved()["tabs"]
        code = launch_a.stop(signal.SIGTERM)
        expect(code == 0, f"SIGTERM quits Stirro with status 0 (got {code})")
        expect(process_alive(shell_before), "the shell survives Stirro quitting")
        settings_dir = scenario.config / "stirro"
        settings_dir.mkdir(parents=True, exist_ok=True)
        (settings_dir / "settings.json").write_text(json.dumps({"notifyAwaitingInput": True}), encoding="utf-8")
        launch_b = scenario.launch()
        global_stops.append(launch_b)
        snapshot = launch_b.wait_runtime(lambda s: s["panes"] and s["panes"][0]["session"] == name, 30, "the relaunch restores the pane")
        time.sleep(1.5)
        expect(pane_pid(name) == shell_before, "the relaunched pane is the same shell process")
        expect(scenario.marker.stat().st_mtime_ns == marker_before, "the marker was not rewritten (no command replay)")
        expect(scenario.saved()["tabs"] == tabs_before, "the saved tabs are unchanged by the relaunch")
        sessions = [line for line in tmux("list-sessions", "-F", "#{session_name}").stdout.splitlines() if line == name]
        expect(len(sessions) == 1, f"exactly one tmux session for the pane (found {len(sessions)})")
        step(4, "relaunch reattaches to the same shell, with no replay and one tmux session")

        # 6. A new tab with a permission prompt at the bottom waits for input; the title counts it.
        launch_b.keys("ctrl+shift+t")
        time.sleep(1)
        # A program that waits for an answer: `read` blocks, so no shell prompt follows the question.
        prompt = "for i in $(seq 80); do echo; done; read -r -p 'Overwrite? (y/n) ' answer"
        launch_b.type_line(prompt)
        second_tab_pane = wait_for(lambda: (lambda s: s and len(s["panes"]) == 2 and s)(launch_b.runtime()), 15, "the new tab has a pane")
        second_name = [p["session"] for p in second_tab_pane["panes"] if p["session"] != name][0]
        tmux_sessions_seen.add(second_name)
        snapshot = launch_b.wait_runtime(lambda s: s["title"] == "Stirro (1 waiting)", 25, "the title shows one waiting worktree")
        row = row_for(snapshot, "main")
        expect(row is not None and row["accessible"] == "main, Awaiting input", f"the sidebar says Awaiting input (got {row!r})")
        step(6, "a (y/n) prompt at the bottom of a new tab is detected: title '(1 waiting)'")

        # 7. Another worktree is selected: the first one keeps waiting; Ctrl+Shift+A returns to it.
        launch_b.control(f"select {other}")
        time.sleep(3)
        snapshot = launch_b.runtime()
        expect(snapshot["title"] == "Stirro (1 waiting)", "the worktree keeps waiting while another one is selected")
        expect(snapshot["selected"] == str(other), "the other worktree is selected")
        launch_b.keys("ctrl+shift+a")
        snapshot = launch_b.wait_runtime(lambda s: s["selected"] == str(scenario.repo), 10, "Ctrl+Shift+A jumps to the waiting worktree")
        step(7, "a waiting worktree stays waiting when another is selected; Ctrl+Shift+A jumps back")

        # 8. Answering the prompt clears the waiting state.
        launch_b.type_line("y")
        snapshot = launch_b.wait_runtime(lambda s: s["title"] == "Stirro", 25, "answering the prompt clears the waiting state")
        step(8, "answering the prompt clears the waiting state")

        # 9. Zoom in and reset, persisted in settings.json.
        launch_b.keys("ctrl+equal")
        settings_file = scenario.config / "stirro" / "settings.json"
        wait_for(lambda: settings_file.exists() and json.loads(settings_file.read_text())["fontScale"] == 1.1, 10, "Ctrl+= writes fontScale 1.1")
        launch_b.keys("ctrl+0")
        wait_for(lambda: json.loads(settings_file.read_text())["fontScale"] == 1.0, 10, "Ctrl+0 resets the zoom")
        step(9, "Ctrl+= writes 1.1 to settings.json and Ctrl+0 resets it")

        # 10. Close the active (second) tab: confirm with Tab and Return; its tmux session ends.
        launch_b.keys("ctrl+shift+w")
        time.sleep(1)
        launch_b.keys("Tab", "Return", newest=True)
        snapshot = launch_b.wait_runtime(lambda s: tab_count(s, str(scenario.repo)) == 1, 15, "the second tab is closed")
        wait_for(lambda: not has_session(second_name), 10, "closing the tab ends its tmux session")
        step(10, "Ctrl+Shift+W, then Tab and Return, closes the tab and ends its tmux session")

        # 11. New worktree from the keyboard.
        launch_b.keys("ctrl+shift+n")
        time.sleep(1)
        launch_b.type_line("linux-check", newest=True)
        snapshot = launch_b.wait_runtime(lambda s: s["header"] and s["header"][0] == "linux-check", 30, "the new worktree is created and selected")
        new_checkout = snapshot["selected"]
        expect(new_checkout.endswith("-linux-check") and pathlib.Path(new_checkout, ".git").exists(), "the new checkout exists")
        step(11, "Ctrl+Shift+N and 'linux-check' create and select a worktree")

        # 12. Remove it: the checkout goes, the branch stays (the removal window confirms with Ctrl+Return).
        launch_b.keys("ctrl+shift+Delete")
        wait_for(lambda: launch_b.named_windows("Remove worktree?"), 10, "the removal window opens")
        launch_b.keys("ctrl+Return", newest=True)
        wait_for(lambda: not pathlib.Path(new_checkout).exists(), 20, "the worktree checkout is removed")
        expect("linux-check" in git(scenario.repo, "branch", "--list", "linux-check"), "the branch is kept")
        step(12, "Ctrl+Shift+Delete with confirmation removes the checkout and keeps the branch")

        # 17. A prompt at the top of a fresh tab counts: the scan window ends at the last row with text.
        launch_b.keys("ctrl+shift+t")
        time.sleep(1)
        launch_b.type_line("read -r -p 'Continue? [y/N] ' answer")
        launch_b.wait_runtime(lambda s: s["title"] == "Stirro (1 waiting)", 25, "a [y/N] prompt at the top of a fresh tab is detected")
        step(17, "a [y/N] prompt at the top of a fresh tab gives the '(1 waiting)' title")

        # 19. Shrink the window and enlarge it again: the terminal keeps its width.
        main_window = launch_b.windows()[0]
        subprocess.run(["xdotool", "windowsize", str(main_window), "320", "200"], env=clean_env(), check=True, timeout=20)
        time.sleep(2)
        subprocess.run(["xdotool", "windowsize", str(main_window), "1100", "700"], env=clean_env(), check=True, timeout=20)
        launch_b.wait_runtime(lambda s: (s.get("activeTerminalWidth") or 0) >= 400, 15, "the terminal keeps its width after a shrink")
        step(19, "after shrinking the window to its minimum and enlarging it, the terminal is still wide")

        # 20. Ctrl+? opens the shortcut list; Escape closes it.
        launch_b.keys("ctrl+question")
        wait_for(lambda: launch_b.named_windows("Keyboard shortcuts"), 10, "the shortcut list opens")
        shortcut_window = launch_b.named_windows("Keyboard shortcuts")[-1]
        subprocess.run(["xdotool", "windowfocus", "--sync", str(shortcut_window)], env=clean_env(), check=False, capture_output=True, timeout=20)
        subprocess.run(["xdotool", "key", "Escape"], env=clean_env(), check=True, timeout=20)
        wait_for(lambda: not launch_b.named_windows("Keyboard shortcuts"), 10, "Escape closes the shortcut list")
        step(20, "Ctrl+? opens the shortcut list and Escape closes it")

        repo = str(scenario.repo)

        def active_panes(snapshot, path=repo):
            entry = next((e for e in snapshot["tabsPerWorktree"] if e["path"] == path), None)
            return entry["panes"][entry["active"]] if entry and entry["active"] is not None else 0

        # 22. Split the active tab left / right, then close the focused split.
        launch_b.control(f"select {repo}")
        time.sleep(1)
        before_split = {p["session"] for p in launch_b.runtime()["panes"]}
        launch_b.keys("ctrl+shift+d")
        snapshot = launch_b.wait_runtime(lambda s: active_panes(s) == 2 and len(s["panes"]) == len(before_split) + 1, 15, "Ctrl+Shift+D splits the tab")
        split_session = next(p["session"] for p in snapshot["panes"] if p["session"] not in before_split)
        tmux_sessions_seen.add(split_session)
        wait_for(lambda: has_session(split_session), 10, "the new split runs in its own tmux session")
        expect(snapshot["activePane"] and session_name(snapshot["activePane"]) == split_session, "the new split has the focus")
        launch_b.keys("ctrl+shift+w")
        time.sleep(1)
        launch_b.keys("Tab", "Return", newest=True)
        launch_b.wait_runtime(lambda s: active_panes(s) == 1, 15, "Ctrl+Shift+W closes the focused split")
        wait_for(lambda: not has_session(split_session), 10, "closing the split ends its tmux session")
        step(22, "Ctrl+Shift+D splits the tab into two tmux sessions; Ctrl+Shift+W closes only the focused split")

        # 23. The command palette runs "New terminal tab".
        tabs_before = tab_count(launch_b.runtime(), repo)
        launch_b.keys("ctrl+shift+p")
        wait_for(lambda: launch_b.named_windows("Command palette"), 10, "the palette opens")
        launch_b.type_line("new terminal", newest=True)
        launch_b.wait_runtime(lambda s: tab_count(s, repo) == tabs_before + 1, 15, "the palette's New terminal tab adds a tab")
        expect(not launch_b.named_windows("Command palette"), "the palette closes after running a command")
        step(23, "Ctrl+Shift+P, typing 'new terminal' and Return open a new tab")

        # 24. Find in the terminal.
        launch_b.type_line("echo stirro-find-marker")
        time.sleep(1)
        launch_b.keys("ctrl+shift+f")
        time.sleep(0.5)
        subprocess.run(["xdotool", "type", "--delay", "20", "--", "find-marker"], env=clean_env(), check=True, timeout=30)
        launch_b.wait_runtime(lambda s: s.get("lastFind") is True, 10, "Find locates text on the terminal")
        subprocess.run(["xdotool", "type", "--delay", "20", "--", "-zz-not-there"], env=clean_env(), check=True, timeout=30)
        launch_b.wait_runtime(lambda s: s.get("lastFind") is False, 10, "Find reports text that is not there")
        launch_b.keys("Escape")
        step(24, "Ctrl+Shift+F finds text shown in the terminal and reports text that is not there")

        # 25. The Changes view and the file browser.
        tracked = scenario.repo / "tracked.txt"
        tracked.write_text("one\n", encoding="utf-8")
        git(scenario.repo, "add", "tracked.txt")
        git(scenario.repo, "commit", "-q", "-m", "tracked")
        tracked.write_text("one changed\n", encoding="utf-8")
        launch_b.keys("ctrl+shift+g")
        launch_b.wait_runtime(lambda s: s["changesVisible"] and "tracked.txt" in s["statusText"] and s["diffLength"] > 0, 15, "Ctrl+Shift+G shows the working tree's changes")
        launch_b.wait_runtime(lambda s: any(row["key"] == f"tree:{repo}" and row["detail"] == "+1 −1" for row in s["sidebar"]), 15, "the sidebar counts changed lines")
        launch_b.keys("ctrl+shift+g")
        launch_b.wait_runtime(lambda s: not s["changesVisible"], 10, "Ctrl+Shift+G hides the Changes view")
        launch_b.keys("ctrl+shift+b")
        launch_b.wait_runtime(lambda s: s["filesVisible"] and (s["files"] or {}).get("location") == scenario.repo.name and "tracked.txt" in s["files"]["entries"], 10, "Ctrl+Shift+B shows the file browser at the worktree's folder")
        launch_b.keys("ctrl+shift+b")
        launch_b.wait_runtime(lambda s: not s["filesVisible"], 10, "Ctrl+Shift+B hides the file browser")
        git(scenario.repo, "checkout", "--", "tracked.txt")
        step(25, "the Changes view shows the diff, the sidebar shows +1 −1, and the file browser toggles")

        # 26. A click in the Changes file list puts that file's header at the top of the diff, also
        # past a long expanded file (rows not drawn yet have an estimated height) and for a file
        # already on screen (scrolling it into view alone would leave it where it is).
        for jump_file in ("jump-a.txt", "jump-c.txt"):
            (scenario.repo / jump_file).write_text("one\ntwo\nthree\n", encoding="utf-8")
        git(scenario.repo, "add", "jump-a.txt", "jump-c.txt")
        git(scenario.repo, "commit", "-q", "-m", "jump fixture")
        for jump_file in ("jump-a.txt", "jump-c.txt"):
            (scenario.repo / jump_file).write_text("one\ntwo changed\nthree\n", encoding="utf-8")
        (scenario.repo / "jump-b.txt").write_text("".join(f"long file line {n}\n" for n in range(900)), encoding="utf-8")
        (scenario.repo / "jump-d.txt").write_text("".join(f"tail file line {n}\n" for n in range(200)), encoding="utf-8")
        git(scenario.repo, "add", "jump-b.txt", "jump-d.txt")
        launch_b.keys("ctrl+shift+g")
        launch_b.wait_runtime(lambda s: s["changesVisible"] and (s.get("changesTop") or {}).get("file") == "jump-a.txt", 15, "the Changes view opens at the first file")
        for jump_file in ("jump-c.txt", "jump-d.txt", "jump-a.txt"):
            launch_b.control(f"changes-file {jump_file}")
            launch_b.wait_runtime(lambda s: (top := s.get("changesTop") or {}).get("file") == jump_file and top.get("header") and abs(top.get("offset", 99)) <= 2, 10, f"a click on {jump_file} in the file list puts its header at the top")
        launch_b.keys("ctrl+shift+g")
        launch_b.wait_runtime(lambda s: not s["changesVisible"], 10, "Ctrl+Shift+G hides the Changes view")
        git(scenario.repo, "reset", "-q", "--hard", "HEAD")
        step(26, "a click in the Changes file list puts the file's header at the top, past a long file and when already on screen")

        # 27. Pin, archive and Ctrl+1.
        launch_b.control(f"action-v win.pin-path {json.dumps(str(other))}")
        launch_b.wait_runtime(lambda s: str(other) in s["pinned"], 10, "the worktree is pinned")
        snapshot = launch_b.runtime()
        trees = [row for row in snapshot["sidebar"] if row["key"].startswith("tree:")]
        expect(trees[0]["key"] == f"tree:{other}" and trees[0]["accessible"].endswith(", pinned"), f"a pinned worktree comes first: {trees[0]}")
        launch_b.keys("ctrl+1")
        launch_b.wait_runtime(lambda s: s["selected"] == str(other), 10, "Ctrl+1 selects the first worktree")
        launch_b.keys("ctrl+2")
        launch_b.wait_runtime(lambda s: s["selected"] == repo, 10, "Ctrl+2 selects the second worktree")
        launch_b.control(f"action-v win.archive-path {json.dumps(str(other))}")
        launch_b.wait_runtime(lambda s: not any(row["key"] == f"tree:{other}" for row in s["sidebar"]), 10, "an archived worktree leaves the sidebar")
        launch_b.control("action win.show-archived")
        launch_b.wait_runtime(lambda s: any(row["key"] == f"tree:{other}" and "archived" in row["accessible"] for row in s["sidebar"]), 10, "Show archived lists it again")
        launch_b.control("action win.show-archived", f"action-v win.archive-path {json.dumps(str(other))}", f"action-v win.pin-path {json.dumps(str(other))}")
        launch_b.wait_runtime(lambda s: not s["pinned"] and not s["archived"], 10, "unpin and unarchive")
        step(27, "pinning puts a worktree first, Ctrl+1 and Ctrl+2 select by sidebar order, and archiving hides it until Show archived")

        # 28. stirro:// links: a new tab, and a folder that is added only after confirmation.
        tabs_before = tab_count(launch_b.runtime(), repo)
        launch_b.control(f"link stirro://new-tab?path={urllib.parse.quote(repo)}")
        launch_b.wait_runtime(lambda s: tab_count(s, repo) == tabs_before + 1, 15, "stirro://new-tab adds a tab")
        linked = scenario.root / "linked folder"
        linked.mkdir()
        windows_before = len(launch_b.windows())
        launch_b.control(f"link stirro://open?path={urllib.parse.quote(str(linked))}")
        wait_for(lambda: len(launch_b.windows()) > windows_before, 15, "stirro://open of a new folder asks first")
        expect(not any(row["key"] == f"root:{linked}" for row in launch_b.runtime()["sidebar"]), "nothing is added before confirmation")
        launch_b.keys("Tab", "Return", newest=True)
        launch_b.wait_runtime(lambda s: any(row["key"] == f"root:{linked}" for row in s["sidebar"]), 15, "the confirmed folder is added")
        launch_b.control(f"action-v win.remove-root {json.dumps(str(linked))}")
        time.sleep(1.5)
        launch_b.keys("Tab", "Return", newest=True)
        launch_b.wait_runtime(lambda s: not any(row["key"] == f"root:{linked}" for row in s["sidebar"]), 15, "the linked folder is removed again")
        step(28, "stirro://new-tab adds a tab; stirro://open asks before adding a new folder")

        # 29. Scripts: import stirro.json after review, run the primary script, restart it, and a Setup script on a new worktree.
        marker = scenario.root / "script-marker"
        setup_marker = scenario.root / "setup-marker"
        (scenario.repo / "stirro.json").write_text(json.dumps({"version": 1, "scripts": [
            {"id": "40000000-0000-4000-8000-000000000001", "name": "Marker", "kind": "run", "command": f"echo ran >> '{marker}'"},
            {"id": "40000000-0000-4000-8000-000000000002", "name": "Install", "kind": "setup", "command": f"printf '%s %s\\n' \"$STIRRO_SCRIPT_ID\" \"$STIRRO_BRANCH\" >> '{setup_marker}'"},
        ]}), encoding="utf-8")
        git(scenario.repo, "add", "stirro.json")
        git(scenario.repo, "commit", "-q", "-m", "scripts")
        launch_b.control("action win.import-scripts")
        wait_for(lambda: launch_b.named_windows("Import repository scripts?"), 10, "the import review opens")
        expect(not launch_b.runtime()["scripts"], "nothing is imported before the review is confirmed")
        launch_b.keys("Tab", "Return", newest=True)
        launch_b.wait_runtime(lambda s: s["scripts"] == ["Marker", "Install"], 10, "the reviewed scripts are imported")
        launch_b.keys("ctrl+shift+r")
        snapshot = launch_b.wait_runtime(lambda s: s["toolbarScriptTab"], 15, "Ctrl+Shift+R opens the script tab")
        wait_for(lambda: marker.exists() and marker.read_text().count("ran") == 1, 15, "the script ran once")
        for pane in snapshot["panes"]:
            tmux_sessions_seen.add(pane["session"])
        launch_b.control("action win.restart-script")
        wait_for(lambda: marker.read_text().count("ran") == 2, 15, "Restart runs the script again")
        launch_b.keys("ctrl+shift+n")
        time.sleep(1)
        launch_b.type_line("with-setup", newest=True)
        snapshot = launch_b.wait_runtime(lambda s: s["header"] and s["header"][0] == "with-setup", 30, "the new worktree is created")
        setup_checkout = snapshot["selected"]
        wait_for(lambda: setup_marker.exists() and "with-setup" in setup_marker.read_text(), 20, "the Setup script ran in the new worktree")
        expect("40000000-0000-4000-8000-000000000002" in setup_marker.read_text(), "the Setup script sees STIRRO_SCRIPT_ID")
        names = next(e["names"] for e in launch_b.runtime()["tabsPerWorktree"] if e["path"] == setup_checkout)
        expect(names == ["Terminal", "Install"], f"the Setup script has its own tab: {names}")
        step(29, "stirro.json is imported after review; Ctrl+Shift+R runs and Restart reruns the script; a new worktree runs its Setup script")

        # 30. Remove that worktree and delete its merged branch.
        launch_b.keys("ctrl+shift+Delete")
        wait_for(lambda: launch_b.named_windows("Remove worktree?"), 10, "the removal window opens")
        launch_b.keys("shift+Tab", "space", newest=True)
        launch_b.keys("ctrl+Return", newest=True)
        wait_for(lambda: not pathlib.Path(setup_checkout).exists(), 20, "the checkout is removed")
        wait_for(lambda: not git(scenario.repo, "branch", "--list", "with-setup").strip(), 10, "the merged branch is deleted")
        step(30, "the removal window's 'Also delete the branch if it is merged' deletes a merged branch")

        # 31. Rename a tab.
        launch_b.control(f"select {repo}")
        snapshot = launch_b.wait_runtime(lambda s: s["selected"] == repo and s["activePane"], 10, "the repository is selected")
        active_tab = next(p["tab"] for p in snapshot["panes"] if p["id"] == snapshot["activePane"])
        launch_b.control(f"action-v win.rename-tab {json.dumps([repo, active_tab]).replace('[', '(').replace(']', ')')}")
        wait_for(lambda: launch_b.named_windows("Rename terminal tab"), 10, "the rename window opens")
        launch_b.keys("ctrl+a", newest=True)
        launch_b.type_line("Logs", newest=True)
        launch_b.wait_runtime(lambda s: "Logs" in next(e["names"] for e in s["tabsPerWorktree"] if e["path"] == repo), 10, "the tab is renamed")
        step(31, "a tab can be renamed")

        # 32. A desktop notification when a worktree that is not in front starts waiting.
        # First answer the prompts left from earlier steps, so the next one is a new arrival.
        for pane in launch_b.runtime()["panes"]:
            if pane["session"]:
                tmux("send-keys", "-t", f"={pane['session']}:", "y", "Enter", check=False)
        launch_b.wait_runtime(lambda s: s["title"] == "Stirro", 25, "nothing is waiting")
        launch_b.control(f"select {other}")
        launch_b.wait_runtime(lambda s: s["selected"] == str(other), 10, "the other worktree is selected")
        tmux("send-keys", "-t", f"={name}:", "clear; for i in $(seq 40); do echo; done; read -r -p 'Apply the patch? (y/n) ' answer", "Enter")
        launch_b.wait_runtime(lambda s: repo in s["notifications"], 25, "a notification names the waiting worktree")
        tmux("send-keys", "-t", f"={name}:", "y", "Enter")
        launch_b.wait_runtime(lambda s: s["title"] == "Stirro", 25, "answering clears it")
        expect(launch_b.runtime()["notifications"].count(repo) == 1, "one notification per arrival")
        step(32, "with notifications on, a worktree that starts waiting in the background sends one notification")

        # 37. An agent that worked and went quiet in the background is finished, until its worktree is looked at.
        tmux("send-keys", "-t", f"={name}:", "clear; echo '(2s • esc to interrupt)'; sleep 4; clear; echo done", "Enter")
        launch_b.wait_runtime(lambda s: "Finished, your turn" in row_for_path(s, repo)["accessible"], 25, "the agent's worktree is finished")
        launch_b.wait_runtime(lambda s: s["notifications"].count(repo) == 2, 10, "it is announced once")
        launch_b.control(f"select {repo}")
        launch_b.focus()
        launch_b.wait_runtime(lambda s: "Finished" not in row_for_path(s, repo)["accessible"], 15, "looking at it clears it")
        step(37, "an agent that stops in the background is shown as finished, announced once, and cleared by looking at it")

        # 38. The wheel scrolls the history that tmux keeps; a key returns to the prompt. Full-screen programs get arrows.
        snapshot = launch_b.wait_runtime(lambda s: s["selected"] == repo and s["activePane"], 10, "the repository's terminal is active")
        wheel_session = next(p["session"] for p in snapshot["panes"] if p["id"] == snapshot["activePane"])

        def pane_value(variable):
            return tmux("display-message", "-p", "-t", f"={wheel_session}:", f"#{{{variable}}}").stdout.strip()

        def wheel(button, notches):
            main_window = launch_b.windows()[0]
            subprocess.run(["xdotool", "mousemove", "--window", str(main_window), "700", "400"], env=clean_env(), check=True, timeout=20)
            subprocess.run(["xdotool", "click", "--repeat", str(notches), "--delay", "30", str(button)], env=clean_env(), check=True, timeout=20)

        tmux("send-keys", "-t", f"={wheel_session}:", "clear; seq 1 300", "Enter")
        wait_for(lambda: "300" in tmux("capture-pane", "-p", "-t", f"={wheel_session}:").stdout, 10, "the output is there")
        wheel(4, 5)
        wait_for(lambda: pane_value("scroll_position") == "15", 10, "five notches scroll 15 lines back")
        wheel(5, 2)
        wait_for(lambda: pane_value("scroll_position") == "9", 10, "two notches scroll 6 lines forward")
        launch_b.focus()
        subprocess.run(["xdotool", "type", "--delay", "20", "--", "typed-while-back"], env=clean_env(), check=True, timeout=20)
        wait_for(lambda: pane_value("pane_in_mode") == "0" and "typed-while-back" in tmux("capture-pane", "-p", "-t", f"={wheel_session}:").stdout, 10, "typing returns to the prompt and loses no key")
        launch_b.keys("ctrl+u")
        launch_b.keys("shift+Prior")
        wait_for(lambda: int(pane_value("scroll_position") or 0) > 9, 10, "Shift+Page Up scrolls a page back")
        launch_b.keys("Escape")
        wait_for(lambda: pane_value("pane_in_mode") == "0", 10, "Escape returns to the prompt")
        tmux("send-keys", "-t", f"={wheel_session}:", "seq 1 300 | less", "Enter")
        wait_for(lambda: pane_value("alternate_on") == "1", 10, "less is open")
        wheel(5, 2)
        wait_for(lambda: tmux("capture-pane", "-p", "-t", f"={wheel_session}:").stdout.startswith("7\n"), 10, "less scrolls six lines")
        expect(pane_value("pane_in_mode") == "0", "the wheel does not take less into the history")
        tmux("send-keys", "-t", f"={wheel_session}:", "q")
        step(38, "the wheel and Shift+Page Up scroll the terminal's history, typing returns to the prompt, and less still scrolls")

        # 39. An existing branch is opened; new files and commits since the base are shown; ignored files go only as shown.
        git(scenario.repo, "branch", "fix#42")
        launch_b.keys("ctrl+shift+n")
        time.sleep(1)
        launch_b.type_line("fix#42", newest=True)
        snapshot = launch_b.wait_runtime(lambda s: s["header"] and s["header"][0] == "fix#42", 30, "the existing branch is opened")
        opened = pathlib.Path(snapshot["selected"])
        (opened / ".gitignore").write_text("cache/\n", encoding="utf-8")
        git(opened, "add", ".gitignore")
        git(opened, "commit", "-q", "-m", "ignore the cache")
        (opened / "new file.txt").write_text("one\ntwo\n", encoding="utf-8")
        (opened / "cache").mkdir()
        (opened / "cache" / "data").write_text("x", encoding="utf-8")
        launch_b.keys("ctrl+shift+g")
        uncommitted = launch_b.wait_runtime(lambda s: s["changesVisible"] and s["diffLength"] > 0, 15, "a new file is in the diff")["diffLength"]
        launch_b.wait_runtime(lambda s: row_for_path(s, str(opened))["detail"] == "+2 −0 ↑1", 25, "the sidebar counts the new file and the commit")
        launch_b.control("action-v win.changes-scope 'base'")
        launch_b.wait_runtime(lambda s: s["sinceBase"] and s["diffLength"] > uncommitted, 15, "Since base adds the commit")
        launch_b.control("action-v win.changes-scope 'uncommitted'")
        launch_b.wait_runtime(lambda s: not s["sinceBase"] and s["diffLength"] == uncommitted, 15, "Uncommitted leaves it out")
        launch_b.keys("ctrl+shift+g")
        (opened / "new file.txt").unlink()
        launch_b.keys("ctrl+shift+Delete")
        wait_for(lambda: launch_b.named_windows("Remove worktree?"), 10, "the removal window opens")
        (opened / "cache" / "data").write_text("y", encoding="utf-8")
        launch_b.keys("ctrl+Return", newest=True)
        wait_for(lambda: not opened.exists(), 20, "the checkout goes with its ignored folder")
        launch_b.wait_runtime(lambda s: s["selected"] == repo or launch_b.control(f"select {repo}"), 10, "the repository is selected again")
        step(39, "an existing branch is opened, new files and commits since the base are shown, and the removal window deletes ignored files it names")

        # 33. Settings opens with Ctrl+, and Escape closes it.
        launch_b.keys("ctrl+comma")
        wait_for(lambda: launch_b.named_windows("Settings"), 10, "Settings opens")
        launch_b.keys("Escape", newest=True)
        wait_for(lambda: not launch_b.named_windows("Settings"), 10, "Escape closes Settings")
        step(33, "Ctrl+, opens Settings and Escape closes it")

        # 18. A second copy in the same session stops at startup: exit 1, a message, nothing touched.
        state_before = scenario.state_file().stat().st_mtime_ns
        sessions_before = tmux("list-sessions", "-F", "#{session_name}", check=False).stdout
        second = scenario.launch()
        global_stops.append(second)
        code, stderr = second.exit_status(20)
        expect(code == 1, f"a second copy exits 1 (got {code})")
        expect("already running" in stderr, f"a second copy explains itself on stderr: {stderr!r}")
        expect(scenario.state_file().stat().st_mtime_ns == state_before, "a second copy does not touch the state file")
        expect(tmux("list-sessions", "-F", "#{session_name}", check=False).stdout == sessions_before, "a second copy does not touch tmux")
        step(18, "a second copy in the same session exits 1 with a message and touches neither tmux nor the state file")

        # 14. Quit with Ctrl+Shift+Q: status 0, the shell survives.
        launch_b.keys("ctrl+shift+q")
        code = launch_b.stop(signal.SIGTERM, timeout=15)
        expect(code == 0, f"Ctrl+Shift+Q exits with status 0 (got {code})")
        expect(has_session(name) and process_alive(pane_pid(name)), "the shell in its tmux session survives Ctrl+Shift+Q")
        step(14, "Ctrl+Shift+Q exits with status 0 and the shell survives")

        # 15. Without verification mode, the workspace file is in XDG_STATE_HOME with restrictive modes.
        launch_c = scenario.launch(verify=False)
        global_stops.append(launch_c)
        wait_for(lambda: scenario.state_file().exists(), 15, "the workspace file is written under XDG_STATE_HOME")
        time.sleep(1)
        state_dir_mode = (scenario.state / "stirro").stat().st_mode & 0o777
        file_mode = scenario.state_file().stat().st_mode & 0o777
        expect(state_dir_mode == 0o700, f"the state directory is 0700 (got {oct(state_dir_mode)})")
        expect(file_mode == 0o600, f"workspace.json is 0600 (got {oct(file_mode)})")
        expect(launch_c.stop(signal.SIGTERM) == 0, "the non-verification run quits with status 0")
        step(15, "workspace.json is in $XDG_STATE_HOME/stirro, mode 0600 in a 0700 directory")

        # 13. Remove the repository from Stirro: the folder and its files stay.
        launch_d = scenario.launch()
        global_stops.append(launch_d)
        launch_d.wait_runtime(lambda s: s["panes"], 30, "the relaunch shows the repository")
        launch_d.control(f"select {scenario.repo}")
        time.sleep(1.5)
        launch_d.control("action win.remove-repository")
        time.sleep(1.5)
        launch_d.keys("Tab", "Return", newest=True)
        snapshot = launch_d.wait_runtime(lambda s: not any(row["key"].startswith("root:") for row in s["sidebar"]), 20, "the repository is forgotten")
        expect((scenario.repo / ".git").exists(), "the repository files stay on disk")
        expect(launch_d.stop(signal.SIGTERM) == 0, "the session quits with status 0 before the next copy starts")
        step(13, "Remove Repository from Stirro forgets the folder and keeps its files")

        # 16. Plain shells (STIRRO_TMUX=none) with a leaked TMUX: no TMUX in the pane, a notice, a prompt detected from text.
        plain_repo = scenario.root / "plain-repo"
        plain_repo.mkdir()
        git(plain_repo, "init", "-q", "-b", "main")
        git(plain_repo, "commit", "-q", "--allow-empty", "-m", "initial")
        plain = scenario.launch(["--add", str(plain_repo)], extra={"STIRRO_TMUX": "none"})
        global_stops.append(plain)
        snapshot = plain.wait_runtime(lambda s: s["selected"] == str(plain_repo) and s["panes"], 30, "the plain-mode repository is selected")
        expect(snapshot["persistentNotice"] and "not persistent" in snapshot["persistentNotice"], "the plain-mode notice is shown")
        expect(snapshot["panes"][0]["session"] is None, "a plain pane has no tmux session")
        probe = scenario.root / "tmux-probe"
        plain.type_line(f"printf '%s' \"$TMUX\" > '{probe}'")
        wait_for(lambda: probe.exists(), 10, "the pane ran the TMUX probe")
        expect(probe.read_text() == "", "TMUX from the parent does not leak into the pane")
        children = subprocess.run(["pgrep", "-P", str(plain.pid)], capture_output=True, text=True).stdout.split()
        expect(children, "the plain shell is a child of Stirro")
        prompt = "for i in $(seq 80); do echo; done; read -r -p 'Continue? [Y/n] ' answer"
        plain.type_line(prompt)
        snapshot = plain.wait_runtime(lambda s: s["title"] == "Stirro (1 waiting)", 25, "a [Y/n] prompt is detected from VTE text")
        code = plain.stop(signal.SIGTERM)
        expect(code == 0, f"the plain-mode run quits with status 0 (got {code})")
        time.sleep(1)
        expect(all(not process_alive(int(pid)) for pid in children), "the plain shell ends when Stirro quits")
        step(16, "STIRRO_TMUX=none with a leaked TMUX: no leak, a notice, a [Y/n] prompt detected, the shell ends on quit")
        # 34. Quit and End Stirro Sessions ends every saved tmux session after confirmation.
        ender = scenario.launch(["--add", str(scenario.repo)])
        global_stops.append(ender)
        snapshot = ender.wait_runtime(lambda s: s["selected"] and s["panes"] and all(p["state"] != "Starting" for p in s["panes"]), 30, "the repository is back")
        ending = [p["session"] for p in snapshot["panes"] if p["session"]]
        tmux_sessions_seen.update(ending)
        wait_for(lambda: all(has_session(name) for name in ending), 15, "every pane has a tmux session")
        ender.control("action win.quit-end-sessions")
        time.sleep(1.5)
        ender.keys("Tab", "Return", newest=True)
        code, _ = ender.exit_status(20)
        expect(code == 0, f"Quit and End Stirro Sessions exits 0 (got {code})")
        expect(not any(has_session(name) for name in ending), "every saved session ended")
        step(34, "Quit and End Stirro Sessions asks, ends every saved tmux session and quits")

        # 21. A bad --add shows a titled error dialog that Escape closes.
        bad = scenario.launch(["--add", str(scenario.root / "no such folder")])
        global_stops.append(bad)
        bad.wait_runtime(lambda s: s.get("error") and "Choose an existing directory" in s["error"], 20, "the bad --add reports the folder")
        wait_for(lambda: len(bad.windows()) >= 2, 10, "the error dialog opens")
        bad.keys("Escape", newest=True)
        wait_for(lambda: len(bad.windows()) == 1, 10, "Escape closes the error dialog")
        step(21, "a bad --add shows an error dialog that Escape closes")

        # 35. The user's own order: a worktree and a repository move, Ctrl+1 follows, and a relaunch keeps it.
        ordering = Scenario()
        try:
            repo, side, second = ordering.repo, ordering.root / "side", ordering.root / "second"
            git(repo, "worktree", "add", "-q", "-b", "side", str(side))
            second.mkdir()
            git(second, "init", "-q", "-b", "main")
            git(second, "commit", "-q", "--allow-empty", "-m", "initial")

            def rows(*paths):
                wanted = [f"{kind}:{path}" for kind, path in paths]
                return lambda s: [row["key"] for row in s["sidebar"]] == wanted

            plain_shells = {"STIRRO_TMUX": "none"}
            mover = ordering.launch(["--add", str(repo), "--add", str(second)], extra=plain_shells)
            global_stops.append(mover)
            mover.wait_runtime(rows(("root", repo), ("tree", repo), ("tree", side), ("root", second), ("tree", second)), 30, "worktrees start in branch order")
            # What a drop does; the first one goes to another repository's worktree and is refused.
            mover.control(f"action-v win.move-tree {json.dumps([str(repo), str(repo), str(second)]).replace('[', '(').replace(']', ')')}")
            mover.control(f"action-v win.move-path-up {json.dumps(str(side))}")
            mover.wait_runtime(rows(("root", repo), ("tree", side), ("tree", repo), ("root", second), ("tree", second)), 10, "Move Up puts the worktree first")
            mover.control(f"action-v win.move-root {json.dumps([str(repo), str(second)]).replace('[', '(').replace(']', ')')}")
            moved = rows(("root", second), ("tree", second), ("root", repo), ("tree", side), ("tree", repo))
            mover.wait_runtime(moved, 10, "the repository moves below the other one")
            mover.keys("ctrl+2")
            mover.wait_runtime(lambda s: s["selected"] == str(side), 10, "Ctrl+2 follows the new order")
            expect(mover.stop(signal.SIGTERM) == 0, "the reordered session quits with status 0")
            expect(ordering.saved()["worktreeOrder"] == {str(repo): [str(side), str(repo)]}, "the order is saved")
            (ordering.verify / "stirro-runtime.json").unlink()
            again = ordering.launch(extra=plain_shells)
            global_stops.append(again)
            again.wait_runtime(moved, 30, "a relaunch keeps the order")
            again.control(f"action-v win.reset-order {json.dumps(str(side))}")
            again.wait_runtime(rows(("root", second), ("tree", second), ("root", repo), ("tree", repo), ("tree", side)), 10, "Reset Order sorts by branch again")
        finally:
            ordering.close()
        step(35, "a worktree and a repository keep the order the user gave them after a relaunch, until Reset Order")

        # 36. A relaunch opens only what was still open: running sessions and the selected worktree's tabs.
        restoring = Scenario()
        try:
            repo, second = restoring.repo, restoring.root / "second"
            second.mkdir()
            git(second, "init", "-q", "-b", "main")
            git(second, "commit", "-q", "--allow-empty", "-m", "initial")

            def relaunch(*args):
                (restoring.verify / "stirro-runtime.json").unlink(missing_ok=True)
                launch = restoring.launch(list(args))
                global_stops.append(launch)
                return launch

            def open_sessions(snapshot):
                return {p["session"] for p in snapshot["panes"] if p["state"] == "Shell"}

            opener = relaunch("--add", str(repo), "--add", str(second))
            snapshot = opener.wait_runtime(lambda s: s["selected"] == str(second) and len(open_sessions(s)) == 2, 30, "both repositories have a terminal")
            tmux_sessions_seen.update(open_sessions(snapshot))
            wait_for(lambda: all(has_session(name) for name in open_sessions(snapshot)), 15, "both terminals run in tmux")
            second_tab = restoring.saved()["tabs"][str(second)][0]["panes"][0]["id"]
            kept = session_name(second_tab)
            ended = next(name for name in open_sessions(snapshot) if name != kept)
            expect(opener.stop(signal.SIGTERM) == 0, "the first session quits with status 0")
            tmux("kill-session", "-t", f"={ended}")

            reopened = relaunch()
            reopened.wait_runtime(lambda s: open_sessions(s) == {kept}, 30, "the relaunch reattaches the running session")
            time.sleep(2)
            expect({p["session"] for p in reopened.runtime()["panes"]} == {kept}, "no shell is started in a worktree that is not selected")
            reopened.control(f"select {repo}")
            reopened.wait_runtime(lambda s: open_sessions(s) == {kept, ended}, 10, "selecting the worktree starts its saved terminal")
            wait_for(lambda: has_session(ended), 10, "the saved terminal runs in tmux again")
            reopened.keys("ctrl+shift+w")
            time.sleep(1)
            reopened.keys("Tab", "Return", newest=True)
            reopened.wait_runtime(lambda s: tab_count(s, str(repo)) == 0 and open_sessions(s) == {kept}, 15, "closing the last tab opens no other")
            expect(reopened.stop(signal.SIGTERM) == 0, "the second session quits with status 0")

            closed = relaunch()
            closed.wait_runtime(lambda s: s["selected"] == str(repo) and open_sessions(s) == {kept}, 30, "the relaunch selects the worktree without terminals")
            time.sleep(2)
            expect(tab_count(closed.runtime(), str(repo)) == 0, "the closed terminal stays closed after a relaunch")
            closed.keys("ctrl+shift+t")
            snapshot = closed.wait_runtime(lambda s: tab_count(s, str(repo)) == 1 and len(open_sessions(s)) == 2, 10, "Ctrl+Shift+T opens a terminal there")
            tmux_sessions_seen.update(open_sessions(snapshot))
        finally:
            restoring.close()
        step(36, "closed terminals stay closed after a relaunch, and other worktrees start no shell until selected")
    except Failure as failure:
        print(f"FAIL  {failure}", flush=True)
        for launch in global_stops:
            if launch.process.poll() is None:
                launch.kill()
        return 1
    finally:
        scenario.close()
    print(f"PASS: linux app check ({PASSED} of {CHECKS} steps)", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
