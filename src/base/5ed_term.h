// Terminal emulator for agent panes: a screen grid, an escape sequence parser and key encoding.
// It has no I/O. The caller feeds it the bytes a program wrote to its pty (term_feed), reads the
// grid to draw it, and writes the bytes of term_take_reply and term_encode_key to the pty.
// The model is xterm, as far as full-screen programs need it: cursor movement, SGR colors
// (16, 256 and true color), the alternate screen, scroll regions, scrollback, DEC line drawing,
// bracketed paste, mouse reporting, wide characters and resize. A resize to another width
// reflows the main screen and its scrollback. It has no combining characters (they are dropped).

#if !defined(FIVEED_TERM_H)
#define FIVEED_TERM_H

// Cell attributes.
enum{
    TermAttr_Bold = 0x1,
    TermAttr_Dim = 0x2,
    TermAttr_Italic = 0x4,
    TermAttr_Underline = 0x8,
    TermAttr_Blink = 0x10,
    TermAttr_Inverse = 0x20,
    TermAttr_Hidden = 0x40,
    TermAttr_Strike = 0x80,
    TermAttr_WideTail = 0x100, // the right half of a wide character. Draw nothing for it.
    TermAttr_Wrapped = 0x200, // on the last cell of a row: the line went on in the next row (an automatic wrap). A resize joins the rows.
};

// A color is 0 (the default color), TERM_COLOR_INDEX(n) for the 256 color palette, or
// TERM_COLOR_RGB(r, g, b).
#define TERM_COLOR_DEFAULT 0u
#define TERM_COLOR_INDEX(n) (0x01000000u | (u32)(n))
#define TERM_COLOR_RGB(r, g, b) (0x02000000u | ((u32)(r) << 16) | ((u32)(g) << 8) | (u32)(b))

struct Term_Cell{
    u32 ch; // a code point. 0 is an empty cell, drawn as a space.
    u32 fg;
    u32 bg;
    u16 attr;
};

// Modifiers for term_encode_key.
enum{
    TermMod_Shift = 0x1,
    TermMod_Alt = 0x2,
    TermMod_Control = 0x4,
};

enum Term_Parse_State{
    TermParse_Ground,
    TermParse_Escape,
    TermParse_EscapeIntermediate,
    TermParse_Csi,
    TermParse_String, // OSC, DCS, SOS, PM and APC: text up to BEL or ST
    TermParse_StringEscape, // ESC inside a string, expecting '\'
};

#define TERM_MAX_PARAMS 16
#define TERM_REPLY_MAX 1024
#define TERM_TITLE_MAX 256
#define TERM_STRING_MAX 512

struct Term_Saved_Cursor{
    i32 x;
    i32 y;
    u32 fg;
    u32 bg;
    u16 attr;
    b32 pending_wrap;
    b32 origin_mode;
    i32 gl;
    u8 charset[2];
};

struct Term_Screen{
    Term_Cell **rows;
};

struct Term{
    i32 cols;
    i32 rows;

    // The two screens. Only one is shown. The main screen has scrollback.
    Term_Screen main_screen;
    Term_Screen alt_screen;
    b32 using_alt;

    // Cursor and the attributes of the next character.
    i32 cur_x;
    i32 cur_y;
    b32 pending_wrap; // the cursor is past the last column and wraps at the next character
    u32 cur_fg;
    u32 cur_bg;
    u16 cur_attr;
    i32 scroll_top; // the scroll region, both inclusive
    i32 scroll_bot;
    Term_Saved_Cursor saved_main;
    Term_Saved_Cursor saved_alt;
    b8 *tabs;

    // Modes.
    b32 mode_wrap;
    b32 mode_origin;
    b32 mode_insert;
    b32 mode_newline; // LF also does CR
    b32 cursor_visible;
    b32 app_cursor_keys;
    b32 app_keypad;
    b32 bracketed_paste;
    b32 focus_events;
    i32 mouse_mode; // 0 off, 1000 buttons and wheel, 1002 also motion with a button down, 1003 all motion
    i32 mouse_encoding; // 0 the classic bytes, 1005 UTF-8, 1006 SGR, 1015 urxvt
    b32 mouse_tracking; // mouse_mode is not 0
    b32 sync_output;

    // Character sets: 'B' is ASCII and '0' is DEC special graphics (line drawing).
    u8 charset[2];
    i32 gl;

    // Scrollback of the main screen: a ring of lines, the oldest first.
    Term_Cell **sb_lines;
    i32 *sb_widths;
    i32 sb_count;
    i32 sb_start;
    i32 sb_max;
    i64 sb_pushed; // how many lines ever went to the scrollback. See term_line_id.

