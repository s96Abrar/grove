import Foundation
@main struct GitCheck {
    static func main() throws {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("stirro-check-\(UUID().uuidString)")
        let repo = base.appendingPathComponent("repo with spaces")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        // All mutations are confined to a fresh temporary repository.
        _ = try Git.run(["init", "-b", "main"], at: repo.path)
        _ = try Git.run(["-c", "user.name=Stirro Check", "-c", "user.email=check@example.test", "commit", "--allow-empty", "-m", "initial"], at: repo.path)
        let path = try Git.create(branch: "feature/check", at: repo.path)
        let trees = try Git.list(at: repo.path)
        precondition(trees.count == 2)
        precondition(trees.contains(Worktree(path: path, branch: "feature/check")))
        let file = URL(fileURLWithPath: path).appendingPathComponent("task.txt")
        try "isolated".write(to: file, atomically: true, encoding: .utf8)
        precondition(!FileManager.default.fileExists(atPath: repo.appendingPathComponent("task.txt").path))
        let status = try Git.run(["status", "--short"], at: path)
        precondition(status.contains("task.txt"))
        _ = try Git.run(["add", "task.txt"], at: path)
        let diff = try Git.run(["diff", "HEAD", "--"], at: path)
        precondition(diff.contains("+isolated"))
        do { _ = try Git.create(branch: "../bad", at: repo.path); fatalError("Invalid branch accepted") } catch {}
        do { _ = try Git.create(branch: "feature/check", at: repo.path); fatalError("Duplicate branch accepted") } catch {}
        do { try Git.remove(Worktree(path: repo.path, branch: "main"), at: repo.path); fatalError("Main worktree removal accepted") } catch {}
        do { try Git.remove(Worktree(path: path, branch: "feature/check"), at: repo.path); fatalError("Dirty worktree removal accepted") } catch {}
        try Git.rename("feature/renamed", at: path)
        let renamed = try Git.list(at: repo.path)
        precondition(renamed.contains { $0.branch == "feature/renamed" })
        let cleanPath = try Git.create(branch: "feature/clean", at: repo.path, baseRef: "main")
        try Git.remove(Worktree(path: cleanPath, branch: "feature/clean"), at: repo.path)
        precondition(!FileManager.default.fileExists(atPath: cleanPath))
        let ignoredPath = try Git.create(branch: "feature/ignored", at: repo.path)
        let ignoreFile = URL(fileURLWithPath: ignoredPath).appendingPathComponent(".gitignore")
        try ".env\n".write(to: ignoreFile, atomically: true, encoding: .utf8)
        _ = try Git.run(["add", ".gitignore"], at: ignoredPath)
        _ = try Git.run(["-c", "user.name=Stirro Check", "-c", "user.email=check@example.test", "commit", "-m", "ignore local config"], at: ignoredPath)
        let ignoredFile = URL(fileURLWithPath: ignoredPath).appendingPathComponent(".env")
        try "local-only".write(to: ignoredFile, atomically: true, encoding: .utf8)
        do { try Git.remove(Worktree(path: ignoredPath, branch: "feature/ignored"), at: repo.path); fatalError("Ignored files were removed") } catch {}
        precondition(FileManager.default.fileExists(atPath: ignoredFile.path))
        try checkRemovalAndOpening(base)
        print("PASS: worktree discovery, paths with spaces, branch creation, file isolation, staged diff, invalid/duplicate branches, rename, base ref, dirty/main/unconfirmed ignored-file removal rejection, clean removal, confirmed ignored files, existing branches, .worktreeinclude, base and new files")
        print("Fixture: \(base.path)")
    }

