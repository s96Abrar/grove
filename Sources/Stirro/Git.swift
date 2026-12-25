import Foundation

struct Worktree: Identifiable, Hashable {
    var id: String { path }
    let path: String
    let branch: String
}

/// Work in a worktree that is not on its base yet, for the sidebar.
struct DiffSummary: Equatable {
    var dirty: Bool
    var additions: Int
    var deletions: Int
    var hasLineCounts = true
    /// Commits since the base.
    var ahead = 0
}

struct CommandError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

enum Git {
    /// `mergingErrors: false` leaves Git's warnings out, for output that is read by code.
    static func run(_ args: [String], at path: String, mergingErrors: Bool = true) throws -> String {
        let process = Process(), pipe = Pipe()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        process.arguments = ["-C", path] + args
        process.standardInput = FileHandle.nullDevice
        var environment = ProcessInfo.processInfo.environment
        environment["GIT_TERMINAL_PROMPT"] = "0"
        process.environment = environment
        process.standardOutput = pipe
        process.standardError = mergingErrors ? pipe : FileHandle.nullDevice
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let output = String(decoding: data, as: UTF8.self)
        guard process.terminationStatus == 0 else { throw CommandError(message: output) }
        return output
    }

    static func list(at path: String) throws -> [Worktree] {
        let output = try run(["worktree", "list", "--porcelain", "-z"], at: path)
        var result: [Worktree] = [], current: String?, branch = "detached HEAD"
        for field in output.components(separatedBy: "\0") {
            if field.hasPrefix("worktree ") {
                if let current { result.append(Worktree(path: current, branch: branch)) }
                current = String(field.dropFirst(9)); branch = "detached HEAD"
            } else if field.hasPrefix("branch refs/heads/") { branch = String(field.dropFirst(18)) }
        }
        if let current { result.append(Worktree(path: current, branch: branch)) }
        return result
    }

    /// What Git ignores in the worktree at `path`; a fully ignored folder is one entry ("node_modules/").
    static func ignoredEntries(at path: String) throws -> [String] {
        try run(["status", "--porcelain", "--ignored", "-z"], at: path, mergingErrors: false).components(separatedBy: "\0")
            .filter { $0.hasPrefix("!! ") }.map { String($0.dropFirst(3)) }
    }

