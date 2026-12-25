#!/usr/bin/env python3
"""Runs the real Linux app on a made-up workspace, takes the screenshots and records the launch video's footage.

  cargo build --release --locked --manifest-path linux/Cargo.toml
  xvfb-run -a -s "-screen 0 2400x1400x24" sh -c 'openbox & python3 brag-output/work/demo.py linux/target/release/stirro OUT'

It writes OUT/{running,waiting,jumped,changes}.png, OUT/take.mkv and OUT/marks.json (when each step happened).
The repositories, branches and agents are fictional; everything else on screen is the app. Needs openbox,
xdotool, ImageMagick and ffmpeg. docs/images/ holds the screenshots without the 8 px window border.
"""
import json, os, pathlib, subprocess, sys, time

binary, out = sys.argv[1:3]
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "Checks")); sys.argv = ["x", binary]
import linux_app_check as c
out = pathlib.Path(out); out.mkdir(parents=True, exist_ok=True)
s = c.Scenario()
home = s.home; code = home / "code"; bin_ = home / "bin"; bin_.mkdir(parents=True)
AGENT = r'''#!/usr/bin/env python3
import sys, time, pathlib, select, tty, termios
G, D, O, R, X = "\033[38;5;114m", "\033[2m", "\033[38;5;214m", "\033[38;5;203m", "\033[0m"
out = lambda t: (sys.stdout.write(t), sys.stdout.flush())
task = sys.argv[1]; start = time.monotonic()
out(f"\033[?1049h\033[?25l\033[H\033[2J\n  {G}agent{X}  {task}\n\n")
def work(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        out(f"\r\033[K\n\033[K  {G}{'✳✶✻✽'[int(time.monotonic() * 4) % 4]}{X} Working… {D}({int(time.monotonic() - start) + 40}s · esc to interrupt){X}\033[A\r"); time.sleep(.12)
def step(t, d=.7, m="›", c=G):
    out(f"\r\033[J  {c}{m}{X} {t}\n"); work(d)
if "login" in task:
    step("Read src/auth/session.ts"); step("Read src/auth/redirect.ts"); step(f"Edited src/auth/redirect.ts  {G}+6{X} {R}-1{X}"); step(f"Added test/redirect.test.ts  {G}+6{X}"); step("Running npm test", 600)
elif "flaky" in task:
    step("Read test/upload.test.ts"); step("Found a race: the test reads before the flush ends"); step("Plan: await flush(), then remove the retry", .5)
    while not pathlib.Path(sys.argv[2]).exists(): work(.1)
    out(f"\r\033[J\n  {O}Do you want to proceed? (y/n){X} \033[?25h"); input(); out("\033[?25l")
    out("\n"); step(f"Edited test/upload.test.ts  {G}+3{X} {R}-1{X}", .9); step("Running the test 50 times", 600)
elif "guide" in task:
    step("Read README.md", 3); step("Wrote docs/setup.md", 3); out(f"\r\033[J  {G}✓{X} The setup guide is ready.\n\n  {D}Type a message{X}"); time.sleep(600)
else:
    step("Read src/ui/TabBar.tsx"); step("Split it into TabItem and TabStrip"); step("Updating 9 imports", 600)
'''
DEV = r'''#!/usr/bin/env python3
import time
print("\n  \033[38;5;114mdev server\033[0m  ready on http://localhost:5173\n", flush=True)
for i, p in enumerate(["/", "/login", "/login?next=/orders", "/orders", "/orders/42"]): print(f"  \033[2mGET\033[0m {p:<22} \033[38;5;114m200\033[0m  \033[2m{[12, 8, 9, 21, 17][i]} ms\033[0m", flush=True)
print("\033[?25l", end="", flush=True); time.sleep(600)
'''
(bin_ / "dev").write_text(DEV); (bin_ / "dev").chmod(0o755)
(bin_ / "agent").write_text(AGENT); (bin_ / "agent").chmod(0o755)
rc = 'export PATH="$HOME/bin:$PATH"\nPS1="\\[\\e[38;5;114m\\]\\$(git branch --show-current 2>/dev/null)\\[\\e[0m\\] $ "\nPROMPT_COMMAND=\nset +o history\n'
for n in (".bashrc", ".bash_profile"): (home / n).write_text(rc)
def repo(name, files):
    r = code / name; r.mkdir(parents=True); c.git(r, "init", "-q", "-b", "main")
    for p, t in files.items(): (r / p).parent.mkdir(parents=True, exist_ok=True); (r / p).write_text(t)
    c.git(r, "add", "-A"); c.git(r, "commit", "-qm", "Start"); return r
REDIRECT = '''import { readSession } from "./session";

const LOGIN = "/login";

export function redirectAfterLogin(request: Request): string {
  const url = new URL(request.url);
  const next = url.searchParams.get("next");
  if (!readSession(request)) {
    return LOGIN;
  }
  return next ?? "/";
}
'''
REDIRECT2 = '''import { readSession } from "./session";

const LOGIN = "/login";
const HOME = "/";

export function redirectAfterLogin(request: Request): string {
  const url = new URL(request.url);
  const next = url.searchParams.get("next");
  if (!readSession(request)) {
    return LOGIN;
  }
  // Going back to the login page would redirect forever.
  if (next === null || next.startsWith(LOGIN)) {
    return HOME;
  }
  return next;
}
'''
TEST = '''import { flush, upload } from "../src/upload";

test("uploads a file", async () => {
  await upload("report.pdf");
  retry(3, () => expect(stored()).toBe(1));
});
'''
web = repo("acme-web", {"README.md": "# Acme web\n", "package.json": "{}\n", "src/auth/redirect.ts": REDIRECT, "src/auth/session.ts": "export function readSession(request: Request) {\n  return request.headers.get(\"cookie\");\n}\n", "src/ui/TabBar.tsx": "export const TabBar = () => null;\n", "test/upload.test.ts": TEST})
api = repo("acme-api", {"README.md": "# Acme API\n"})
trees = {}
def tree(r, b):
    p = code / ".stirro-worktrees" / r.name / b.replace("/", "-"); p.parent.mkdir(parents=True, exist_ok=True)
    c.git(r, "worktree", "add", "-q", "-b", b, str(p)); trees[b] = p; return p
