// SPDX-License-Identifier: MPL-2.0
use std::num::NonZeroU16;

fn new_parser(cols: u16) -> vt100::Parser {
    vt100::Parser::new(
        NonZeroU16::new(4).unwrap(),
        NonZeroU16::new(cols).unwrap(),
        10,
    )
}

#[test]
fn backtabs_use_previous_eight_column_stop_and_default_count() {
    for (column, sequence, expected) in [
        (1, "\x1b[Z", 0),
        (8, "\x1b[Z", 0),
        (9, "\x1b[Z", 0),
        (10, "\x1b[Z", 8),
        (25, "\x1b[0Z", 16),
        (25, "\x1b[2Z", 8),
        (25, "\x1b[65535Z", 0),
    ] {
        let mut parser = new_parser(80);
        parser.process(format!("\x1b[2;{column}H{sequence}").as_bytes());
        assert_eq!(parser.screen().cursor_position(), (1, expected));
    }
}

#[test]
fn backtab_cancels_pending_wrap_without_scrolling_or_erasing() {
    // At a nine-column right margin, a pending wrap must first be clamped
    // to the last cell, then move to the previous stop (column zero).
    let mut parser = new_parser(9);
    parser.process(b"123456789\x1b[ZX");
    assert_eq!(parser.screen().contents(), "X23456789");
    assert_eq!(parser.screen().cursor_position(), (0, 1));
    assert_eq!(parser.screen().scrollback_len(), 0);

    let mut narrow = new_parser(1);
    narrow.process(b"a\x1b[65535Zb");
    assert_eq!(narrow.screen().contents(), "b");
    assert_eq!(narrow.screen().scrollback_len(), 0);
}

#[test]
fn agy_disabled_autowrap_overwrites_margin_instead_of_moving_rows() {
    let mut parser = new_parser(9);
    parser.process(b"\x1b[?7l123456789XY");
    assert_eq!(parser.screen().contents(), "12345678Y");
    assert_eq!(parser.screen().cursor_position().0, 0);
    assert!(!parser.screen().row_wrapped(0));
    parser.process(b"\x1b[?7hZ");
    assert_eq!(parser.screen().cell(1, 0).unwrap().contents(), "Z");
}

#[test]
fn disabled_autowrap_handles_wide_characters_and_combining_marks() {
    let mut parser = new_parser(9);
    parser.process("\x1b[?7l1234567界X\u{301}".as_bytes());
    assert_eq!(parser.screen().cursor_position().0, 0);
    assert_eq!(parser.screen().cell(0, 8).unwrap().contents(), "X\u{301}");
    assert!(!parser.screen().cell(0, 7).unwrap().is_wide());
    parser.process("界".as_bytes()); // Cannot fit at the right margin.
    assert_eq!(parser.screen().cursor_position().0, 0);
    assert_eq!(parser.screen().cell(0, 8).unwrap().contents(), "X\u{301}");
}

#[test]
fn saved_cursor_and_reset_restore_autowrap_mode() {
    let mut parser = new_parser(9);
    parser.process(b"\x1b[?7l\x1b7\x1b[?7h\x1b8abcdefghijk");
    assert_eq!(parser.screen().contents(), "abcdefghk");
    parser.process(b"\x1bcabcdefghijk");
    assert_eq!(parser.screen().cell(1, 0).unwrap().contents(), "j");
}

#[test]
fn disabled_autowrap_survives_screen_serialization_and_unicode_widening() {
    let mut parser = new_parser(9);
    parser.process("\x1b[?7l12345678❤\u{fe0f}".as_bytes());
    assert_eq!(parser.screen().cursor_position().0, 0);
    assert!(!parser.screen().cell(0, 8).unwrap().is_wide());
    let mut restored = new_parser(9);
    restored.process(parser.screen().state_formatted().as_bytes());
    restored.process(b"XY");
    assert_eq!(restored.screen().contents(), "12345678Y");
    assert_eq!(restored.screen().cursor_position().0, 0);
}