    /// Refuses the main checkout, an unregistered or locked path, changed or untracked files, and
    /// ignored files that are not in `confirmed` (the entries the user was shown). Changes nothing.
    static func validateRemoval(_ tree: Worktree, at root: String, confirmed: [String] = []) throws {
        guard tree.path != root else { throw CommandError(message: "The main checkout cannot be removed.") }
        let fields = try run(["worktree", "list", "--porcelain", "-z"], at: root).components(separatedBy: "\0")
        var currentPath = "", firstPath: String?, registered = false
        for field in fields {
            if field.hasPrefix("worktree ") {
                currentPath = String(field.dropFirst(9))
                if firstPath == nil { firstPath = currentPath }
                if currentPath == tree.path { registered = true }
            } else if currentPath == tree.path && (field == "locked" || field.hasPrefix("locked ")) {
                throw CommandError(message: "This worktree is locked. Unlock it in Git before removing it.")
            }
        }
        guard registered else { throw CommandError(message: "This worktree is no longer registered in the repository.") }
        guard tree.path != firstPath else { throw CommandError(message: "The main checkout cannot be removed.") }
        guard try run(["status", "--porcelain", "--untracked-files=all"], at: tree.path).isEmpty else { throw CommandError(message: "This worktree has uncommitted files. Commit or move them before removing it.") }
        if let entry = try ignoredEntries(at: tree.path).first(where: { !confirmed.contains($0) }) {
            throw CommandError(message: "This worktree has ignored files that were not confirmed for deletion (\(entry)). Remove it again to review them.")
        }
    }
    /// Removes the checkout, with the ignored files in `confirmed`. Git itself still refuses changed or untracked files.
    static func remove(_ tree: Worktree, at root: String, confirmed: [String] = []) throws {
        try validateRemoval(tree, at: root, confirmed: confirmed)
        _ = try run(["worktree", "remove", "--", tree.path], at: root)
    }
    /// Delete a branch only if Git considers it merged (into its upstream, or
    /// HEAD when it has none). Never forces: unmerged commits are kept.
    static func deleteMergedBranch(_ branch: String, at root: String) throws {
        guard !branch.isEmpty, !branch.hasPrefix("-"), branch != "detached HEAD" else { throw CommandError(message: "There is no branch to delete.") }
        _ = try run(["branch", "-d", "--", branch], at: root)
    }
    static func rename(_ branch: String, at path: String) throws {
        _ = try run(["check-ref-format", "--branch", branch], at: path)
        _ = try run(["branch", "-m", "--", branch], at: path)
    }
    /// Why a new branch name is not accepted, or nil when it is (an empty
    /// name is "not finished yet", not an error). Shared by the inline
    /// validation in the UI and by `create`.
    static func branchNameProblem(_ branch: String) -> String? {
        if branch.isEmpty { return nil }
        // Scalars, not characters: a combining mark after a "/" must not hide it.
        let scalars = branch.unicodeScalars
        let parts = scalars.split(separator: "/", omittingEmptySubsequences: false).map { String(String.UnicodeScalarView($0)) }
        if scalars.count > 100 { return "Use at most 100 characters." }
        if branch.hasPrefix("-") { return "A branch name cannot start with a hyphen." }
        if scalars.contains(where: { $0.properties.generalCategory == .control || " ~^:?*[\\".unicodeScalars.contains($0) }) {
            return "A branch name cannot contain spaces or any of ~ ^ : ? * [ \\."
        }
        if parts.contains("") { return "Slashes must separate non-empty parts." }
        if branch.contains("..") || branch.contains("@{") || branch.hasSuffix(".") {
            return "A branch name cannot contain “..” or “@{”, or end with a dot."
        }
        if parts.contains(where: { $0.hasPrefix(".") || $0.hasSuffix(".lock") }) {
            return "No part of a branch name can start with a dot or end with “.lock”."
        }
        if branch == "@" || branch == "HEAD" { return "Git reserves this name." }
        return nil
    }
    /// Why a clone URL is not accepted, or nil when it is (or still empty).
    /// Shared with the Linux app through Checks/fixtures/clone-urls.json.
    static func cloneURLProblem(_ url: String) -> String? {
        if url.isEmpty { return nil }
        guard url.hasPrefix("https://") || url.hasPrefix("git@") || url.hasPrefix("ssh://") else {
            return "Use an HTTPS or SSH Git URL (https://…, git@…, ssh://…)."
        }
        if url.contains(where: \.isWhitespace) { return "Remove spaces from the URL." }
        return nil
    }
    /// The folder name of a new checkout: the prefix and the branch with anything but letters, digits,
    /// dots, underscores and hyphens replaced, cut to a length every file system accepts.
    static func checkoutFolder(prefix: String, branch: String) -> String {
        let name = branch.unicodeScalars.prefix(80).map { scalar -> Character in
            let keep = scalar.isASCII && (scalar.properties.isAlphabetic || ("0"..."9").contains(scalar) || "._-".unicodeScalars.contains(scalar))
            return keep ? Character(scalar) : "-"
        }
        return prefix + "-" + String(name)
    }

    /// A checkout made by `open`.
    struct Created {
        var path: String
        /// The branch was already there: "local", or the remote branch it now follows (for example "origin/fix").
        var existing: String?
        /// How many ignored files `.worktreeinclude` brought along.
        var included = 0
        /// Why copying them stopped.
        var includeProblem: String?

        /// What to tell the user, or nil for a plain new branch.
        var notice: String? {
            var parts: [String] = []
            if let existing { parts.append(existing == "local" ? "Opened the existing branch." : "Opened the branch from \(existing).") }
            if included > 0 { parts.append("Copied \(included) file\(included == 1 ? "" : "s") named in .worktreeinclude.") }
            return parts.isEmpty ? nil : parts.joined(separator: " ")
        }
    }

