import Foundation
// Same logic as AgentPrompt/Git, written for speed: regexes compiled once, no Foundation string bridging in loops.
let yn = try! NSRegularExpression(pattern: #"[\[(]\s*y(es)?\s*/\s*n(o)?\s*[\])]\s*[?:]?$"#)
let choice = try! NSRegularExpression(pattern: #"^[❯›▶●➤]\s*\d+[.)]\s+\S"#)
let border = Set("│┃║|╭╮╰╯┌┐└┘─━═▌▐\u{00A0} \t")
@inline(__always) func norm(_ r: String) -> Substring { var s = Substring(r); while let f = s.first, border.contains(f) { s.removeFirst() }; while let l = s.last, border.contains(l) { s.removeLast() }; return s }
func match(_ re: NSRegularExpression, _ s: String) -> Bool { re.firstMatch(in: s, range: NSRange(s.startIndex..., in: s)) != nil }
func isPromptO(_ line: Substring) -> Bool {
  let lower = line.lowercased(); let l = String(line)
  if (lower.contains("(") || lower.contains("[")) && match(yn, lower) { return true }
  if lower.hasSuffix("?") { for o in ["do you want to", "would you like to", "allow ", "approve ", "proceed", "continue"] where lower.hasPrefix(o) { return true } }
  if lower.contains("press enter to") || lower.contains("press return to") || lower.contains("waiting for your approval") || lower.contains("waiting for your input") { return true }
  if let f = line.first, "❯›▶●➤".contains(f), match(choice, l) { return true }
  return false
}
func awaitsO(_ rows: [String]) -> Bool {
  let lines = rows.map(norm).filter { !$0.isEmpty }
  guard let last = lines.last else { return false }
  let tail = lines.suffix(8)
  if tail.contains(where: { let x = $0.lowercased(); return x.contains("esc to interrupt") || x.contains("ctrl+c to interrupt") || x.contains("ctrl-c to interrupt") }) { return false }
  if !isPromptO(last) && last.count <= 200, let m = last.last, "$%#❯➜λ".contains(m) { return false }
  return tail.contains(where: isPromptO)
}
func parseO(_ output: String) -> Int { var n = 0; for f in output.utf8.split(separator: 0, omittingEmptySubsequences: false) where f.starts(with: "worktree ".utf8) { n += 1 }; return n }
func spawnGit(_ path: String) -> Int {
  var pid: pid_t = 0; var fds: [Int32] = [0, 0]; pipe(&fds)
  var fa = posix_spawn_file_actions_t(); posix_spawn_file_actions_init(&fa)
  posix_spawn_file_actions_adddup2(&fa, fds[1], 1); posix_spawn_file_actions_addclose(&fa, fds[0])
  let args: [UnsafeMutablePointer<CChar>?] = ["git", "-C", path, "worktree", "list", "--porcelain", "-z"].map { (s: String) -> UnsafeMutablePointer<CChar>? in strdup(s) } + [nil]
  posix_spawnp(&pid, "git", &fa, nil, args, environ); close(fds[1])
  var data = [UInt8](); var buf = [UInt8](repeating: 0, count: 65536)
  while true { let r = read(fds[0], &buf, buf.count); if r <= 0 { break }; data += buf[0..<r] }
  close(fds[0]); var st: Int32 = 0; waitpid(pid, &st, 0); args.forEach { free($0) }
  return parseO(String(decoding: data, as: UTF8.self))
}
func benchO(_ name: String, _ n: Int, _ body: () -> Int) { _ = body(); let t = DispatchTime.now().uptimeNanoseconds; var a = 0; for _ in 0..<n { a &+= body() }; print(String(format: "%-22@ %10.2f µs/call (check %d)", name as NSString, Double(DispatchTime.now().uptimeNanoseconds - t) / Double(n) / 1000, a)) }
