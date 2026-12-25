"""Exercise Stirro's actual Swift wrapper and cleanup with a PTY; no agent authentication."""
import errno
import json
import os
import pathlib
import pty
import select
import shlex
import shutil
import subprocess
import tempfile
import time
import uuid

repo = pathlib.Path(__file__).resolve().parents[1]
probe = repo / 'build/checks/terminal-backend-probe'
tmux = shutil.which('tmux') or next((p for p in ['/opt/homebrew/bin/tmux', '/usr/local/bin/tmux'] if os.access(p, os.X_OK)), None)
assert tmux, 'Install tmux with brew install tmux'
root = pathlib.Path(tempfile.mkdtemp(prefix="stirro tmux 'quoted' "))
session = 'stirro-check-' + str(uuid.uuid4())
sibling = 'stirro-check-' + str(uuid.uuid4())
# Only sessions of the old app may run in screen.
legacy = 'grove-check-' + str(uuid.uuid4())
older = 'grove-check-' + str(uuid.uuid4())
master = process = None
# This is a fresh PTY, not the parent agent terminal's multiplexer context.
# No LANG/LC_*: matches Stirro launched from Finder, which tmux must still treat as UTF-8.
env = {k: v for k, v in os.environ.items() if k not in ['STY', 'TMUX', 'TMUX_PANE', 'TMUX_TMPDIR', 'LANG', 'LC_ALL', 'LC_CTYPE']}
env.update(TERM='xterm-256color', STIRRO_PANE_ID=session, STIRRO_WORKTREE_PATH=str(root))

def tmux_run(*args):
    return subprocess.run([tmux, '-L', 'stirro', *args], env=env, capture_output=True, text=True)

def old_tmux_run(*args):
    return subprocess.run([tmux, '-L', 'grove', *args], env=env, capture_output=True, text=True)

def attach(name):
    global master, process
    script = subprocess.check_output([str(probe), 'wrapper', name, str(root)], text=True)
    master, slave = pty.openpty()
    process = subprocess.Popen(['/bin/zsh', '-c', script], stdin=slave, stdout=slave, stderr=slave,
                               cwd=root, env=env, start_new_session=True)
    os.close(slave)

def pump(seconds):
    end = time.monotonic() + seconds
    output = bytearray()
    while time.monotonic() < end:
        if select.select([master], [], [], min(.1, max(0, end-time.monotonic())))[0]:
            try:
                data = os.read(master, 65536)
                if not data: break
                output.extend(data)
            except OSError as error:
                if error.errno == errno.EIO: break
                raise
    return output

def send(command):
    os.write(master, (command + '\n').encode())
    pump(.5)

def wait_file(name):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if (root / name).exists(): return root / name
        assert process.poll() is None, 'Attached terminal exited before marker: ' + name
        pump(.1)
    raise AssertionError('Timed out waiting for ' + name)

def disconnect():
    global master, process
    pump(.5)
    process.wait(timeout=5)
    os.close(master); master = None; process = None