    /// Where a branch to open comes from: nil (a new branch), "local", or one remote-tracking branch.
    private static func existingBranch(_ branch: String, at root: String) throws -> String? {
        if (try? run(["show-ref", "--verify", "--quiet", "refs/heads/" + branch], at: root)) != nil { return "local" }
        // A name Git accepts has no wildcards, so only the remote's name is matched by "*".
        let remotes = try run(["for-each-ref", "--format=%(refname)", "refs/remotes/*/" + branch], at: root, mergingErrors: false)
            .split(separator: "\n").map { String($0.dropFirst("refs/remotes/".count)) }
        if remotes.count < 2 { return remotes.first }
        if remotes.contains("origin/" + branch) { return "origin/" + branch }
        throw CommandError(message: "Several remotes have this branch (\(remotes.joined(separator: ", "))). Create it in a terminal with git switch --track first.")
    }

    static func create(branch: String, at root: String, baseRef: String = "HEAD") throws -> String {
        try open(branch: branch, at: root, baseRef: baseRef).path
    }

    /// Creates a checkout under `<parent>/.stirro-worktrees/<repository>/`: of the branch when it already
    /// exists (here or on a remote), otherwise of a new branch from `baseRef`. A failed checkout is
    /// cleaned up; the branch is kept.
    static func open(branch: String, at root: String, baseRef: String = "HEAD") throws -> Created {
        guard !branch.isEmpty, branchNameProblem(branch) == nil else {
            throw CommandError(message: branchNameProblem(branch) ?? "Enter a branch name.")
        }
        _ = try run(["check-ref-format", "--branch", branch], at: root)
        guard !baseRef.hasPrefix("-"), !baseRef.isEmpty else { throw CommandError(message: "Choose a valid base reference.") }
        let existing = try existingBranch(branch, at: root)
        let commit = existing != nil ? "" : try run(["rev-parse", "--verify", baseRef + "^{commit}"], at: root).trimmingCharacters(in: .whitespacesAndNewlines)
        let parent = URL(fileURLWithPath: root).deletingLastPathComponent()
            .appendingPathComponent(".stirro-worktrees").appendingPathComponent(URL(fileURLWithPath: root).lastPathComponent)
        try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
        let destination = parent.appendingPathComponent(checkoutFolder(prefix: String(UUID().uuidString.prefix(8)), branch: branch)).path
        guard !FileManager.default.fileExists(atPath: destination) else { throw CommandError(message: "The new checkout destination already exists.") }
        let arguments: [String]
        switch existing {
        case nil: arguments = ["worktree", "add", "-b", branch, destination, commit]
        case "local"?: arguments = ["worktree", "add", destination, branch]
        case let remote?: arguments = ["worktree", "add", "--track", "-b", branch, destination, remote]
        }
        do { _ = try run(arguments, at: root) }
        catch {
            let failure = error.localizedDescription
            do {
                // Use Git's exact registered-checkout removal, which respects locks.
                // A broad prune could erase unrelated temporarily missing checkouts.
                let physical = URL(fileURLWithPath: destination).resolvingSymlinksInPath().path
                let registered = try list(at: root).contains {
                    URL(fileURLWithPath: $0.path).resolvingSymlinksInPath().path == physical
                }
                if registered {
                    _ = try run(["worktree", "remove", "--force", "--", destination], at: root)
                } else if FileManager.default.fileExists(atPath: destination) {
                    try FileManager.default.removeItem(atPath: destination)
                }
            } catch {
                throw CommandError(message: failure + "\nCheckout cleanup is incomplete: " + error.localizedDescription)
            }
            // A post-checkout hook may have made commits: never delete that branch.
            throw CommandError(message: failure + "\nThe failed checkout was cleaned up. Any created branch was kept; inspect it before retrying.")
        }
        let path = try run(["rev-parse", "--show-toplevel"], at: destination).trimmingCharacters(in: .whitespacesAndNewlines)
        var created = Created(path: path, existing: existing)
        do { created.included = try copyIncluded(from: root, to: path) }
        catch { created.includeProblem = error.localizedDescription }
        return created
    }

