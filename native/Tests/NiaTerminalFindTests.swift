// SPDX-License-Identifier: MPL-2.0
import AppKit
import SwiftUI

enum NiaL10n { static func string(_ key: String) -> String { key } }

@main struct NiaTerminalFindTests {
    @MainActor static func check(_ condition: @autoclosure () -> Bool, _ message: String) {
        precondition(condition(), message)
    }
    @MainActor static func wait(_ interval: TimeInterval = 0.3) {
        RunLoop.main.run(until: Date(timeIntervalSinceNow: interval))
    }
    @MainActor static func main() throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.prohibited)
        let finder = NiaTerminalFinder()
        var calls: [(String, String, String)] = []
        var pendingQuery = ""
        func request(_ session: String, _ json: String) -> String {
            let payload = try! JSONSerialization.jsonObject(with: Data(json.utf8)) as! [String: Any]
            let action = payload["action"] as! String
            let query = payload["query"] as? String ?? ""
            calls.append((session, action, query))
            if action == "start" || action == "query" { pendingQuery = query }
            if query == "unavailable" {
                return "{\"error\":\"Unable to read saved terminal history\"}"
            }
            if action == "poll" {
                let result: [String: Any] = ["total": pendingQuery == "missing" ? 0 : 3,
                    "index": pendingQuery == "missing" ? 0 : 3,
                    "highlights": [], "screen": ["session_id": session, "cells": [], "rows": 24, "cols": 80,
                    "cursor_row": 0, "cursor_col": 0, "cursor_visible": false, "scrollback_offset": 1]]
                return String(decoding: try! JSONSerialization.data(withJSONObject: result), as: UTF8.self)
            }
            return "{\"busy\":true}"
        }
        finder.open(session: "left", request: request)
        check(calls.isEmpty, "An empty query must not scan or poll")
        finder.query = "discarded"
        finder.search()
        finder.query = "needle"
        finder.search()
        wait()
        check(calls.filter { $0.1 == "start" }.map { $0.2 } == ["needle"], "Typing must debounce obsolete queries")
        check(finder.result?.total == 3 && !finder.busy, "Polling must publish the counter")
        finder.navigate(backwards: true)
        wait(0.1)
        check(calls.contains { $0.1 == "previous" }, "Previous must navigate in its originating pane")
        finder.query = "missing"
        finder.search()
        wait()
        check(finder.result?.index == 0 && finder.result?.total == 0, "No matches is zero of zero")
        let count = calls.count
        finder.navigate(backwards: false)
        wait(0.05)
        check(calls.count == count, "No-match navigation must not reach the engine")
        finder.open(session: "right", request: request)
        wait()
        check(calls.contains { $0.0 == "left" && $0.1 == "close" }, "Changing panes must release the old snapshot")
        check(finder.result?.screen?.session_id == "right", "A stale pane's result must not be shown")
        finder.search(refresh: true)
        finder.close()
        let closedCount = calls.count
        wait()
        check(calls.count == closedCount && finder.result == nil, "Closing must cancel debounce and polling")
        finder.query = "unavailable"
        finder.open(session: "left", request: request)
        wait()
        check(finder.error != nil && !finder.busy, "A failed search must leave the field usable")
        finder.query = "needle"
        finder.search()
        wait()
        check(calls.last(where: { $0.0 == "left" && $0.1 == "start" })?.2 == "needle"
              && finder.result?.total == 3 && finder.error == nil, "Editing after an error must restart the search")
        finder.close()

        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 100),
                              styleMask: [.titled], backing: .buffered, defer: false)
        let field = NiaFindField.Field(frame: NSRect(x: 0, y: 50, width: 300, height: 24))
        let terminal = NSTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
        var text = "needle", edits = 0, navigations = 0, closes = 0, focused = 0
        var backwards = false
        let binding = Binding(get: { text }, set: { text = $0 })
        field.value = NiaFindField(text: binding, focusEpoch: 1, onChange: { edits += 1 },
                                   onNavigate: { backwards = $0; navigations += 1 }, onClose: { closes += 1 },
                                   onFocus: { focused += 1 })
        field.stringValue = text
        field.delegate = field
        window.contentView!.addSubview(terminal)
        window.contentView!.addSubview(field)
        check(window.firstResponder === field.currentEditor(), "Opening find must focus the native field editor")
        field.stringValue = "ámbito"
        field.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
        check(text == "ámbito" && edits == 1, "Native editing must update the query")
        let editor = field.currentEditor() as! NSTextView
        check(field.control(field, textView: editor, doCommandBy: #selector(NSResponder.insertNewline(_:))), "Return must be handled")
        check(field.control(field, textView: editor, doCommandBy: #selector(NSResponder.cancelOperation(_:))), "Escape must be handled")
        check(navigations == 1 && closes == 1, "Navigation and Escape must not enter text")
        check(field.control(field, textView: editor, doCommandBy: #selector(NSResponder.insertLineBreak(_:))), "Shift-Return must be handled")
        check(backwards && navigations == 2, "Shift-Return must navigate backwards, not insert a newline")
        field.controlTextDidBeginEditing(Notification(name: NSControl.textDidBeginEditingNotification))
        check(focused > 0, "Returning to a search field must identify the active split pane")
        check(window.makeFirstResponder(terminal), "The terminal must regain focus")
        field.applyFocus()
        check(window.firstResponder === terminal.currentEditor(), "Redraws cannot steal focus back to search")
        field.value = NiaFindField(text: binding, focusEpoch: 2, onChange: {}, onNavigate: { _ in }, onClose: {})
        field.applyFocus()
        check(window.firstResponder === field.currentEditor(), "Repeating Cmd+F must focus the field again")
        print("Terminal find: debounce, cancellation, counters, pane isolation and AppKit focus passed")
    }
}
