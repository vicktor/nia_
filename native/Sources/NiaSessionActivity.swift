// SPDX-License-Identifier: MPL-2.0
import SwiftUI

/// Only this small view animates; terminal frames and the session list keep
/// their existing refresh cadence. Removing the active view stops its animation.
struct NiaSessionActivityDot: View {
    let color: Color
    let active: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Group {
            if active && !reduceMotion {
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