    /// Most files copied into one new worktree.
    private static let maximumIncludedFiles = 2_000

    private static func fileType(_ path: String) -> FileAttributeType? {
        // Reads the item itself: a link is a link, whatever it points to.
        (try? FileManager.default.attributesOfItem(atPath: path))?[.type] as? FileAttributeType
    }

    /// Copies the ignored files that the repository's `.worktreeinclude` names (gitignore syntax, for
    /// example `.env`) from the main checkout at `root` into the new checkout. Only untracked files that
    /// Git ignores are copied, and nothing is overwritten. Returns how many were copied.
    static func copyIncluded(from root: String, to destination: String) throws -> Int {
        guard fileType(root + "/.worktreeinclude") == .typeRegular else { return 0 }
        let wanted = try run(["ls-files", "-z", "--others", "--ignored", "--exclude-from=.worktreeinclude"], at: root, mergingErrors: false)
            .split(separator: "\0").map(String.init)
        guard wanted.count <= maximumIncludedFiles else {
            throw CommandError(message: ".worktreeinclude matches \(wanted.count) files; Stirro copies at most \(maximumIncludedFiles). Use a Setup script for large folders.")
        }
        let files = FileManager.default
        let realDestination = URL(fileURLWithPath: destination).resolvingSymlinksInPath().path
        var copied = 0
        for start in stride(from: 0, to: wanted.count, by: 200) {
            let chunk = Array(wanted[start..<min(start + 200, wanted.count)])
            let ignored = try run(["--literal-pathspecs", "ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--"] + chunk, at: root, mergingErrors: false)
            for path in ignored.split(separator: "\0").map(String.init) {
                let source = root + "/" + path, target = realDestination + "/" + path
                guard fileType(source) == .typeRegular, fileType(target) == nil else { continue }
                // A link inside the new checkout must not lead the copy out of it: look at what exists before making folders.
                let folder = (target as NSString).deletingLastPathComponent
                var ancestor = folder
                while fileType(ancestor) == nil { ancestor = (ancestor as NSString).deletingLastPathComponent }
                let real = URL(fileURLWithPath: ancestor).resolvingSymlinksInPath().path
                guard real == realDestination || real.hasPrefix(realDestination + "/") else { continue }
                do {
                    try files.createDirectory(atPath: folder, withIntermediateDirectories: true)
                    try files.copyItem(atPath: source, toPath: target)
                } catch { throw CommandError(message: path + ": " + error.localizedDescription) }
                copied += 1
            }
        }
        return copied
    }

    // MARK: Changes

    /// What a worktree is compared with: the repository's main checkout and the configured base reference.
    struct Base {
        var root: String
        var reference: String
    }

    /// Shown when "Since base" has nothing to compare with.
    static let noBase = "There is no base to compare with. Set a base reference in Settings, or push this branch so it has an upstream."

    /// The commit where the worktree at `path` left its base, or nil when there is nothing to compare
    /// with. The base is the configured reference; for "HEAD" it is the main checkout's commit, and for
    /// the main checkout itself its upstream.
    static func baseCommit(at path: String, base: Base) -> String? {
        guard !base.reference.isEmpty, !base.reference.hasPrefix("-") else { return nil }
        let main = path == base.root && base.reference == "HEAD"
        let reference = (main ? "@{upstream}" : base.reference) + "^{commit}"
        guard let target = try? run(["rev-parse", "--verify", "--quiet", reference], at: main ? path : base.root, mergingErrors: false).trimmingCharacters(in: .whitespacesAndNewlines),
              let found = try? run(["merge-base", target, "HEAD"], at: path, mergingErrors: false).trimmingCharacters(in: .whitespacesAndNewlines),
              !found.isEmpty else { return nil }
        return found
    }