    // Parser.
    Term_Parse_State state;
    i32 params[TERM_MAX_PARAMS];
    b8 param_colon[TERM_MAX_PARAMS]; // the separator before this parameter was ':'
    i32 param_count;
    b32 param_seen;
    u8 inter[4];
    i32 inter_count;
    u8 private_marker;
    u8 string_kind; // ']' for OSC, 'P' for DCS and so on
    char string_buf[TERM_STRING_MAX];
    i32 string_size;
    u32 utf8_code;
    i32 utf8_left;
    u32 last_printed; // for REP

    // Output of the emulator for the program: answers to queries.
    u8 reply[TERM_REPLY_MAX];
    u32 reply_size;

    char title[TERM_TITLE_MAX];
    u64 generation; // grows when term_feed changed anything the user can see
};

// Both start with a screen of cols x rows cells and up to scrollback_max lines of scrollback.
void term_init(Term *term, i32 cols, i32 rows, i32 scrollback_max);
void term_free(Term *term);

// Process bytes the program wrote.
void term_feed(Term *term, u8 *data, u64 size);

// Change the size. A new width lays the main screen and its scrollback out again (reflow): rows
// that an automatic wrap joined are one line. The alternate screen keeps its content at the top
// left. When the cursor would be below the new last row, the main screen scrolls up and the top
// lines go to the scrollback.
void term_resize(Term *term, i32 cols, i32 rows);

// The line r (0 to rows - 1) of the picture seen when scrolled back by `offset` lines
// (0 is the live screen). The result has *width_out cells. The offset is limited to the
// scrollback, and is 0 on the alternate screen.
Term_Cell* term_view_line(Term *term, i32 r, i32 offset, i32 *width_out);
i32 term_scrollback_count(Term *term);

// Copies the pending answers (to DSR, DA and similar) to out and clears them.
u32 term_take_reply(Term *term, u8 *out, u32 max);

// The bytes to send for a key. Returns 0 when the key has no encoding here. Then, for a
// printable key without Control or Alt, the caller sends the typed text itself.
u32 term_encode_key(Term *term, Key_Code code, u32 mods, u8 *out, u32 max);

// The text typed (UTF-8, as the system gives it) needs no encoding. For a paste, send
// term_paste_begin, the text and term_paste_end. Both are empty unless bracketed paste is on.
u32 term_paste_begin(Term *term, u8 *out, u32 max);
u32 term_paste_end(Term *term, u8 *out, u32 max);

// Mouse reporting. kind is a TermMouse_ value. button is 0 left, 1 middle, 2 right, or -1 for
// none (a motion with no button down). x and y are cells counted from 0. Returns 0 when the
// program has not asked for this event: the mode is off, or it is a motion the mode does not
// report, or the position does not fit the encoding.
enum{
    TermMouse_Press,
    TermMouse_Release,
    TermMouse_Motion,
    TermMouse_WheelUp,
    TermMouse_WheelDown,
};
u32 term_encode_mouse(Term *term, i32 kind, i32 button, u32 mods, i32 x, i32 y, u8 *out, u32 max);

// Lines have an id that stays with the text when the picture scrolls, for a selection. On the
// main screen, the id of row r when scrolled back by offset lines is sb_pushed - offset + r.
// On the alternate screen it is r.
i64 term_line_id(Term *term, i32 r, i32 offset);
// The line with this id, or 0 when it has left the scrollback or is not on the screen.
Term_Cell* term_line_by_id(Term *term, i64 id, i32 *width_out);
// The text from (id0, col0) to (id1, col1), both included, in either order, as UTF-8 with a new
// line between the lines and no trailing spaces on them. Returns the size.
u32 term_select_text(Term *term, i64 id0, i32 col0, i64 id1, i32 col1, u8 *out, u32 max);
// The columns of the word at col of the line, or of the run of spaces. A word is letters,
// digits and _ - . / ~.
void term_word_range(Term_Cell *cells, i32 width, i32 col, i32 *first, i32 *last);

// The width of a code point in cells: 0, 1 or 2.
i32 term_char_width(u32 code);

// The line as UTF-8, without trailing spaces. For tests and for copying text.
u32 term_line_to_utf8(Term_Cell *cells, i32 width, u8 *out, u32 max);
// Does the line go on in the next row (an automatic wrap)? Copied text has no line break there.
b32 term_row_wrapped(Term_Cell *cells, i32 width);
u32 term_line_to_utf8_part(Term_Cell *cells, i32 width, u8 *out, u32 max, b32 keep_all);

#endif
