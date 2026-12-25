#!/usr/bin/env python3
"""Checks that Stirro takes over from Grove, its name up to 0.5.0 (run by scripts/check-linux.sh):

  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_rename_check.py linux/target/debug/stirro

The first launch copies Grove's workspace and settings, reattaches the running
session on Grove's tmux server, and leaves Grove's files alone. While Grove
runs, Stirro asks to quit it first.
"""
import fcntl
import json
import os
import signal
import subprocess
import sys
import uuid

from linux_app_check import Failure, Scenario, clean_env, expect, process_alive, tmux, wait_for


def old_tmux(*args):
    return subprocess.run(["tmux", "-L", "grove", *args], env=clean_env(), capture_output=True, text=True, timeout=20)


def main():
    scenario = Scenario()
    pane, tab = str(uuid.uuid4()).upper(), str(uuid.uuid4()).upper()
    old_session, repo, new_session = f"grove-{pane}", str(scenario.repo), None
    try:
        # What Grove 0.5.0 leaves behind: saved files, a lock file, and a session on its own tmux server.
        saved = json.dumps({
            "roots": [repo], "selected": repo, "activeTabs": {repo: tab}, "pinned": [], "archived": [], "scripts": [],
            "tabs": {repo: [{"id": tab, "name": "From Grove", "vertical": True, "panes": [{"id": pane, "title": "Shell", "environment": {}}]}]},
        })
        (scenario.state / "grove").mkdir()
        (scenario.state / "grove" / "workspace.json").write_text(saved, encoding="utf-8")
        (scenario.config / "grove").mkdir()
        (scenario.config / "grove" / "settings.json").write_text('{"fontSize": 17}', encoding="utf-8")
        (scenario.runtime / "grove").mkdir(mode=0o700)
        started = old_tmux("new-session", "-d", "-s", old_session, "-c", repo, "/bin/bash", "--norc")
        expect(started.returncode == 0, f"the old session starts: {started.stderr}")
        shell = int(old_tmux("display-message", "-p", "-t", f"={old_session}:", "#{pane_pid}").stdout)

        # While Grove holds its lock, Stirro asks to quit it and touches nothing.
        with open(scenario.runtime / "grove" / "instance.lock", "w", encoding="utf-8") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            blocked = scenario.launch()
            wait_for(blocked.windows, 15, "Stirro asks to quit Grove first")
            blocked.keys("Return")
            code, stderr = blocked.exit_status(15)
            expect(code == 1 and "Quit Grove first" in stderr, f"Stirro stops while Grove runs (got {code}: {stderr!r})")
            expect(not (scenario.state / "stirro").exists(), "nothing is copied while Grove runs")
        print("ok     1 while Grove runs, Stirro asks to quit it first", flush=True)

        launch = scenario.launch()
        snapshot = launch.wait_runtime(lambda s: s["selected"] == repo and any(p["session"] == old_session for p in s["panes"]), 20, "the Grove workspace and its terminal are open")
        expect([p["session"] for p in snapshot["panes"]] == [old_session], "only the saved terminal is open")
        wait_for(lambda: old_tmux("list-clients", "-t", f"={old_session}").stdout.strip(), 15, "Stirro is attached to the old session")
        expect(process_alive(shell), "the shell is the same process")
        expect('"fontSize": 17' in (scenario.config / "stirro" / "settings.json").read_text(encoding="utf-8"), "the settings are copied")
        expect((scenario.state / "grove" / "workspace.json").read_text(encoding="utf-8") == saved, "Grove's own files are unchanged")
        print("ok     2 the first launch has Grove's workspace, settings and running terminal", flush=True)

        # New terminals run on Stirro's server, and scripts see both variable names.
        launch.control("action win.new-tab")
        snapshot = launch.wait_runtime(lambda s: len(s["panes"]) == 2, 20, "a new tab opens")
        new_session = next(p["session"] for p in snapshot["panes"] if p["session"] != old_session)
        expect(new_session.startswith("stirro-"), f"the new session has the new name ({new_session})")
        wait_for(lambda: tmux("has-session", "-t", f"={new_session}", check=False).returncode == 0, 15, "it runs on Stirro's server")
        marker = scenario.root / "names"
        tmux("send-keys", "-t", f"={new_session}:", f"echo \"$STIRRO_PANE_ID $GROVE_PANE_ID\" > '{marker}'", "Enter")
        wait_for(lambda: marker.exists() and marker.read_text(encoding="utf-8").strip(), 10, "the shell writes its variables")
        names = marker.read_text(encoding="utf-8").split()
        expect(len(names) == 2 and names[0] == names[1], f"both names are set ({names})")
        print("ok     3 a new terminal runs on Stirro's server with the old variable names too", flush=True)

        expect(launch.stop(signal.SIGTERM) == 0, "Stirro quits")
        expect(process_alive(shell), "the old session survives Quit")
        again = scenario.launch()
        again.wait_runtime(lambda s: any(p["session"] == old_session for p in s["panes"]), 20, "a second launch still finds the old session")
        expect(process_alive(shell), "the shell is still the same process")
        print("ok     4 the old terminal survives another quit and launch", flush=True)
        print("PASS: linux rename check (4 of 4 steps)")
        return 0
    except Failure as failure:
        print(f"FAIL  {failure}", flush=True)
        return 1
    finally:
        if new_session:
            tmux("kill-session", "-t", f"={new_session}", check=False)
        old_tmux("kill-session", "-t", f"={old_session}")
        scenario.close()


if __name__ == "__main__":
    os.environ.setdefault("GTK_A11Y", "none")
    sys.exit(main())
