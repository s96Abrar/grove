#!/usr/bin/env python3
"""Runs the Linux app under a headless Wayland compositor (Weston) and drives it
through the verification control file (xdotool is X11-only):

    python3 Checks/linux_wayland_check.py linux/target/debug/stirro

Checks that GTK uses Wayland (no DISPLAY is set), the pane runs in tmux, a
split and a new tab work, the window title follows a waiting prompt, and
SIGTERM quits with status 0 while the shell survives.
"""
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import time

if len(sys.argv) != 2:
    sys.exit("usage: linux_wayland_check.py PATH_TO_STIRRO_BINARY")
STIRRO = pathlib.Path(sys.argv[1]).resolve()
if not shutil.which("weston"):
    sys.exit("weston is required (sudo apt install weston)")


def wait_for(predicate, timeout, message):
    deadline = time.monotonic() + timeout
    value = None
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.25)
    raise SystemExit(f"FAIL  {message} (last value: {value!r})")


def tmux(*args):
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE", "TMUX_TMPDIR")}
    return subprocess.run(["tmux", "-L", "stirro", *args], env=env, capture_output=True, text=True, timeout=20)


def main():
    root = pathlib.Path(tempfile.mkdtemp(prefix="stirro-wayland-check-"))
    runtime = root / "runtime"
    runtime.mkdir(mode=0o700)
    verify = root / "verify"
    verify.mkdir()
    repo = root / "repo"
    repo.mkdir()
    for args in (["init", "-q", "-b", "main"], ["-c", "user.name=C", "-c", "user.email=c@e", "commit", "-q", "--allow-empty", "-m", "i"]):
        subprocess.run(["git", "-C", str(repo), *args], check=True)
    base = {key: value for key, value in os.environ.items() if key not in ("DISPLAY", "WAYLAND_DISPLAY", "TMUX")}
    base.update({"XDG_RUNTIME_DIR": str(runtime), "HOME": str(root), "LANG": "C.UTF-8", "GTK_A11Y": "none", "SHELL": "/bin/bash"})
    socket = "stirro-wayland-check"
    weston = subprocess.Popen(["weston", "--backend=headless", f"--socket={socket}", "--idle-time=0"], env=base, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    sessions = []
    stirro = None
    try:
        wait_for(lambda: (runtime / socket).exists(), 20, "weston starts")
        env = dict(base, WAYLAND_DISPLAY=socket, GDK_BACKEND="wayland", STIRRO_VERIFY_PATH=str(verify), XDG_STATE_HOME=str(root / "state"), XDG_CONFIG_HOME=str(root / "config"))
        stirro = subprocess.Popen([str(STIRRO), "--add", str(repo)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

        def snapshot():
            try:
                return json.loads((verify / "stirro-runtime.json").read_text(encoding="utf-8"))
            except (OSError, ValueError):
                return None

        def control(line):
            with open(verify / "stirro-control", "a", encoding="utf-8") as handle:
                handle.write(line + "\n")

        state = wait_for(lambda: (s := snapshot()) and s["panes"] and all(p["state"] == "Shell" for p in s["panes"]) and s, 30, "Stirro opens on Wayland with a live shell")
        sessions = [pane["session"] for pane in state["panes"]]
        wait_for(lambda: all(tmux("has-session", "-t", f"={name}").returncode == 0 for name in sessions), 15, "the pane runs in tmux")
        print("ok     1 Stirro runs on Wayland (no DISPLAY) with its pane in tmux", flush=True)
        control("action win.split-right")
        state = wait_for(lambda: (s := snapshot()) and len(s["panes"]) == 2 and s, 15, "a split adds a pane")
        control("action win.new-tab")
        state = wait_for(lambda: (s := snapshot()) and len(s["panes"]) == 3 and s, 15, "a new tab adds a pane")
        sessions = [pane["session"] for pane in state["panes"]]
        print("ok     2 a split and a new tab each start a terminal", flush=True)
        newest = sessions[-1]
        wait_for(lambda: tmux("has-session", "-t", f"={newest}").returncode == 0, 15, "the new tab's session exists")
        tmux("send-keys", "-t", f"={newest}:", "read -r -p 'Continue? (y/n) ' answer", "Enter")
        wait_for(lambda: (s := snapshot()) and s["title"] == "Stirro (1 waiting)", 25, "the title shows the waiting prompt")
        print("ok     3 a (y/n) prompt gives the '(1 waiting)' title", flush=True)
        stirro.send_signal(signal.SIGTERM)
        code = stirro.wait(timeout=20)
        if code != 0:
            raise SystemExit(f"FAIL  SIGTERM quits with status 0 (got {code}): {stirro.stderr.read()[-2000:]}")
        if tmux("has-session", "-t", f"={sessions[0]}").returncode != 0:
            raise SystemExit("FAIL  the shell's tmux session survives quitting")
        print("ok     4 SIGTERM quits with status 0 and tmux sessions keep running", flush=True)
    finally:
        if stirro and stirro.poll() is None:
            stirro.kill()
        for name in sessions:
            tmux("kill-session", "-t", f"={name}")
        weston.terminate()
        try:
            weston.wait(timeout=10)
        except subprocess.TimeoutExpired:
            weston.kill()
        shutil.rmtree(root, ignore_errors=True)
    print("PASS: Wayland check (4 of 4 steps)")


if __name__ == "__main__":
    main()
