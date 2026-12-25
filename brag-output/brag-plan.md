# /brag-slim plan: Stirro

Made with [/brag-slim](https://github.com/latent-spaces/brag). Tone: `polished`, landscape, 21 s, 120 BPM.

- **What it is:** a desktop app for macOS and Linux that gives every coding task its own Git worktree and terminal.
- **For whom:** developers who run several coding agents on one repository.
- **Angle:** several agents work quietly and one *stirs*. The amber dot means the same thing everywhere: the `?` in the sidebar, the commit in the logo and the two-note sound.
- **Real product:** all app footage is a recording of the Linux app (`work/demo.py`). The repositories, branches and agents are made up. No numbers are claimed.
- **Look:** the app's dark theme, lime `#b5e682`, amber `#ff9f0a`, Inter and JetBrains Mono, icon from `Resources/AppIcon.svg`.

| Time | Scene | On screen |
|---|---|---|
| 0-3 s | Hook | The sidebar, close up. "Four agents. One repo." At 1.5 s one turns to `?`: "One is waiting for you." |
| 3-7 s | Reveal | The S is drawn like a branch, then the amber commit lands. "A worktree and a terminal for every coding task." |
| 7-11 s | Worktree | A new worktree is typed and created. "Every task gets its own branch and folder." |
| 11-15 s | Attention | The `?` appears, the shortcut is pressed, the question is answered. "One shortcut jumps to the agent that needs you." |
| 15-18 s | Review | The Changes view. "Review every change before you commit." |
| 18-21 s | End | Icon, name, "For macOS and Linux. No account, no telemetry.", repository address |

## Build it again

1. Run `work/demo.py` as its header says.
2. Extract the frames: `ffmpeg -i OUT/take.mkv -vf crop=2384:1384:8:8 -q:v 2 -fps_mode passthrough work/footage/%04d.jpg`. After a new recording, update the frame numbers in `CLIP` in `work/video.html`.
3. In `work/`: `python3 music.py` (needs NumPy and SciPy), `node render.js` and `node render.js 2.4` (need Playwright).
4. Copy `stills/t2.40.png` over `frames/f0000.png` (the poster is the first frame), then
   `ffmpeg -framerate 30 -i frames/f%04d.png -i audio.wav -c:v libx264 -crf 19 -pix_fmt yuv420p -c:a aac -b:a 192k -t 21 -movflags +faststart ../brag.mp4`.
