import AppKit
import SwiftUI
import XCTest
@testable import Stirro
import SwiftTerm

/// Input latency and drawing benchmark for the terminal. Skipped unless
/// STIRRO_BENCH names a scenario; use `make latency`, which builds in release
/// mode and runs each in its own process. Needs an unlocked session with the
/// display on: a terminal nobody can see does not draw.
///
/// Each sample sends a real key event to the window. The program in the pane
/// answers with a counter, so the answer to each key can be told apart:
///   echo  key event -> the answer is in the terminal's grid (PTY, tmux, parse)
///   draw  answer in the grid -> the renderer finished the frame with it
/// The display's own refresh comes on top and is not measured.
final class TerminalLatencyBench: XCTestCase {
    private static let scenarios: [String: (mode: String, neighbor: String?)] = [
        "typing": ("echo", nil),       // one short answer per key: the floor
        "redraw": ("tui", nil),        // the whole screen per key, as agent UIs do
        "neighbor": ("echo", "flood"), // typing while the split beside it prints
        "flood": ("bulk", nil),        // 20 MB of output: throughput
    ]
    /// The program in the pane, by mode. flood prints about 5 MB/s without end.
    private static let helper = #"""
    #include <stdio.h>
    #include <stdlib.h>
    #include <string.h>
    #include <sys/ioctl.h>
    #include <termios.h>
    #include <unistd.h>
    static void all(const char *p, size_t n) { while (n) { ssize_t w = write(1, p, n); if (w <= 0) exit(1); p += w; n -= w; } }
    int main(int c, char **v) {
        struct termios t; tcgetattr(0, &t); cfmakeraw(&t); tcsetattr(0, TCSANOW, &t);
        static char b[1 << 21]; long keys = 0, tick = 0; const char *m = v[1];
        if (!strcmp(m, "flood")) for (;;) { size_t n = 0; for (int i = 0; i < 500; i++) n += sprintf(b + n, "\033[3%ldmline %ld some build output with padding to look real\033[0m\r\n", tick % 8, tick), tick++; all(b, n); usleep(6000); }
        all("\033[2J\033[HK00000000", 17);
        for (;;) {
            char k[64]; ssize_t r = read(0, k, sizeof k); if (r <= 0) return 0; keys += r;
            if (!strcmp(m, "bulk")) { for (int s = 0; s < 20; s++) { size_t n = 0; while (n < 1000000) n += sprintf(b + n, "\033[3%ldmline %ld some build output with padding to look real\033[0m\r\n", tick % 8, tick), tick++; all(b, n); } }
            size_t n = 0;
            if (!strcmp(m, "tui")) { struct winsize w; ioctl(1, TIOCGWINSZ, &w); n += sprintf(b, "\033[?2026h"); for (int y = 2; y <= w.ws_row; y++) { n += sprintf(b + n, "\033[%d;1H", y); for (int x = 0; x + 8 <= w.ws_col; x += 8) n += sprintf(b + n, "\033[38;5;%ldm%-8.8s", (x + y + keys) % 256, "function"); } n += sprintf(b + n, "\033[0m"); }
            n += sprintf(b + n, "\033[HK%08ld", keys);
            if (!strcmp(m, "tui")) n += sprintf(b + n, "\033[?2026l");
            all(b, n);
        }
    }
    """#

    @MainActor func testLatency() throws {
        let environment = ProcessInfo.processInfo.environment
        guard let name = environment["STIRRO_BENCH"] else { throw XCTSkip("Set STIRRO_BENCH, or run `make latency`") }
        let samples = Int(environment["STIRRO_BENCH_KEYS"] ?? "") ?? 100
        let activity = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .latencyCritical], reason: "latency benchmark")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApp.finishLaunching()
        try run(name, try XCTUnwrap(Self.scenarios[name], "unknown scenario \(name)"), samples: samples, metal: environment["STIRRO_BENCH_METAL"] == "1")
    }

    private static func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }

    /// Runs the main run loop until `done`; returns the longest time one turn kept it busy.
    @MainActor @discardableResult private func spin(_ timeout: Double, until done: () -> Bool) -> (ok: Bool, stall: Double) {
        let start = Self.now()
        var stall = 0.0
        while Self.now() - start < timeout {
            if done() { return (true, stall) }
            let turn = Self.now()
            // Through NSApp, not the bare run loop: window visibility arrives as an event.
            if let event = NSApp.nextEvent(matching: .any, until: Date(timeIntervalSinceNow: 0.0002), inMode: .default, dequeue: true) { NSApp.sendEvent(event) }
            stall = max(stall, Self.now() - turn)
        }
        return (done(), stall)
    }

    @MainActor private func run(_ name: String, _ scenario: (mode: String, neighbor: String?), samples: Int, metal: Bool) throws {
        let base = URL(fileURLWithPath: try XCTUnwrap(realpath(FileManager.default.temporaryDirectory.path, nil).map { String(cString: $0) })).appendingPathComponent("stirro-bench-" + UUID().uuidString)
        let repo = base.appendingPathComponent("repo").path
        try FileManager.default.createDirectory(atPath: repo, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: base) }
        let source = base.appendingPathComponent("pane.c"), program = base.appendingPathComponent("pane").path
        try Self.helper.write(to: source, atomically: true, encoding: .utf8)
        let compiler = try Process.run(URL(fileURLWithPath: "/usr/bin/cc"), arguments: ["-O2", "-o", program, source.path])
        compiler.waitUntilExit(); XCTAssertEqual(compiler.terminationStatus, 0)
        _ = try Git.run(["init", "-q", "-b", "main"], at: repo)
        _ = try Git.run(["-c", "user.name=Bench", "-c", "user.email=bench@example.test", "commit", "-q", "--allow-empty", "-m", "initial"], at: repo)

        var panes = [PaneRecord(command: Shell.quote(program) + " " + scenario.mode)]
        if let neighbor = scenario.neighbor { panes.append(PaneRecord(command: Shell.quote(program) + " " + neighbor)) }
        let model = Workspace(verificationPath: base.path)
        model.saved = SavedWorkspace(roots: [repo], tabs: [repo: [TabRecord(panes: panes)]], selected: repo)
        defer { for pane in panes { model.sessions[pane.id]?.detach(); try? PersistentTerminal.end(name: "stirro-" + pane.id.uuidString) } }

        let window = NSWindow(contentRect: NSRect(x: 80, y: 80, width: 1200, height: 760), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false; window.level = .floating
        defer { window.orderOut(nil); window.contentView = nil }
        let session = model.session(panes[0])
        window.contentView = NSHostingView(rootView: ContentView().environmentObject(model))
        window.setContentSize(NSSize(width: 1200, height: 760)); window.orderFrontRegardless()

        func counter() -> Int {
            guard let view = session.view else { return -1 }
            return view.visibleRowsText(0..<1).first.flatMap { Int($0.dropFirst().prefix(8)) } ?? -1
        }
        XCTAssertTrue(spin(20_000) { counter() == 0 }.ok, "\(name): the pane's program did not start")
        let view = try XCTUnwrap(session.view)
        view.setCursorStyle(.steadyBlock)
        if metal { for pane in panes { try model.sessions[pane.id]?.view?.setUseMetal(true) } }
        spin(2_000) { false }
        XCTAssertTrue(window.makeFirstResponder(view))
        guard spin(5_000, until: { window.occlusionState.contains(.visible) }).ok else {
            return XCTFail("\(name): the window is not visible, so nothing is drawn. Unlock the Mac and keep the display on.")
        }

        func press() {
            window.sendEvent(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                              windowNumber: window.windowNumber, context: nil, characters: "a", charactersIgnoringModifiers: "a", isARepeat: false, keyCode: 0)!)
        }
        /// Sends one key and waits for the first frame after its answer. The pane draws
        /// nothing else, so that is the key's frame (`frames_per_key` stays at 1).
        func sample(_ key: Int, timeout: Double) -> (echo: Double, draw: Double, stall: Double)? {
            var before = view.diagnostics.renders, renders = before
            let start = Self.now()
            press()
            let handled = Self.now() - start
            let echoed = spin(timeout) {
                // Keep the frame count from the turn before the answer: the answer's own frame may finish in the same turn.
                before = renders; renders = view.diagnostics.renders
                return counter() == key
            }
            guard echoed.ok else { return nil }
            let parsed = Self.now(), wanted = before + 1
            let drawn = spin(1_000) { view.diagnostics.renders >= wanted }
            guard drawn.ok else { return nil }
            return (parsed - start, Self.now() - parsed, max(handled, echoed.stall, drawn.stall))
        }

        if scenario.mode == "bulk" {
            view.resetDiagnostics()
            let result = try XCTUnwrap(sample(1, timeout: 30_000), "\(name): output did not finish")
            let seconds = (result.echo + result.draw) / 1000, stats = view.diagnostics
            print(String(format: "BENCH {\"scenario\":\"%@\",\"mb_per_s\":%.1f,\"seconds\":%.2f,\"fps\":%.0f,\"stall_ms\":%.1f}", name, 20 / seconds, seconds, Double(stats.renders) / seconds, result.stall))
            return
        }
        var echo: [Double] = [], draw: [Double] = [], total: [Double] = [], stall: [Double] = []
        var missed = 0
        let framesBefore = view.diagnostics.renders
        for key in 1...(samples + 10) {
            // Uneven gaps, so keys do not lock to the display's refresh.
            spin(Double.random(in: 30...50)) { false }
            guard let result = sample(key, timeout: 1_000) else { missed += 1; if missed == 3 { break }; continue }
            if key <= 10 { continue }
            echo.append(result.echo); draw.append(result.draw); total.append(result.echo + result.draw); stall.append(result.stall)
        }
        XCTAssertEqual(missed, 0, "\(name): keys without an answer on screen")
        func at(_ values: [Double], _ p: Double) -> Double { let sorted = values.sorted(); return sorted.isEmpty ? .nan : sorted[Int((Double(sorted.count - 1) * p).rounded())] }
        print(String(format: "BENCH {\"scenario\":\"%@\",\"keys\":%d,\"p50\":%.2f,\"p95\":%.2f,\"p99\":%.2f,\"max\":%.2f,\"echo_p50\":%.2f,\"echo_p95\":%.2f,\"draw_p50\":%.2f,\"draw_p95\":%.2f,\"stall_max\":%.2f,\"frames_per_key\":%.2f}",
                     name, total.count, at(total, 0.5), at(total, 0.95), at(total, 0.99), at(total, 1), at(echo, 0.5), at(echo, 0.95), at(draw, 0.5), at(draw, 0.95), stall.max() ?? 0, Double(view.diagnostics.renders - framesBefore) / Double(samples + 10)))
    }
}
