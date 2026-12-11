// SPDX-License-Identifier: MPL-2.0
import SwiftUI
import AppKit

struct NiaFindReply: Decodable {
    var busy: Bool?
    var error: String?
    var total: Int?
    var index: Int?
    var screen: ScreenSnapshot?
    var highlights: [NiaFindHighlight]?
}

/// One search per window, explicitly bound to its originating terminal pane.
/// The service does the scan; only short start/poll messages cross the UI bridge.
@MainActor final class NiaTerminalFinder: ObservableObject {
    @Published private(set) var sessionID: String?
    @Published var query = ""
    @Published private(set) var result: NiaFindReply?
    @Published private(set) var busy = false
    @Published private(set) var error: String?
    @Published private(set) var revision: UInt64 = 0
    @Published private(set) var focusEpoch: UInt64 = 0
    private var request: ((String, String) -> String)?
    private var pending: Task<Void, Never>?
    private var started = false

    func open(session: String, request: @escaping (String, String) -> String) {
        if sessionID != session {
            close()
            sessionID = session
            self.request = request
            search()
        }
        focusEpoch &+= 1
    }
    func close() {
        pending?.cancel()
        pending = nil
        if started { _ = call(["action": "close"]) }
        sessionID = nil
        request = nil
        result = nil
        busy = false
        error = nil
        started = false
    }
    func search(refresh: Bool = false) {
        guard sessionID != nil else { return }
        pending?.cancel()
        result = nil
        error = nil
        revision &+= 1
        if query.isEmpty {
            if started { _ = call(["action": "close"]) }
            started = false
            busy = false
            return
        }
        busy = true
        let query = query
        pending = Task { [weak self] in
            do { try await Task.sleep(for: .milliseconds(180)) } catch { return }
            guard let self, !Task.isCancelled else { return }
            let action = !self.started || refresh ? "start" : "query"
            self.started = true
            await self.receive(self.call(["action": action, "query": query]))
        }
    }
    func navigate(backwards: Bool) {
        guard !busy, (result?.total ?? 0) > 0 else { return }
        perform(["action": backwards ? "previous" : "next"])
    }
    func scroll(_ lines: Int) {
        guard !busy, result?.screen != nil else { return }
        perform(["action": "scroll", "lines": Int32(clamping: lines)])
    }
    private func perform(_ payload: [String: Any]) {
        pending?.cancel()
        busy = true
        pending = Task { [weak self] in
            guard let self else { return }
            await self.receive(self.call(payload))
        }
    }
    private func call(_ payload: [String: Any]) -> NiaFindReply? {
        guard let sessionID, let request,
              let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8) else { return nil }
        return try? JSONDecoder().decode(NiaFindReply.self, from: Data(request(sessionID, json).utf8))
    }
    private func receive(_ first: NiaFindReply?) async {
        var reply = first
        while !Task.isCancelled {
            guard let value = reply else {
                fail("No se pudo buscar en el terminal")
                return
            }
            if let message = value.error {
                fail(message)
                return
            }
            if value.screen != nil {
                result = value
                revision &+= 1
                busy = false
                return
            }
            guard value.busy == true else {
                fail("No se pudo buscar en el terminal")
                return
            }
            do { try await Task.sleep(for: .milliseconds(30)) } catch { return }
            reply = call(["action": "poll"])
        }
    }
    private func fail(_ message: String) {
        if started { _ = call(["action": "close"]) }
        started = false
        busy = false
        error = NiaL10n.string(message)
    }
}

