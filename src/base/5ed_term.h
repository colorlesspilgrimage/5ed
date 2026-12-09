#if !defined(FIVEED_TERM_H)
#define FIVEED_TERM_H

enum{
    TermAttr_Bold = 0x1,
    TermAttr_Dim = 0x2,
    TermAttr_Italic = 0x4,
    TermAttr_Underline = 0x8,
    TermAttr_Blink = 0x10,
    TermAttr_Inverse = 0x20,
    TermAttr_Hidden = 0x40,
    TermAttr_Strike = 0x80,
    TermAttr_WideTail = 0x100,
    TermAttr_Wrapped = 0x200,
};

#define TERM_COLOR_DEFAULT 0u
#define TERM_COLOR_INDEX(n) (0x01000000u | (u32)(n))
#define TERM_COLOR_RGB(r, g, b) (0x02000000u | ((u32)(r) << 16) | ((u32)(g) << 8) | (u32)(b))

struct Term_Cell{
    u32 ch;
    u32 fg;
    u32 bg;
    u16 attr;
};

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
    TermParse_String,
    TermParse_StringEscape,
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

    Term_Screen main_screen;
    Term_Screen alt_screen;
    b32 using_alt;

    i32 cur_x;
    i32 cur_y;
    b32 pending_wrap;
    u32 cur_fg;
    u32 cur_bg;
    u16 cur_attr;
    i32 scroll_top;
    i32 scroll_bot;
    Term_Saved_Cursor saved_main;
    Term_Saved_Cursor saved_alt;
    b8 *tabs;

    b32 mode_wrap;
    b32 mode_origin;
    b32 mode_insert;
    b32 mode_newline;
    b32 cursor_visible;
    b32 app_cursor_keys;
    b32 app_keypad;
    b32 bracketed_paste;
    b32 focus_events;
    i32 mouse_mode;
    i32 mouse_encoding;
    b32 mouse_tracking;
    b32 sync_output;

    u8 charset[2];
    i32 gl;

    Term_Cell **sb_lines;
    i32 *sb_widths;
    i32 sb_count;
    i32 sb_start;
    i32 sb_max;
    i64 sb_pushed;

    Term_Parse_State state;
    i32 params[TERM_MAX_PARAMS];
    b8 param_colon[TERM_MAX_PARAMS];
    i32 param_count;
    b32 param_seen;
    u8 inter[4];
    i32 inter_count;
    u8 private_marker;
    u8 string_kind;
    char string_buf[TERM_STRING_MAX];
    i32 string_size;
    u32 utf8_code;
    i32 utf8_left;
    u32 last_printed;

    u8 reply[TERM_REPLY_MAX];
    u32 reply_size;

    char title[TERM_TITLE_MAX];
    u64 generation;
};

void term_init(Term *term, i32 cols, i32 rows, i32 scrollback_max);
void term_free(Term *term);

void term_feed(Term *term, u8 *data, u64 size);

void term_resize(Term *term, i32 cols, i32 rows);

Term_Cell* term_view_line(Term *term, i32 r, i32 offset, i32 *width_out);
i32 term_scrollback_count(Term *term);

u32 term_take_reply(Term *term, u8 *out, u32 max);

u32 term_encode_key(Term *term, Key_Code code, u32 mods, u8 *out, u32 max);

u32 term_paste_begin(Term *term, u8 *out, u32 max);
u32 term_paste_end(Term *term, u8 *out, u32 max);

enum{
    TermMouse_Press,
    TermMouse_Release,
    TermMouse_Motion,
    TermMouse_WheelUp,
    TermMouse_WheelDown,
};
u32 term_encode_mouse(Term *term, i32 kind, i32 button, u32 mods, i32 x, i32 y, u8 *out, u32 max);

i64 term_line_id(Term *term, i32 r, i32 offset);
Term_Cell* term_line_by_id(Term *term, i64 id, i32 *width_out);
u32 term_select_text(Term *term, i64 id0, i32 col0, i64 id1, i32 col1, u8 *out, u32 max);
void term_word_range(Term_Cell *cells, i32 width, i32 col, i32 *first, i32 *last);

i32 term_char_width(u32 code);

u32 term_line_to_utf8(Term_Cell *cells, i32 width, u8 *out, u32 max);
b32 term_row_wrapped(Term_Cell *cells, i32 width);
u32 term_line_to_utf8_part(Term_Cell *cells, i32 width, u8 *out, u32 max, b32 keep_all);

#endif