    /// The same behaviour as linux/crates/stirro-core/tests/worktrees.rs.
    static func checkRemovalAndOpening(_ base: URL) throws {
        let files = FileManager.default
        let root = base.appendingPathComponent("second").path
        try files.createDirectory(atPath: root, withIntermediateDirectories: true)
        func write(_ at: String, _ name: String, _ text: String) throws {
            try files.createDirectory(atPath: ((at + "/" + name) as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            try Data(text.utf8).write(to: URL(fileURLWithPath: at + "/" + name))
        }
        func commit(_ at: String) throws {
            _ = try Git.run(["add", "-A"], at: at)
            _ = try Git.run(["-c", "user.name=Stirro Check", "-c", "user.email=check@example.test", "commit", "-q", "--allow-empty", "-m", "work"], at: at)
        }
        func refuses(_ part: String, _ body: () throws -> Void) {
            do { try body() } catch { precondition(error.localizedDescription.contains(part), error.localizedDescription); return }
            preconditionFailure("accepted, but expected: \(part)")
        }
        _ = try Git.run(["init", "-q", "-b", "main"], at: root)
        try write(root, ".gitignore", ".env\nnode_modules/\nsecret/\n")
        try commit(root)

        // Ignored files go only after they were confirmed; untracked files always block.
        let tree = Worktree(path: try Git.create(branch: "task", at: root), branch: "task")
        try write(tree.path, "node_modules/a/index.js", "x")
        try write(tree.path, ".env", "KEY=1")
        let shown = try Git.ignoredEntries(at: tree.path)
        precondition(shown == [".env", "node_modules/"], "\(shown)")
        refuses("not confirmed for deletion") { try Git.remove(tree, at: root) }
        try write(tree.path, "secret/key", "new")
        refuses("not confirmed for deletion") { try Git.remove(tree, at: root, confirmed: shown) }
        try files.removeItem(atPath: tree.path + "/secret")
        try write(tree.path, "work.txt", "untracked")
        refuses("uncommitted files") { try Git.remove(tree, at: root, confirmed: shown) }
        try files.removeItem(atPath: tree.path + "/work.txt")
        try Git.remove(tree, at: root, confirmed: shown)
        precondition(!files.fileExists(atPath: tree.path))

        // Existing branches are opened: local, then from a remote.
        for branch in ["release/1.2", "fix#42"] { _ = try Git.run(["branch", branch], at: root) }
        let local = try Git.open(branch: "release/1.2", at: root)
        precondition(local.existing == "local" && local.notice == "Opened the existing branch.")
        refuses("release/1.2") { _ = try Git.open(branch: "release/1.2", at: root) }
        precondition(files.fileExists(atPath: local.path))
        let clone = base.appendingPathComponent("clone").path
        _ = try Git.run(["clone", "-q", "--", root, clone], at: root)
        let remote = try Git.open(branch: "fix#42", at: clone)
        precondition(remote.existing == "origin/fix#42")
        let new = try Git.open(branch: "feat/ünï", at: clone)
        precondition(new.existing == nil && new.notice == nil)
        let current = try Git.run(["branch", "--show-current"], at: new.path)
        precondition(current == "feat/ünï\n")

        // .worktreeinclude copies ignored files only, and never through a link that leaves the checkout.
        let outside = base.appendingPathComponent("outside").path
        try files.createDirectory(atPath: outside, withIntermediateDirectories: true)
        _ = try Git.run(["switch", "-q", "-c", "links"], at: root)
        try files.createSymbolicLink(atPath: root + "/secret", withDestinationPath: outside)
        _ = try Git.run(["add", "-f", "secret"], at: root)
        try commit(root)
        _ = try Git.run(["switch", "-q", "main"], at: root)
        try write(root, ".env", "KEY=1")
        try write(root, "secret/deep/key", "k")
        try write(root, "notes.txt", "not ignored")
        try write(root, ".worktreeinclude", ".env\nsecret/\nnotes.txt\n")
        let included = try Git.open(branch: "included", at: root)
        precondition(included.included == 2 && included.includeProblem == nil, "\(included)")
        precondition(files.contents(atPath: included.path + "/secret/deep/key") == Data("k".utf8))
        precondition(!files.fileExists(atPath: included.path + "/notes.txt"))
        let linked = try Git.open(branch: "links", at: root), written = try files.contentsOfDirectory(atPath: outside)
        precondition(linked.included == 1 && written.isEmpty)

        // Committed and new files are shown since the base.
        let against = Git.Base(root: root, reference: "HEAD")
        precondition(Git.diffSummary(at: included.path, lineCounts: true, base: against) == nil)
        try write(included.path, "done.txt", "a\r\nb\r\n")
        try commit(included.path)
        precondition(Git.diffSummary(at: included.path, lineCounts: true, base: against) == DiffSummary(dirty: false, additions: 0, deletions: 0, hasLineCounts: false, ahead: 1))
        try write(included.path, "new dir/néw.txt", "x\ny")
        try files.createSymbolicLink(atPath: included.path + "/link", withDestinationPath: "/etc/hosts")
        try write(included.path, "big.bin", String(repeating: "x", count: 1_000_001))
        func names(_ base: Git.Base?) throws -> [String] {
            GitDiffParser.parse(try Git.changes(at: included.path, includeDiff: true, base: base).diff ?? "").map { "\($0.path) +\($0.additions)" }
        }
        let uncommitted = try names(nil), sinceBase = try names(against)
        precondition(uncommitted == ["link +1", "new dir/néw.txt +2"], "\(uncommitted)")
        precondition(sinceBase == ["done.txt +2"] + uncommitted, "\(sinceBase)")
        precondition(Git.diffSummary(at: included.path, lineCounts: true, base: against)?.additions == 3)
        let main = try Git.changes(at: root, includeDiff: true, base: against).diff
        precondition(main == Git.noBase)
    }
}
