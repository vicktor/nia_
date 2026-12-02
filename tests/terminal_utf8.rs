// SPDX-License-Identifier: MPL-2.0
use std::num::NonZeroU16;

fn new_parser() -> vt100::Parser {
    vt100::Parser::new(
        NonZeroU16::new(4).unwrap(),
        NonZeroU16::new(80).unwrap(),
        10,
    )
}

#[test]
fn split_utf8_preserves_text_cursor_and_controls_at_every_boundary() {
    // The agy capture splits ú after its first byte, followed by a space and
    // another multibyte character. The partial decoder must consume only ú.
    for text in ["ú 漢字 ✅", "ú\n漢字", "ú\r漢字", "áX界", "界 ✅"] {
        let bytes = text.as_bytes();
        let mut whole = new_parser();
        whole.process(bytes);
        for split in 0..=bytes.len() {
            let mut streamed = new_parser();
            streamed.process(&bytes[..split]);
            streamed.process(&bytes[split..]);
            assert_eq!(
                streamed.screen().state_formatted(),
                whole.screen().state_formatted(),
                "text={text:?}, split={split}"
            );
        }
    }
}

#[test]
fn split_utf8_preserves_scrollback_during_repeated_redraws() {
    let text = "\x1b[32mú 漢字 ✅\x1b[m\r\n".repeat(12);
    let bytes = text.as_bytes();
    let mut whole = new_parser();
    whole.process(bytes);
    for packet_size in 1..=bytes.len() {
        let mut streamed = new_parser();
        for packet in bytes.chunks(packet_size) {
            streamed.process(packet);
        }
        assert_eq!(
            streamed.screen().scrollback_len(),
            whole.screen().scrollback_len()
        );
        for offset in 0..=whole.screen().scrollback_len() {
            streamed.screen_mut().set_scrollback(offset);
            whole.screen_mut().set_scrollback(offset);
            assert_eq!(
                streamed.screen().state_formatted(),
                whole.screen().state_formatted(),
                "packet_size={packet_size}, scrollback={offset}"
            );
        }
        whole.screen_mut().set_scrollback(0);
    }
}