    /// The summary of `path`, or nil when it is clean and level with its base, or unreadable.
    /// `lineCounts` adds the changed lines, new files included.
    static func diffSummary(at path: String, lineCounts: Bool, base: Base?) -> DiffSummary? {
        guard let status = try? run(["status", "--porcelain", "-z"], at: path, mergingErrors: false) else { return nil }
        var summary = DiffSummary(dirty: !status.isEmpty, additions: 0, deletions: 0, hasLineCounts: false)
        if let base, let commit = baseCommit(at: path, base: base),
           let count = try? run(["rev-list", "--count", commit + "..HEAD"], at: path, mergingErrors: false) {
            summary.ahead = Int(count.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 0
        }
        if summary.dirty, lineCounts, let numstat = try? run(["diff", "--numstat", "--no-color", "HEAD", "--"], at: path, mergingErrors: false) {
            summary.hasLineCounts = true
            for line in numstat.split(separator: "\n") {
                let parts = line.split(separator: "\t")
                if parts.count >= 2, let additions = Int(parts[0]), let deletions = Int(parts[1]) { summary.additions += additions; summary.deletions += deletions }
            }
            if status.components(separatedBy: "\0").contains(where: { $0.hasPrefix("?? ") }) { summary.additions += untrackedDiff(at: path).lines }
        }
        return summary.dirty || summary.ahead > 0 ? summary : nil
    }

    /// Limits for showing new files: their number, one file's size and the size of all together.
    private static let maximumNewFiles = 500, maximumNewFileBytes = 1_000_000, maximumNewBytes = 5_000_000

    /// New files that are not in the index as `git diff` text (which leaves them out), and their number
    /// of lines. Files over the limits, folders and special files are left out; links show their target.
    static func untrackedDiff(at path: String) -> (text: String, lines: Int) {
        let listed = (try? run(["ls-files", "--others", "--exclude-standard", "-z"], at: path, mergingErrors: false)) ?? ""
        var text = "", lines = 0, total = 0
        for name in listed.split(separator: "\0").map(String.init).filter({ !$0.hasSuffix("/") }).prefix(maximumNewFiles) {
            let file = path + "/" + name
            guard let attributes = try? FileManager.default.attributesOfItem(atPath: file),
                  let type = attributes[.type] as? FileAttributeType, type == .typeRegular || type == .typeSymbolicLink,
                  let size = (attributes[.size] as? NSNumber)?.intValue, size <= maximumNewFileBytes, total + size <= maximumNewBytes else { continue }
            let link = type == .typeSymbolicLink
            let content = link ? (try? FileManager.default.destinationOfSymbolicLink(atPath: file)).map { Data($0.utf8) } : FileManager.default.contents(atPath: file)
            guard let content else { continue }
            total += size
            let executable = ((attributes[.posixPermissions] as? NSNumber)?.intValue ?? 0) & 0o100 != 0
            let section = GitDiffParser.newFileSection(path: name, mode: link ? "120000" : executable ? "100755" : "100644", content: content)
            text += section.text; lines += section.lines
        }
        return (text, lines)
    }

    /// The Changes view's text: `git status --short` and, when asked, the diff against HEAD, or against
    /// the base (committed and uncommitted work together), with new files at the end.
    static func changes(at path: String, includeDiff: Bool, base: Base?) throws -> (status: String, diff: String?) {
        let status = try run(["status", "--short"], at: path)
        guard includeDiff else { return (status, nil) }
        var from = "HEAD"
        if let base {
            guard let commit = baseCommit(at: path, base: base) else { return (status, noBase) }
            from = commit
        }
        let diff = (try? run(["diff", "--no-ext-diff", "--no-color", from, "--"], at: path)) ?? "No commits yet."
        let new = untrackedDiff(at: path).text
        if new.isEmpty { return (status, diff) }
        // Without commits there is no diff to add to: the new files are the changes.
        guard diff.hasPrefix("diff --git") else { return (status, new) }
        return (status, diff + (diff.hasSuffix("\n") ? "" : "\n") + new)
    }
}
