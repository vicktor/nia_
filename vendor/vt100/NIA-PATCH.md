# nia_ terminal compatibility patch

Source: `vt100` **0.18.1**, https://github.com/doy/vt100-rust, MIT license
(preserved in `LICENSE`). The source files are copied from the crates.io release.
The manifest omits upstream development dependencies and the changelog include;
nia_ runs its own regression tests against this dependency.

Local change: implement **CBT (`CSI Ps Z`)** using the same fixed eight-column
tab stops as the existing HT implementation. Antigravity CLI uses CBT while
updating existing rows. Ignoring it makes subsequent text replace the wrong
columns, leaving stale words and displacing the input cursor. Counts default to
one; large counts clamp to column zero; movement cancels pending right-margin
wrap without changing rows, text, or attributes.

Also implement **DECAWM (`CSI ? 7 h/l`)**. Disabling automatic wrapping keeps
subsequent text on the current row at the right margin; reenabling it restores
normal wrapping. Characters that cannot fit completely on that row do not
spill onto the next row. Reset, saved cursor and serialized screen state retain
the appropriate mode. The captured agy output also uses this mode, and its
absence reproduces displaced rows when replayed at a narrower width.

Changed source files: `src/perform.rs`, `src/screen.rs`, `src/grid.rs`.
Regression coverage: `tests/terminal_tabs.rs` and
`agy_backtabs_redraw_in_place_across_pty_packet_boundaries` in nia_'s core tests.
The fixtures contain synthetic text, not captured conversations.

Remove this patch when upgrading to an upstream release with equivalent CBT
and DECAWM support, after running the same tests. This patch does not add custom tab stops,
automatic line reflow, or terminal capability negotiation.
