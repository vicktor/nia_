// SPDX-License-Identifier: MPL-2.0
// Isolated compatibility probe; not linked into the shipping terminal.
#include <ghostty/vt.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static GhosttyTerminal terminal;
static void reset(unsigned cols, unsigned rows) {
    ghostty_terminal_free(terminal);
    assert(ghostty_terminal_new(NULL, &terminal, cols, rows) == GHOSTTY_SUCCESS);
}
static void feed(const char *text) {
    ghostty_terminal_vt_write(terminal, (const uint8_t *)text, strlen(text));
}
static char *capture(GhosttyFormatterFormat format, bool unwrap) {
    GhosttyFormatter formatter;
    assert(ghostty_formatter_terminal_new(NULL, &formatter, terminal) == GHOSTTY_SUCCESS);
    assert(ghostty_formatter_set(formatter, GHOSTTY_FORMATTER_OPT_EMIT, &format) == GHOSTTY_SUCCESS);
    assert(ghostty_formatter_set(formatter, GHOSTTY_FORMATTER_OPT_UNWRAP, &unwrap) == GHOSTTY_SUCCESS);
    size_t size = 0;
    GhosttyResult result = ghostty_formatter_format_buf(formatter, NULL, 0, &size);
    assert(result == GHOSTTY_OUT_OF_SPACE || result == GHOSTTY_SUCCESS);
    char *text = calloc(size + 1, 1);
    assert(text);
    assert(ghostty_formatter_format_buf(formatter, (uint8_t *)text, size, &size) == GHOSTTY_SUCCESS);
    ghostty_formatter_free(formatter);
    return text;
}
static void cursor(unsigned x, unsigned y) {
    uint16_t actual_x = 0, actual_y = 0;
    assert(ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_CURSOR_X, &actual_x) == GHOSTTY_SUCCESS);
    assert(ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_CURSOR_Y, &actual_y) == GHOSTTY_SUCCESS);
    if (actual_x != x || actual_y != y) {
        fprintf(stderr, "cursor: expected %u,%u; got %u,%u\n", x, y, actual_x, actual_y);
        abort();
    }
}
int main(void) {
    reset(80, 24);
    feed("\x1b[1;25H\x1b[2Z");
    cursor(8, 0);
    feed("\x1b[Z");
    cursor(0, 0);
    puts("PASS CBT: default and explicit counts");

    reset(5, 3);
    feed("\x1b[?7l1234567");
    cursor(4, 0);
    char *text = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, false);
    assert(strcmp(text, "12347") == 0);
    free(text);
    feed("\x1b[?7hXY");
    // Ghostty retains pending-wrap at the margin when DECAWM is enabled.
    cursor(2, 1);
    puts("PASS DECAWM: disabled and enabled wrapping");

    const char *unicode = "año café 日本 🧪 fin";
    reset(80, 24);
    feed(unicode);
    char *expected = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, false);
    for (size_t split = 1; split < strlen(unicode); ++split) {
        reset(80, 24);
        ghostty_terminal_vt_write(terminal, (const uint8_t *)unicode, split);
        ghostty_terminal_vt_write(terminal, (const uint8_t *)unicode + split, strlen(unicode) - split);
        text = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, false);
        assert(strcmp(text, expected) == 0);
        free(text);
    }
    free(expected);
    puts("PASS UTF-8: every packet boundary, wide characters and accents");

    reset(12, 4);
    feed("abcdefghijklmnopqrstuvwx");
    assert(ghostty_terminal_resize(terminal, 8, 6, 8, 16) == GHOSTTY_SUCCESS);
    text = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, true);
    assert(strcmp(text, "abcdefghijklmnopqrstuvwx") == 0);
    free(text);
    puts("PASS resize: reflow preserves a soft-wrapped line");

    reset(20, 4);
    feed("\x1b[1;31mRED\x1b[0m\r\nnormal");
    text = capture(GHOSTTY_FORMATTER_FORMAT_VT, false);
    char *formatted = text;
    reset(20, 4);
    feed(formatted);
    text = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, false);
    assert(strcmp(text, "RED\nnormal") == 0);
    assert(strstr(formatted, "\x1b[") && strstr(formatted, "RED"));
    char *roundtrip = capture(GHOSTTY_FORMATTER_FORMAT_VT, false);
    assert(strcmp(roundtrip, formatted) == 0);
    free(roundtrip);
    free(formatted);
    free(text);
    feed("\x1b[?1049hOTHER\x1b[?1049l");
    text = capture(GHOSTTY_FORMATTER_FORMAT_PLAIN, false);
    assert(strcmp(text, "RED\nnormal") == 0);
    free(text);
    puts("PASS styled capture replay and alternate-screen restoration");

    GhosttyRenderState frame;
    assert(ghostty_render_state_new(NULL, &frame) == GHOSTTY_SUCCESS);
    assert(ghostty_render_state_update(frame, terminal) == GHOSTTY_SUCCESS);
    ghostty_terminal_free(terminal);
    terminal = NULL;
    // Frame ownership is independent of the live parser, as needed by Metal.
    uint16_t frame_cols = 0;
    assert(ghostty_render_state_get(frame, GHOSTTY_RENDER_STATE_DATA_COLS, &frame_cols) == GHOSTTY_SUCCESS);
    assert(frame_cols == 20);
    ghostty_render_state_free(frame);
    puts("PASS independent render snapshot lifetime");
    return 0;
}
