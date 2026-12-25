import AppKit
import SwiftTerm

/// SwiftTerm's process view, able to show a blinking cursor steady. In the
/// Efficient profile and with Reduce Motion a blinking cursor only costs
/// redraws. Programs still choose their cursor shape (DECSCUSR); only the
/// blink is dropped from what is displayed, and the program's requested style
/// in terminal state is never changed.
///
/// In a persistent terminal the history is in tmux, not in SwiftTerm, so the
/// mouse wheel is passed on to tmux.
final class StirroTerminalView: LocalProcessTerminalView {
    /// Read from SwiftTerm's parser thread, written on the main actor.
    private final class Flag: @unchecked Sendable {
        private let lock = NSLock()
        private var stored = false
        var value: Bool {
            get { lock.lock(); defer { lock.unlock() }; return stored }
            set { lock.lock(); stored = newValue; lock.unlock() }
        }
    }
    private let steady = Flag()

    var steadyCursor: Bool {
        get { steady.value }
        set {
            guard newValue != steady.value else { return }
            steady.value = newValue
            // Re-send the program's current style so the displayed caret
            // follows the new setting; the terminal ends on the same style.
            let current = terminalStateSnapshot().cursorStyle
            setCursorStyle(current == .steadyBar ? .steadyBlock : .steadyBar)
            setCursorStyle(current)
        }
    }

    // MARK: Scrolling back in tmux

    /// The tmux session shown here, for a persistent terminal.
    var tmuxSession: String? { didSet { Self.watchWheel() } }
    /// Lines the wheel asked for that tmux has not scrolled yet, and whether a scroll is running.
    private var wheelLines: CGFloat = 0
    private var scrolling = false
    /// The pane may be scrolled back (tmux drops pasted text there).
    private var scrolledBack = false

    private static var wheelMonitor: Any?
    /// SwiftTerm's `scrollWheel` is not open for overriding, so one monitor for the app looks at wheel
    /// events before they reach a terminal.
    private static func watchWheel() {
        guard wheelMonitor == nil else { return }
        wheelMonitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { event in
            guard let content = event.window?.contentView, let frame = content.superview else { return event }
            var hit = content.hitTest(frame.convert(event.locationInWindow, from: nil))
            while let view = hit, !(view is StirroTerminalView) { hit = view.superview }
            guard let terminal = hit as? StirroTerminalView, terminal.scrollTmux(event) else { return event }
            return nil
        }
    }

    /// Whether the event was for tmux: a program that asked for the mouse still gets it itself.
    private func scrollTmux(_ event: NSEvent) -> Bool {
        guard tmuxSession != nil, let input = terminalInputStateSnapshot(), input.isAlternateBuffer, input.mouseMode == .off else { return false }
        let delta = event.scrollingDeltaY
        if event.hasPreciseScrollingDeltas {
            // A trackpad reports pixels.
            wheelLines += delta / max(1, bounds.height / CGFloat(max(1, input.dimensions.rows)))
        } else if delta != 0 {
            wheelLines += delta > 0 ? max(1, delta.rounded()) : min(-1, delta.rounded())
        }
        scrollPending()
        return true
    }

    /// Events that arrive while tmux works are added up, so a fast wheel never queues more than one command.
    private func scrollPending() {
        let whole = Int(wheelLines)
        guard whole != 0, !scrolling, let name = tmuxSession else { return }
        wheelLines -= CGFloat(whole)
        scrolling = true
        if whole > 0 { scrolledBack = true }
        Task { [weak self] in
            await Task.detached { PersistentTerminal.scroll(name: name, lines: whole) }.value
            self?.scrolling = false
            self?.scrollPending()
        }
    }

    /// Returns a scrolled pane to its prompt first.
    override func paste(_ sender: Any) {
        guard scrolledBack, let name = tmuxSession else { super.paste(sender); return }
        scrolledBack = false
        Task { [weak self] in
            await Task.detached { PersistentTerminal.unscroll(name: name) }.value
            self?.pasteNow()
        }
    }
    private func pasteNow() { super.paste(self) }

    nonisolated override func cursorStyleChanged(source: Terminal, newStyle: CursorStyle) {
        super.cursorStyleChanged(source: source, newStyle: steady.value ? Self.steadyStyle(newStyle) : newStyle)
    }

    nonisolated static func steadyStyle(_ style: CursorStyle) -> CursorStyle {
        switch style {
        case .blinkBlock: return .steadyBlock
        case .blinkUnderline: return .steadyUnderline
        case .blinkBar: return .steadyBar
        default: return style
        }
    }
}