login = tree(web, "feature/login-flow"); flaky = tree(web, "fix/flaky-ci"); docs = tree(web, "docs/setup-guide"); tabs = tree(web, "refactor/tab-bar"); rate = tree(api, "feature/rate-limits")
(login / "src/auth/redirect.ts").write_text(REDIRECT2); (login / "test/redirect.test.ts").write_text('import { redirectAfterLogin } from "../src/auth/redirect";\n\ntest("does not loop on the login page", () => {\n  const request = new Request("https://acme.test/?next=/login");\n  expect(redirectAfterLogin(request)).toBe("/");\n});\n')
(docs / "docs").mkdir(); (docs / "docs/setup.md").write_text("# Setup\n\nInstall, then run.\n"); (tabs / "src/ui/TabBar.tsx").write_text("export const TabBar = () => <TabStrip />;\n")
gate = s.root / "gate"
d = s.config / "stirro"; d.mkdir(parents=True, exist_ok=True); (d / "settings.json").write_text(json.dumps({"appearance": "dark", "fontFamily": "JetBrains Mono", "fontSize": 13}))
W, H = 2400, 1400
def shot(n): subprocess.run(["import", "-window", "root", str(out / f"{n}.png")], check=True)
try:
    l = s.launch(["--add", str(api), "--add", str(web)], extra={"GDK_SCALE": "2", "HOSTNAME": "demo"})
    l.wait_runtime(lambda r: r["panes"], 20, "up"); w = c.wait_for(l.windows, 10, "window")[0]
    subprocess.run(["xdotool", "windowmove", str(w), "0", "0", "windowsize", str(w), str(W), str(H)], check=True)
    def go(p):
        l.control(f"select {p}"); r = l.wait_runtime(lambda r: r["selected"] == str(p) and r["panes"] and all(q["state"] != "Starting" for q in r["panes"]), 20, f"select {p}")
        for q in r["panes"]: c.tmux_sessions_seen.add(q["session"])
        time.sleep(1.0)
    def run(p, t): go(p); l.type_line(f"clear; {t}"); time.sleep(.4)
    run(docs, "agent 'write the setup guide'"); run(tabs, "agent 'split the tab bar'")
    go(flaky); l.type_line(f"flaky() {{ agent 'stop the flaky upload test' {gate}; }}; clear; flaky")
    run(login, "agent 'fix the login redirect loop'"); l.keys("ctrl+shift+e"); time.sleep(1.5); l.type_line("clear; dev"); time.sleep(.5)
    for q in l.runtime()["panes"]: c.tmux_sessions_seen.add(q["session"])
    time.sleep(3.5); shot("running")
    rec = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-framerate", "30", "-video_size", f"{W}x{H}", "-i", os.environ["DISPLAY"], "-c:v", "libx264", "-preset", "ultrafast", "-crf", "10", "-pix_fmt", "yuv444p", str(out / "take.mkv")], stdin=subprocess.PIPE)
    c.wait_for(lambda: (out / "take.mkv").exists() and (out / "take.mkv").stat().st_size > 0, 10, "recording"); t0 = time.monotonic(); marks = {}
    def mark(n): marks[n] = round(time.monotonic() - t0, 2)
    time.sleep(1.5)
    l.focus(); mark("new"); subprocess.run(["xdotool", "key", "ctrl+shift+n"]); time.sleep(1.0); mark("typed")
    subprocess.run(["xdotool", "type", "--delay", "70", "feature/dark-mode"]); time.sleep(.6); mark("enter"); subprocess.run(["xdotool", "key", "Return"])
    l.wait_runtime(lambda r: any(x["accessible"].startswith("feature/dark-mode") and x["selected"] for x in r["sidebar"]), 15, "created"); mark("created"); time.sleep(2.2)
    l.control(f"select {login}"); time.sleep(1.6); mark("gate"); gate.touch()
    l.wait_runtime(lambda r: any("flaky-ci, Awaiting" in x["accessible"] for x in r["sidebar"]), 20, "waits"); mark("waiting"); time.sleep(2.5)
    shot("waiting")
    l.focus(); mark("jump"); subprocess.run(["xdotool", "key", "ctrl+shift+a"]); time.sleep(1.6)
    print("selected flaky:", l.runtime()["selected"] == str(flaky)); shot("jumped"); mark("answer"); subprocess.run(["xdotool", "type", "y"]); time.sleep(.35); subprocess.run(["xdotool", "key", "Return"]); time.sleep(3)
    l.control(f"select {login}"); time.sleep(1); l.focus(); mark("changes"); subprocess.run(["xdotool", "key", "ctrl+shift+g"]); time.sleep(3)
    rec.communicate(b"q", timeout=20); shot("changes")
    (out / "marks.json").write_text(json.dumps(marks)); print(marks)
    l.stop()
finally:
    root = str(s.root)
    for line in c.tmux('ls', '-F', '#{session_name}\t#{session_path}', check=False).stdout.splitlines():
        name, path = line.split('\t')
        if path.startswith(root): c.tmux_sessions_seen.add(name)
    s.close()
