import Foundation
let agentScreen = ["", "╭──────────────────────────────────────────────╮", "│ Bash command                                 │", "│   npm install --save-dev typescript          │", "│ Do you want to proceed?                      │", "│ ❯ 1. Yes                                     │", "│   2. Yes, and don't ask again                │", "│   3. No, and tell Claude what to do          │", "╰──────────────────────────────────────────────╯", "", "", ""]
let shellScreen = (0..<11).map { "drwxr-xr-x  4 user staff  128 Nov 29 10:4\($0) some-directory-name-\($0)" } + ["user@host ~/src/stirro (main) $"]
let busyScreen = (0..<10).map { "  ⎿  Reading file Sources/Stirro/File\($0).swift…" } + ["✻ Thinking… (12s · esc to interrupt)", ""]
var porcelain = ""
for i in 0..<20 { porcelain += "worktree /Users/me/src/.stirro-worktrees/stirro/abcd\(i)-feature-\(i)\0HEAD 0123456789abcdef0123456789abcdef01234567\0branch refs/heads/feature/\(i)\0\0" }
benchO("opt prompt-agent", 20000) { awaitsO(agentScreen) ? 1 : 0 }
benchO("opt prompt-shell", 20000) { awaitsO(shellScreen) ? 1 : 0 }
benchO("opt prompt-busy", 20000) { awaitsO(busyScreen) ? 1 : 0 }
benchO("opt parse-20", 20000) { parseO(porcelain) }
benchO("posix_spawn git list", 200) { spawnGit(CommandLine.arguments[1]) }
