# nia_ streaming UTF-8 compatibility patch

Source: `vte` **0.15.0**, https://github.com/alacritty/vte, distributed under
MIT or Apache-2.0 (both licenses preserved). Source, manifest and README are
copied from the crates.io release.

Local change: in `Parser::advance_partial_utf8`, consume only the bytes of the
first decoded character, matching what was actually dispatched. Previously,
splitting `ú 漢` after the first byte of `ú` caused the parser to consume the
following space without printing it. Newlines and carriage returns in the same
position could also be lost. This occurred in a real agy response capture and
depended on PTY packet boundaries, so replaying the complete stream at once
could hide the problem.

The upstream master implementation already uses the first character's byte
length in this branch:
https://github.com/alacritty/vte/blob/master/src/lib.rs
This is a minimal backport, without other upstream changes.

Changed source file: `src/lib.rs` (one return expression and its comment).
Regression coverage: nia_'s `tests/terminal_utf8.rs`, checking every split
position and repeated output across packet sizes and scrollback offsets.

Remove this patch after a released dependency includes the correction and the
same tests pass. No captured conversation data is included.
