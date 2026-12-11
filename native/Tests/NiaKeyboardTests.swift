// SPDX-License-Identifier: MPL-2.0
import AppKit

enum NiaL10n {
    static func string(_ key: String) -> String { key }
}

@main struct NiaKeyboardTests {
    @MainActor static func check(_ condition: @autoclosure () -> Bool, _ message: String) {
        precondition(condition(), message)
    }

    @MainActor static func main() throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.prohibited)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 160),
                              styleMask: [.titled], backing: .buffered, defer: false)
        let left = NiaMetalView(frame: NSRect(x: 0, y: 0, width: 300, height: 120))
        let right = NiaMetalView(frame: NSRect(x: 300, y: 0, width: 300, height: 120))
        let field = NSTextField(frame: NSRect(x: 0, y: 130, width: 300, height: 24))
        window.contentView!.addSubview(left)
        window.contentView!.addSubview(right)
        window.contentView!.addSubview(field)
        check(window.makeFirstResponder(left), "The left terminal must accept focus")
        var input: [UInt8] = []
        var otherInput: [UInt8] = []
        left.onBytes = { input.append(contentsOf: $0) }
        right.onBytes = { otherInput.append(contentsOf: $0) }
        func key(_ code: UInt16, _ flags: NSEvent.ModifierFlags, text: String = "") -> NSEvent {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                timestamp: 0, windowNumber: window.windowNumber, context: nil,
                characters: text, charactersIgnoringModifiers: text,
                isARepeat: false, keyCode: code)!
        }
        let shortcuts: [(String, UInt16, NSEvent.ModifierFlags, [UInt8])] = [
            ("wordLeft", 123, .option, [27, 98]),
            ("wordRight", 124, .option, [27, 102]),
            ("lineStart", 123, .command, [1]),
            ("lineEnd", 124, .command, [5]),
        ]
        var fixtures: [String: [UInt8]] = [:]
        for (name, code, flags, expected) in shortcuts {
            for extras: NSEvent.ModifierFlags in [[], [.numericPad, .function, .capsLock]] {
                let event = key(code, flags.union(extras))
                input = []
                left.keyDown(with: event)
                check(input == expected, "\(name) must reach the input callback once")
                input = []
                check(!right.performKeyEquivalent(with: event), "An unfocused split must not handle \(name)")
                check(left.performKeyEquivalent(with: event), "The focused terminal must handle \(name)")
                check(input == expected && otherInput.isEmpty, "\(name) must only go to the focused split")
                fixtures[name] = input
            }
        }
        let unchanged: [(UInt16, NSEvent.ModifierFlags, String, [UInt8])] = [
            (123, [], "", [27, 91, 68]),
            (124, [], "", [27, 91, 67]),
            (0, .control, "a", [1]),
            (14, .control, "e", [5]),
            (7, [], "ñ", Array("ñ".utf8)),
            (2, .option, "€", Array("€".utf8)),
        ]
        for (code, flags, text, expected) in unchanged {
            input = []
            left.keyDown(with: key(code, flags, text: text))
            check(input == expected, "Ordinary arrows, Ctrl shortcuts and Unicode must remain intact")
        }
        input = []
        for flags: NSEvent.ModifierFlags in [[.command, .shift], [.command, .control], [.command, .option]] {
            check(!left.performKeyEquivalent(with: key(123, flags)), "Other modified arrows must not become line-start")
        }
        check(input.isEmpty, "Unhandled shortcuts must send no terminal input")

        var closedFind = false
        left.onFindClose = { closedFind = true }
        left.keyDown(with: key(53, []))
        check(closedFind && input.isEmpty, "Escape closes find without reaching the shell")
        left.onFindClose = nil
        check(!left.performKeyEquivalent(with: key(3, .command, text: "f")), "Find must reach the native app menu")
        check(!left.performKeyEquivalent(with: key(5, .command, text: "g")), "Find next must reach the native app menu")

        left.keyDown(with: key(53, []))
        left.keyDown(with: key(123, .option))
        check(input == [27, 27, 98], "A pending Escape must precede the word shortcut")
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.4))
        check(input == [27, 27, 98], "A flushed Escape must not be sent again later")

        check(window.makeFirstResponder(field), "The text field must accept focus")
        input = []
        for (_, code, flags, _) in shortcuts {
            let event = key(code, flags)
            check(!left.performKeyEquivalent(with: event) && !right.performKeyEquivalent(with: event),
                  "Terminal shortcuts must not steal editing from a text field")
        }
        check(input.isEmpty && otherInput.isEmpty, "Editing a field must not send bytes to any terminal")
        let json = try JSONSerialization.data(withJSONObject: fixtures, options: [.sortedKeys])
        print(String(decoding: json, as: UTF8.self))
    }
}