struct NiaTerminalFindBar: View {
    @ObservedObject var finder: NiaTerminalFinder
    let onClose: () -> Void
    let onFocus: () -> Void
    var body: some View {
        VStack(spacing: 5) {
            NiaFindField(text: $finder.query, focusEpoch: finder.focusEpoch,
                         onChange: { finder.search() },
                         onNavigate: { finder.navigate(backwards: $0) }, onClose: onClose, onFocus: onFocus)
                .frame(height: 24)
            HStack(spacing: 6) {
                if finder.busy {
                    ProgressView().controlSize(.mini)
                    Text("Buscando…").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                } else if let error = finder.error {
                    Text(error).font(.caption).foregroundStyle(.red).lineLimit(1).help(error)
                } else if !finder.query.isEmpty {
                    Text(String(format: NiaL10n.string("%d de %d"), finder.result?.index ?? 0, finder.result?.total ?? 0))
                        .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        .lineLimit(1).minimumScaleFactor(0.65)
                        .accessibilityLabel(String(format: NiaL10n.string("Coincidencia %d de %d"),
                                                   finder.result?.index ?? 0, finder.result?.total ?? 0))
                }
                Spacer(minLength: 0)
                Button { finder.search(refresh: true) } label: { Image(systemName: "arrow.clockwise") }
                    .help("Actualizar búsqueda con la salida reciente")
                    .disabled(finder.query.isEmpty)
                Button { finder.navigate(backwards: true) } label: { Image(systemName: "chevron.up") }
                    .help("Coincidencia anterior (⇧↩ o ⇧⌘G)")
                    .disabled(finder.busy || (finder.result?.total ?? 0) == 0)
                Button { finder.navigate(backwards: false) } label: { Image(systemName: "chevron.down") }
                    .help("Coincidencia siguiente (↩ o ⌘G)")
                    .disabled(finder.busy || (finder.result?.total ?? 0) == 0)
                Button(action: onClose) { Image(systemName: "xmark") }.help("Cerrar búsqueda (Esc)")
            }
            .buttonStyle(.borderless)
        }
        .padding(8)
        .frame(maxWidth: .infinity)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 9))
        .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(.primary.opacity(0.12)) }
        .shadow(color: .black.opacity(0.15), radius: 5, y: 2)
        .padding(6)
    }
}

/// AppKit's field editor handles selection, accents, IME and the standard text
/// shortcuts. Return/Shift-Return and Escape never reach the shell.
struct NiaFindField: NSViewRepresentable {
    @Binding var text: String
    let focusEpoch: UInt64
    let onChange: () -> Void
    let onNavigate: (Bool) -> Void
    let onClose: () -> Void
    var onFocus: () -> Void = {}

    final class Field: NSSearchField, NSSearchFieldDelegate {
        var value: NiaFindField?
        var appliedFocus: UInt64 = 0
        override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); applyFocus() }
        override func mouseDown(with event: NSEvent) {
            super.mouseDown(with: event)
            value?.onFocus()
        }
        func controlTextDidBeginEditing(_ notification: Notification) { value?.onFocus() }
        func applyFocus() {
            guard let value, value.focusEpoch != appliedFocus, let window else { return }
            if window.makeFirstResponder(self) {
                appliedFocus = value.focusEpoch
                currentEditor()?.selectAll(nil)
            }
        }
        func controlTextDidChange(_ notification: Notification) {
            value?.text = stringValue
            value?.onChange()
        }
        func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            if selector == #selector(NSResponder.insertNewline(_:)) ||
                selector == #selector(NSResponder.insertLineBreak(_:)) ||
                selector == #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)) {
                value?.onNavigate(selector == #selector(NSResponder.insertLineBreak(_:)) ||
                                  NSApp.currentEvent?.modifierFlags.contains(.shift) == true)
                return true
            }
            if selector == #selector(NSResponder.cancelOperation(_:)) {
                value?.onClose()
                return true
            }
            return false
        }
    }
    func makeNSView(context: Context) -> Field {
        let field = Field()
        field.placeholderString = NiaL10n.string("Buscar en el terminal")
        field.setAccessibilityLabel(NiaL10n.string("Buscar en el terminal"))
        field.sendsSearchStringImmediately = true
        field.delegate = field
        field.value = self
        field.stringValue = text
        return field
    }
    func updateNSView(_ field: Field, context: Context) {
        field.value = self
        if field.stringValue != text { field.stringValue = text }
        field.applyFocus()
    }
}
