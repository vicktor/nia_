// SPDX-License-Identifier: MPL-2.0
import SwiftUI

struct NiaProgramStatus: Decodable, Hashable {
    let state: String
    let kind: String?
    let app: String?
    let title: String?
    let message: String?
    let progress: Int?

    var symbol: String? {
        switch state {
        case "blocked": return kind == "auth" ? "lock.fill" : kind == "question" ? "questionmark.circle.fill" : "hand.raised.fill"
        case "done": return "checkmark.circle.fill"
        case "error": return "exclamationmark.circle.fill"
        default: return nil
        }
    }
    var labelKey: String {
        switch state {
        case "working": return "Trabajando"
        case "blocked": return "Esperando respuesta"
        case "done": return "Tarea terminada"
        case "error": return "Error en la tarea"
        default: return "En reposo"
        }
    }
    var detail: String {
        var parts = [NiaL10n.string(labelKey)]
        parts += [app, title, message].compactMap { $0 }.filter { !$0.isEmpty }
        if let progress, (0...100).contains(progress) { parts.append("\(progress) %") }
        return parts.joined(separator: " · ")
    }
}

/// Only this small view animates; terminal frames and the session list keep
/// their existing refresh cadence. Removing the active view stops its animation.
struct NiaSessionActivityDot: View {
    let color: Color
    let active: Bool
    var status: NiaProgramStatus? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Group {
            if let symbol = status?.symbol {
                Image(systemName: symbol)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(status?.state == "error" ? Color.red : status?.state == "blocked" ? Color.orange : color)
            } else if active && !reduceMotion {
                NiaPulsingSessionDot(color: color)
            } else {
                ZStack {
                    if active {
                        Circle().stroke(color.opacity(0.55), lineWidth: 1)
                            .frame(width: 13, height: 13)
                    }
                    Circle().fill(color).frame(width: 8, height: 8)
                }
            }
        }
        .frame(width: 18, height: 18)
        .allowsHitTesting(false)
        .accessibilityHidden(true) // The color control provides the status label.
    }
}

private struct NiaPulsingSessionDot: View {
    let color: Color
    @State private var expanded = false

    var body: some View {
        ZStack {
            Circle().stroke(color.opacity(expanded ? 0.4 : 0.18), lineWidth: 1)
                .frame(width: 13, height: 13)
                .scaleEffect(expanded ? 1.12 : 1)
            Circle().fill(color).frame(width: 8, height: 8)
                .scaleEffect(expanded ? 1.15 : 1)
                .opacity(expanded ? 1 : 0.75)
        }
        .onAppear {
            withAnimation(.easeInOut(duration: 1.4).repeatForever(autoreverses: true)) {
                expanded = true
            }
        }
    }
}
