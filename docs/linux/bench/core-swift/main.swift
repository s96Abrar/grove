import Foundation
let agentScreen = ["", "╭──────────────────────────────────────────────╮", "│ Bash command                                 │", "│   npm install --save-dev typescript          │", "│ Do you want to proceed?                      │", "│ ❯ 1. Yes                                     │", "│   2. Yes, and don't ask again                │", "│   3. No, and tell Claude what to do          │", "╰──────────────────────────────────────────────╯", "", "", ""]
let shellScreen = (0..<11).map { "drwxr-xr-x  4 user staff  128 Nov 29 10:4\($0) some-directory-name-\($0)" } + ["user@host ~/src/stirro (main) $"]
let busyScreen = (0..<10).map { "  ⎿  Reading file Sources/Stirro/File\($0).swift…" } + ["✻ Thinking… (12s · esc to interrupt)", ""]
var porcelain = ""
for i in 0..<20 { porcelain += "worktree /Users/me/src/.stirro-worktrees/stirro/abcd\(i)-feature-\(i)\0HEAD 0123456789abcdef0123456789abcdef01234567\0branch refs/heads/feature/\(i)\0\0" }
func parse(_ output: String) -> [Worktree] {
  var result: [Worktree] = [], current: String?, branch = "detached HEAD"
  for field in output.components(separatedBy: "\0") {
    if field.hasPrefix("worktree ") { if let current { result.append(Worktree(path: current, branch: branch)) }; current = String(field.dropFirst(9)); branch = "detached HEAD" }
    else if field.hasPrefix("branch refs/heads/") { branch = String(field.dropFirst(18)) }
  }
  if let current { result.append(Worktree(path: current, branch: branch)) }
  return result
}
func bench(_ name: String, _ n: Int, _ body: () -> Int) {
  _ = body()
  let t = DispatchTime.now().uptimeNanoseconds; var acc = 0
  for _ in 0..<n { acc &+= body() }
  let ns = Double(DispatchTime.now().uptimeNanoseconds - t) / Double(n)
  print(String(format: "%-22@ %10.2f µs/call (check %d)", name as NSString, ns / 1000, acc))
}
bench("prompt-agent-screen", 20000) { AgentPrompt.awaitsInput(agentScreen) ? 1 : 0 }
bench("prompt-shell-screen", 20000) { AgentPrompt.awaitsInput(shellScreen) ? 1 : 0 }
bench("prompt-busy-screen", 20000) { AgentPrompt.awaitsInput(busyScreen) ? 1 : 0 }
bench("parse-20-worktrees", 20000) { parse(porcelain).count }
bench("branch-name-check", 20000) { Git.branchNameProblem("feature/linux-support") == nil ? 1 : 0 }
bench("git-worktree-list", 200) { (try? Git.list(at: CommandLine.arguments[1]).count) ?? -1 }