try:
    attach(session)
    pump(1)
    send("printf '%s' $$ > identity; printf '%s|%s|%s|%s' \"${STY-}\" \"$TERM\" \"$STIRRO_PANE_ID\" \"$STIRRO_WORKTREE_PATH\" > environment")
    pid = int(wait_file('identity').read_text())
    context = wait_file('environment').read_text().split('|')
    assert context == ['', 'tmux-256color', session, str(root)], context
    # GNU screen warning's exact installed Gemini predicate is Boolean(STY).
    assert not context[0], 'Gemini GNU screen detector would still trigger'
    assert tmux_run('show-options', '-gv', 'status').stdout.strip() == 'off'
    os.write(master, b"printf '\\356\\202\\240\\342\\224\\200\\n'\n")
    assert '─'.encode() in pump(1), 'tmux replaced Nerd Font/box-drawing output with ASCII'
    send("stty -echo -icanon; touch key-ready; dd bs=1 count=1 of=control-byte 2>/dev/null; stty sane")
    wait_file('key-ready')
    os.write(master, b'\x02')
    pump(.5)
    assert wait_file('control-byte').read_bytes() == b'\x02', 'tmux captured Ctrl-B'
    assert tmux_run('detach-client', '-s', '=' + session).returncode == 0
    disconnect(); os.kill(pid, 0)
    attach(session); pump(1)
    send("printf '%s' $$ > reattached")
    assert int(wait_file('reattached').read_text()) == pid, 'Reattach created another shell'
    assert tmux_run('list-sessions', '-F', '#{session_name}').stdout.splitlines().count(session) == 1
    # The wheel scrolls tmux's history; typing or a paste returns to the prompt.
    def pane(variable):
        return tmux_run('display-message', '-p', '-t', '=' + session + ':', '#{' + variable + '}').stdout.strip()
    def probe_run(*args):
        subprocess.run([str(probe), *args], check=True, env=env); pump(.3)
    # A server from an older Stirro has none of these keys; attaching reads the configuration again.
    tmux_run('unbind-key', '-a', '-T', 'copy-mode'); tmux_run('unbind-key', '-n', 'S-PPage')
    assert tmux_run('detach-client', '-s', '=' + session).returncode == 0
    disconnect(); attach(session); pump(1)
    send('clear; seq 1 300')
    probe_run('scroll', session, '3'); probe_run('scroll', session, '3'); probe_run('scroll', session, '-2')
    assert pane('scroll_position') == '4', 'The wheel does not scroll the history'
    send("touch typed-while-back")
    wait_file('typed-while-back')
    assert pane('pane_in_mode') == '0', 'Typing does not return to the prompt'
    os.write(master, b'\x1b[5;2~'); pump(.5)
    assert int(pane('scroll_position') or 0) > 5, 'Shift+Page Up does not scroll'
    probe_run('unscroll', session)
    assert pane('pane_in_mode') == '0', 'A paste would be lost while scrolled back'
    # A second pane must not reuse the first pane's context from the shared server.
    assert tmux_run('detach-client', '-s', '=' + session).returncode == 0
    disconnect()
    env['STIRRO_PANE_ID'] = sibling
    attach(sibling); pump(1)
    send("printf '%s' $$ > sibling-pid; printf '%s' \"$STIRRO_PANE_ID\" > sibling-context")
    sibling_pid = int(wait_file('sibling-pid').read_text())
    assert wait_file('sibling-context').read_text() == sibling
    subprocess.run([str(probe), 'end', session], check=True, env=env)
    assert tmux_run('has-session', '-t', '=' + session).returncode != 0
    assert tmux_run('has-session', '-t', '=' + sibling).returncode == 0
    os.kill(sibling_pid, 0)
    assert tmux_run('detach-client', '-s', '=' + sibling).returncode == 0
    disconnect()
    # A legacy screen shell reattaches with its original PID; no tmux replacement.
    subprocess.run(['/usr/bin/screen', '-U', '-dmS', legacy, '/bin/zsh', '-f'], env=env, cwd=root, check=True)
    attach(legacy); pump(1)
    send("printf '%s' $$ > legacy-pid")
    legacy_pid = int(wait_file('legacy-pid').read_text())
    assert old_tmux_run('has-session', '-t', '=' + legacy).returncode != 0
    subprocess.run(['/usr/bin/screen', '-S', legacy, '-X', 'detach'], capture_output=True, check=True)
    disconnect(); os.kill(legacy_pid, 0)
    attach(legacy); pump(1)
    send("printf '%s' $$ > legacy-reattached")
    assert int(wait_file('legacy-reattached').read_text()) == legacy_pid
    subprocess.run([str(probe), 'end', legacy], check=True, env=env)
    disconnect()
    # A tmux session that the old app started reattaches on its own server and ends there.
    assert old_tmux_run('new-session', '-d', '-s', older, '-c', str(root), '/bin/zsh', '-f').returncode == 0
    older_pid = old_tmux_run('display-message', '-p', '-t', '=' + older + ':', '#{pane_pid}').stdout.strip()
    attach(older); pump(1)
    send("printf '%s' $$ > older-pid")
    assert wait_file('older-pid').read_text() == older_pid, 'The old session was replaced'
    assert tmux_run('has-session', '-t', '=' + older).returncode != 0
    subprocess.run([str(probe), 'end', older], check=True, env=env)
    assert old_tmux_run('has-session', '-t', '=' + older).returncode != 0
    disconnect()
    # The server exits with its last session and leaves its socket: ending a pane then is not an error.
    for _ in range(2):
        subprocess.run([str(probe), 'end', sibling], check=True, env=env); time.sleep(.3)
    print(json.dumps(dict(result='pass', backend='tmux', tmux_version=subprocess.check_output([tmux, '-V'], text=True).strip(),
                          shell_pid=pid, no_screen_environment=True, ctrl_b_passes=True, same_pid_on_reattach=True,
                          sibling_survives_cleanup=True, separate_pane_context=True, legacy_screen_preserved=True,
                          fixture=str(root)), indent=2))
finally:
    for name in [session, sibling, legacy, older]:
        subprocess.run([str(probe), 'end', name], env=env, capture_output=True)
    if process is not None:
        try: process.wait(timeout=5)
        except subprocess.TimeoutExpired: process.terminate()
    if master is not None: os.close(master)
