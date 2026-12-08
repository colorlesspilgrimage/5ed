// Terminal emulator for agent panes. See 5ed_term.h.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>


function Term_Cell
term_blank(Term *term){
    Term_Cell cell = {};
    cell.bg = term->cur_bg;
    return(cell);
}

function Term_Cell*
term_alloc_row(Term *term, i32 cols){
    (void)term;
    return((Term_Cell*)calloc((size_t)Max(cols, 1), sizeof(Term_Cell)));
}

// A wide character is a head cell and a tail cell. After an edit that cut one in two, blank the
// remaining half.
function void
term_fix_row(Term *term, Term_Cell *row, i32 cols){
    for (i32 c = 0; c < cols; c += 1){
        if ((row[c].attr & TermAttr_WideTail) != 0){
            if (c == 0 || (row[c - 1].attr & TermAttr_WideTail) != 0 || term_char_width(row[c - 1].ch) != 2){
                row[c] = term_blank(term);
            }
        }
        else if (term_char_width(row[c].ch) == 2){
            if (c + 1 >= cols || (row[c + 1].attr & TermAttr_WideTail) == 0){
                row[c] = term_blank(term);
            }
        }
    }
}

function void
term_clear_row_range(Term *term, Term_Cell *row, i32 first, i32 opl){
    Term_Cell blank = term_blank(term);
    for (i32 i = first; i < opl; i += 1){
        row[i] = blank;
    }
    if (first > 0 || opl < term->cols){
        term_fix_row(term, row, term->cols);
    }
}

function Term_Screen*
term_screen(Term *term){
    return(term->using_alt ? &term->alt_screen : &term->main_screen);
}

function Term_Cell**
term_rows(Term *term){
    return(term_screen(term)->rows);
}

function void
term_alloc_screen(Term *term, Term_Screen *screen, i32 cols, i32 rows){
    screen->rows = (Term_Cell**)calloc((size_t)rows, sizeof(Term_Cell*));
    for (i32 i = 0; i < rows; i += 1){
        screen->rows[i] = term_alloc_row(term, cols);
    }
}

function void
term_free_screen(Term */*term*/, Term_Screen *screen, i32 rows){
    if (screen->rows != 0){
        for (i32 i = 0; i < rows; i += 1){
            free(screen->rows[i]);
        }
        free(screen->rows);
        screen->rows = 0;
    }
}

function void
term_reset_tabs(Term *term){
    for (i32 i = 0; i < term->cols; i += 1){
        term->tabs[i] = (i % 8 == 0);
    }
}

function void
term_reset_saved(Term_Saved_Cursor *saved){
    block_zero_struct(saved);
    saved->charset[0] = 'B';
    saved->charset[1] = 'B';
}

function void
term_reset_modes(Term *term){
    term->mode_wrap = true;
    term->mode_origin = false;
    term->mode_insert = false;
    term->mode_newline = false;
    term->cursor_visible = true;
    term->app_cursor_keys = false;
    term->app_keypad = false;
    term->bracketed_paste = false;
    term->focus_events = false;
    term->mouse_mode = 0;
    term->mouse_encoding = 0;
    term->mouse_tracking = false;
    term->sync_output = false;
    term->charset[0] = 'B';
    term->charset[1] = 'B';
    term->gl = 0;
    term->cur_fg = 0;
    term->cur_bg = 0;
    term->cur_attr = 0;
    term->pending_wrap = false;
    term->scroll_top = 0;
    term->scroll_bot = term->rows - 1;
    term_reset_saved(&term->saved_main);
    term_reset_saved(&term->saved_alt);
    term_reset_tabs(term);
}

void
term_init(Term *term, i32 cols, i32 rows, i32 scrollback_max){
    block_zero_struct(term);
    term->cols = Max(cols, 1);
    term->rows = Max(rows, 1);
    term->tabs = (b8*)calloc((size_t)term->cols, 1);
    term_alloc_screen(term, &term->main_screen, term->cols, term->rows);
    term_alloc_screen(term, &term->alt_screen, term->cols, term->rows);
    term->sb_max = Max(scrollback_max, 0);
    if (term->sb_max > 0){
        term->sb_lines = (Term_Cell**)calloc((size_t)term->sb_max, sizeof(Term_Cell*));
        term->sb_widths = (i32*)calloc((size_t)term->sb_max, sizeof(i32));
    }
    term_reset_modes(term);
    term->state = TermParse_Ground;
    term->generation = 1;
}

void
term_free(Term *term){
    term_free_screen(term, &term->main_screen, term->rows);
    term_free_screen(term, &term->alt_screen, term->rows);
    for (i32 i = 0; i < term->sb_count; i += 1){
        free(term->sb_lines[(term->sb_start + i) % term->sb_max]);
    }
    free(term->sb_lines);
    free(term->sb_widths);
    free(term->tabs);
    block_zero_struct(term);
}

////////////////////////////////

i32
term_char_width(u32 c){
    if (c < 0x300){
        return(1);
    }
    if ((c >= 0x300 && c <= 0x36F) || (c >= 0x200B && c <= 0x200F) ||
        (c >= 0x20D0 && c <= 0x20FF) || (c >= 0xFE00 && c <= 0xFE0F) ||
        (c >= 0xFE20 && c <= 0xFE2F) || (c >= 0x1AB0 && c <= 0x1AFF) ||
        (c >= 0x1DC0 && c <= 0x1DFF) || c == 0x2060 || c == 0xFEFF ||
        (c >= 0xE0100 && c <= 0xE01EF)){
        return(0);
    }
    if ((c >= 0x1100 && c <= 0x115F) || (c >= 0x2E80 && c <= 0x303E) ||
        (c >= 0x3041 && c <= 0x33FF) || (c >= 0x3400 && c <= 0x4DBF) ||
        (c >= 0x4E00 && c <= 0x9FFF) || (c >= 0xA000 && c <= 0xA4CF) ||
        (c >= 0xAC00 && c <= 0xD7A3) || (c >= 0xF900 && c <= 0xFAFF) ||
        (c >= 0xFE30 && c <= 0xFE6F) || (c >= 0xFF00 && c <= 0xFF60) ||
        (c >= 0xFFE0 && c <= 0xFFE6) || (c >= 0x1F300 && c <= 0x1F64F) ||
        (c >= 0x1F900 && c <= 0x1F9FF) || (c >= 0x20000 && c <= 0x3FFFD)){
        return(2);
    }
    return(1);
}

global_const u32 term_dec_graphics[32] = {
    0x00A0, 0x25C6, 0x2592, 0x2409, 0x240C, 0x240D, 0x240A, 0x00B0,
    0x00B1, 0x2424, 0x240B, 0x2518, 0x2510, 0x250C, 0x2514, 0x253C,
    0x23BA, 0x23BB, 0x2500, 0x23BC, 0x23BD, 0x251C, 0x2524, 0x2534,
    0x252C, 0x2502, 0x2264, 0x2265, 0x03C0, 0x2260, 0x00A3, 0x00B7,
};

////////////////////////////////

function void
term_sb_push(Term *term, Term_Cell *line, i32 width){
    term->sb_pushed += 1;
    if (term->sb_max == 0){
        free(line);
        return;
    }
    if (term->sb_count == term->sb_max){
        free(term->sb_lines[term->sb_start]);
        term->sb_lines[term->sb_start] = line;
        term->sb_widths[term->sb_start] = width;
        term->sb_start = (term->sb_start + 1) % term->sb_max;
    }
    else{
        i32 index = (term->sb_start + term->sb_count) % term->sb_max;
        term->sb_lines[index] = line;
        term->sb_widths[index] = width;
        term->sb_count += 1;
    }
}

// Scrolls the lines top to bot up by n. When save is set, the lines that leave the top go to
// the scrollback if this is the main screen and the region starts at the first row.
function void
term_scroll_up(Term *term, i32 top, i32 bot, i32 n, b32 save){
    Term_Cell **rows = term_rows(term);
    n = Min(n, bot - top + 1);
    for (i32 k = 0; k < n; k += 1){
        Term_Cell *first = rows[top];
        if (save && !term->using_alt && top == 0){
            term_sb_push(term, first, term->cols);
            first = term_alloc_row(term, term->cols);
        }
        for (i32 r = top; r < bot; r += 1){
            rows[r] = rows[r + 1];
        }
        rows[bot] = first;
        term_clear_row_range(term, rows[bot], 0, term->cols);
    }
}

function void
term_scroll_down(Term *term, i32 top, i32 bot, i32 n){
    Term_Cell **rows = term_rows(term);
    n = Min(n, bot - top + 1);
    for (i32 k = 0; k < n; k += 1){
        Term_Cell *last = rows[bot];
        for (i32 r = bot; r > top; r -= 1){
            rows[r] = rows[r - 1];
        }
        rows[top] = last;
        term_clear_row_range(term, rows[top], 0, term->cols);
    }
}

function void
term_index(Term *term){
    if (term->cur_y == term->scroll_bot){
        term_scroll_up(term, term->scroll_top, term->scroll_bot, 1, true);
    }
    else if (term->cur_y < term->rows - 1){
        term->cur_y += 1;
    }
}

function void
term_reverse_index(Term *term){
    if (term->cur_y == term->scroll_top){
        term_scroll_down(term, term->scroll_top, term->scroll_bot, 1);
    }
    else if (term->cur_y > 0){
        term->cur_y -= 1;
    }
}

function void
term_put(Term *term, u32 c){
    if (term->charset[term->gl] == '0' && c >= 0x5F && c <= 0x7E){
        c = term_dec_graphics[c - 0x5F];
    }
    i32 w = term_char_width(c);
    if (w == 0){
        return;
    }
    Term_Cell **rows = term_rows(term);
    if (term->pending_wrap){
        term->pending_wrap = false;
        if (term->mode_wrap){
            rows[term->cur_y][term->cols - 1].attr |= TermAttr_Wrapped;
            term->cur_x = 0;
            term_index(term);
            rows = term_rows(term);
        }
    }
    if (w == 2 && term->cols < 2){
        w = 1;
        c = 0xFFFD;
    }
    if (w == 2 && term->cur_x == term->cols - 1){
        if (term->mode_wrap){
            Term_Cell blank = term_blank(term);
            rows[term->cur_y][term->cur_x] = blank;
            term_fix_row(term, rows[term->cur_y], term->cols);
            rows[term->cur_y][term->cur_x].attr |= TermAttr_Wrapped; // a pad: the wide character starts the next row
            term->cur_x = 0;
            term_index(term);
            rows = term_rows(term);
        }
        else{
            w = 1;
            c = 0xFFFD;
        }
    }
    Term_Cell *row = rows[term->cur_y];
    i32 x = term->cur_x;
    if (term->mode_insert){
        for (i32 i = term->cols - 1; i >= x + w; i -= 1){
            row[i] = row[i - w];
        }
    }
    // Overwriting half of a wide character blanks the other half.
    if ((row[x].attr & TermAttr_WideTail) != 0 && x > 0){
        row[x - 1] = term_blank(term);
    }
    if (x + 1 < term->cols && (row[x + 1].attr & TermAttr_WideTail) != 0 && w == 1){
        row[x + 1] = term_blank(term);
    }
    Term_Cell cell = {};
    cell.ch = c;
    cell.fg = term->cur_fg;
    cell.bg = term->cur_bg;
    cell.attr = term->cur_attr;
    row[x] = cell;
    b32 fix_after = term->mode_insert;
    if (w == 2){
        Term_Cell tail = cell;
        tail.ch = 0;
        tail.attr |= TermAttr_WideTail;
        if (x + 2 < term->cols && (row[x + 2].attr & TermAttr_WideTail) != 0){
            row[x + 2] = term_blank(term);
        }
        row[x + 1] = tail;
    }
    if (fix_after){
        term_fix_row(term, row, term->cols);
    }
    term->cur_x += w;
    if (term->cur_x >= term->cols){
        term->cur_x = term->cols - 1;
        term->pending_wrap = term->mode_wrap;
    }
    term->last_printed = c;
}

////////////////////////////////

function void
term_reply(Term *term, const char *text){
    u32 n = (u32)strlen(text);
    if (term->reply_size + n <= TERM_REPLY_MAX){
        memcpy(term->reply + term->reply_size, text, n);
        term->reply_size += n;
    }
}

function void
term_replyf(Term *term, const char *fmt, i32 a, i32 b){
    char text[64];
    snprintf(text, sizeof(text), fmt, a, b);
    term_reply(term, text);
}

u32
term_take_reply(Term *term, u8 *out, u32 max){
    u32 n = Min(term->reply_size, max);
    memcpy(out, term->reply, n);
    if (n < term->reply_size){
        memmove(term->reply, term->reply + n, term->reply_size - n);
    }
    term->reply_size -= n;
    return(n);
}

function void
term_move_to(Term *term, i32 x, i32 y){
    term->cur_x = clamp(0, x, term->cols - 1);
    term->cur_y = clamp(0, y, term->rows - 1);
    term->pending_wrap = false;
}

// The row of CUP and VPA: relative to the scroll region in origin mode.
function void
term_move_row(Term *term, i32 y){
    if (term->mode_origin){
        y = clamp(term->scroll_top, y + term->scroll_top, term->scroll_bot);
    }
    term->cur_y = clamp(0, y, term->rows - 1);
    term->pending_wrap = false;
}

function void
term_save_cursor(Term *term){
    Term_Saved_Cursor *s = term->using_alt ? &term->saved_alt : &term->saved_main;
    s->x = term->cur_x;
    s->y = term->cur_y;
    s->fg = term->cur_fg;
    s->bg = term->cur_bg;
    s->attr = term->cur_attr;
    s->pending_wrap = term->pending_wrap;
    s->origin_mode = term->mode_origin;
    s->gl = term->gl;
    s->charset[0] = term->charset[0];
    s->charset[1] = term->charset[1];
}

function void
term_restore_cursor(Term *term){
    Term_Saved_Cursor *s = term->using_alt ? &term->saved_alt : &term->saved_main;
    term->cur_x = clamp(0, s->x, term->cols - 1);
    term->cur_y = clamp(0, s->y, term->rows - 1);
    term->cur_fg = s->fg;
    term->cur_bg = s->bg;
    term->cur_attr = s->attr;
    term->pending_wrap = s->pending_wrap;
    term->mode_origin = s->origin_mode;
    term->gl = s->gl;
    term->charset[0] = s->charset[0];
    term->charset[1] = s->charset[1];
}

function void
term_erase_display(Term *term, i32 mode){
    Term_Cell **rows = term_rows(term);
    if (mode == 0){
        term_clear_row_range(term, rows[term->cur_y], term->cur_x, term->cols);
        for (i32 r = term->cur_y + 1; r < term->rows; r += 1){
            term_clear_row_range(term, rows[r], 0, term->cols);
        }
    }
    else if (mode == 1){
        for (i32 r = 0; r < term->cur_y; r += 1){
            term_clear_row_range(term, rows[r], 0, term->cols);
        }
        term_clear_row_range(term, rows[term->cur_y], 0, term->cur_x + 1);
    }
    else if (mode == 2){
        for (i32 r = 0; r < term->rows; r += 1){
            term_clear_row_range(term, rows[r], 0, term->cols);
        }
    }
    else if (mode == 3){
        for (i32 i = 0; i < term->sb_count; i += 1){
            free(term->sb_lines[(term->sb_start + i) % term->sb_max]);
        }
        term->sb_count = 0;
        term->sb_start = 0;
    }
}

function void
term_erase_line(Term *term, i32 mode){
    Term_Cell *row = term_rows(term)[term->cur_y];
    if (mode == 0){
        term_clear_row_range(term, row, term->cur_x, term->cols);
    }
    else if (mode == 1){
        term_clear_row_range(term, row, 0, term->cur_x + 1);
    }
    else if (mode == 2){
        term_clear_row_range(term, row, 0, term->cols);
    }
}

function void
term_clear_screen_plain(Term *term, Term_Screen *screen){
    for (i32 r = 0; r < term->rows; r += 1){
        Term_Cell blank = {};
        for (i32 c = 0; c < term->cols; c += 1){
            screen->rows[r][c] = blank;
        }
    }
}

function void
term_set_alt(Term *term, b32 on, b32 save_cursor, b32 clear){
    if ((on != 0) == (term->using_alt != 0)){
        return;
    }
    if (on){
        if (save_cursor){
            term_save_cursor(term);
        }
        term->using_alt = true;
        if (clear){
            term_clear_screen_plain(term, &term->alt_screen);
        }
    }
    else{
        term->using_alt = false;
        if (save_cursor){
            term_restore_cursor(term);
        }
    }
}

function void
term_set_mode(Term *term, i32 mode, b32 priv, b32 on){
    if (!priv){
        if (mode == 4){
            term->mode_insert = on;
        }
        else if (mode == 20){
            term->mode_newline = on;
        }
        return;
    }
    switch (mode){
        case 1: term->app_cursor_keys = on; break;
        case 6:
        {
            term->mode_origin = on;
            term_move_to(term, 0, term->mode_origin ? term->scroll_top : 0);
        }break;
        case 7: term->mode_wrap = on; break;
        case 25: term->cursor_visible = on; break;
        case 47: case 1047:
        {
            term_set_alt(term, on, false, true);
        }break;
        case 1048:
        {
            if (on){
                term_save_cursor(term);
            }
            else{
                term_restore_cursor(term);
            }
        }break;
        case 1049:
        {
            term_set_alt(term, on, true, true);
        }break;
        case 2004: term->bracketed_paste = on; break;
        case 1004: term->focus_events = on; break;
        case 2026: term->sync_output = on; break;
        case 1000: case 1002: case 1003:
        {
            if (on){
                term->mouse_mode = mode;
            }
            else if (term->mouse_mode == mode){
                term->mouse_mode = 0;
            }
            term->mouse_tracking = (term->mouse_mode != 0);
        }break;
        case 1005: case 1006: case 1015:
        {
            if (on){
                term->mouse_encoding = mode;
            }
            else if (term->mouse_encoding == mode){
                term->mouse_encoding = 0;
            }
        }break;
        default: break;
    }
}

function i32
term_mode_state(Term *term, i32 mode, b32 priv){
    // 0 not known, 1 set, 2 reset.
    if (!priv){
        if (mode == 4){ return(term->mode_insert ? 1 : 2); }
        if (mode == 20){ return(term->mode_newline ? 1 : 2); }
        return(0);
    }
    switch (mode){
        case 1: return(term->app_cursor_keys ? 1 : 2);
        case 6: return(term->mode_origin ? 1 : 2);
        case 7: return(term->mode_wrap ? 1 : 2);
        case 25: return(term->cursor_visible ? 1 : 2);
        case 47: case 1047: case 1049: return(term->using_alt ? 1 : 2);
        case 2004: return(term->bracketed_paste ? 1 : 2);
        case 1004: return(term->focus_events ? 1 : 2);
        case 2026: return(term->sync_output ? 1 : 2);
        case 1000: case 1002: case 1003: return(term->mouse_mode == mode ? 1 : 2);
        case 1005: case 1006: case 1015: return(term->mouse_encoding == mode ? 1 : 2);
    }
    return(0);
}

function u32
term_palette_color(i32 n){
    return(TERM_COLOR_INDEX(clamp(0, n, 255)));
}

function void
term_sgr(Term *term){
    if (term->param_count == 0){
        term->param_count = 1;
        term->params[0] = 0;
    }
    for (i32 i = 0; i < term->param_count; i += 1){
        i32 p = term->params[i];
        switch (p){
            case 0:
            {
                term->cur_fg = 0;
                term->cur_bg = 0;
                term->cur_attr = 0;
            }break;
            case 1: term->cur_attr |= TermAttr_Bold; break;
            case 2: term->cur_attr |= TermAttr_Dim; break;
            case 3: term->cur_attr |= TermAttr_Italic; break;
            case 4: term->cur_attr |= TermAttr_Underline; break;
            case 5: case 6: term->cur_attr |= TermAttr_Blink; break;
            case 7: term->cur_attr |= TermAttr_Inverse; break;
            case 8: term->cur_attr |= TermAttr_Hidden; break;
            case 9: term->cur_attr |= TermAttr_Strike; break;
            case 21: term->cur_attr |= TermAttr_Underline; break;
            case 22: term->cur_attr &= ~(TermAttr_Bold | TermAttr_Dim); break;
            case 23: term->cur_attr &= ~TermAttr_Italic; break;
            case 24: term->cur_attr &= ~TermAttr_Underline; break;
            case 25: term->cur_attr &= ~TermAttr_Blink; break;
            case 27: term->cur_attr &= ~TermAttr_Inverse; break;
            case 28: term->cur_attr &= ~TermAttr_Hidden; break;
            case 29: term->cur_attr &= ~TermAttr_Strike; break;
            case 39: term->cur_fg = 0; break;
            case 49: term->cur_bg = 0; break;
            case 38: case 48:
            {
                u32 *target = (p == 38) ? &term->cur_fg : &term->cur_bg;
                b32 colon = (i + 1 < term->param_count) && term->param_colon[i + 1];
                i32 left = term->param_count - i - 1;
                if (left >= 2 && term->params[i + 1] == 5){
                    *target = term_palette_color(term->params[i + 2]);
                    i += 2;
                }
                else if (left >= 4 && term->params[i + 1] == 2){
                    i32 at = i + 2;
                    // 38:2:<colorspace>:r:g:b has one more field than 38;2;r;g;b.
                    if (colon && left >= 5){
                        at += 1;
                    }
                    if (at + 2 <= term->param_count - 1){
                        *target = TERM_COLOR_RGB(clamp(0, term->params[at], 255),
                                                 clamp(0, term->params[at + 1], 255),
                                                 clamp(0, term->params[at + 2], 255));
                        i = at + 2;
                    }
                    else{
                        i = term->param_count;
                    }
                }
                else{
                    i = term->param_count;
                }
            }break;
            default:
            {
                if (p >= 30 && p <= 37){
                    term->cur_fg = TERM_COLOR_INDEX(p - 30);
                }
                else if (p >= 40 && p <= 47){
                    term->cur_bg = TERM_COLOR_INDEX(p - 40);
                }
                else if (p >= 90 && p <= 97){
                    term->cur_fg = TERM_COLOR_INDEX(p - 90 + 8);
                }
                else if (p >= 100 && p <= 107){
                    term->cur_bg = TERM_COLOR_INDEX(p - 100 + 8);
                }
            }break;
        }
    }
}

function i32
term_param(Term *term, i32 index, i32 default_value){
    if (index < term->param_count && term->params[index] > 0){
        return(term->params[index]);
    }
    return(default_value);
}

function void
term_csi(Term *term, u8 final){
    i32 n = term_param(term, 0, 1);
    b32 priv = (term->private_marker == '?');
    Term_Cell **rows = term_rows(term);
    Term_Cell *row = rows[term->cur_y];

    if (term->inter_count > 0){
        u8 inter = term->inter[0];
        if (inter == '$' && final == 'p' && priv){
            // DECRQM
            i32 mode = (term->param_count > 0) ? term->params[0] : 0;
            term_replyf(term, "\x1b[?%d;%d$y", mode, term_mode_state(term, mode, true));
        }
        else if (inter == '$' && final == 'p'){
            i32 mode = (term->param_count > 0) ? term->params[0] : 0;
            term_replyf(term, "\x1b[%d;%d$y", mode, term_mode_state(term, mode, false));
        }
        // DECSCUSR (cursor shape, ' q') and the rest are ignored.
        return;
    }
    if (term->private_marker == '>' || term->private_marker == '=' || term->private_marker == '<'){
        if (final == 'c' && term->private_marker == '>'){
            term_reply(term, "\x1b[>0;0;0c");
        }
        else if (final == 'c' && term->private_marker == '='){
            // DA3 has no answer here.
        }
        return;
    }

    switch (final){
        case '@':
        {
            n = Min(n, term->cols - term->cur_x);
            for (i32 i = term->cols - 1; i >= term->cur_x + n; i -= 1){
                row[i] = row[i - n];
            }
            term_clear_row_range(term, row, term->cur_x, term->cur_x + n);
            term_fix_row(term, row, term->cols);
            term->pending_wrap = false;
        }break;
        case 'A': term_move_to(term, term->cur_x, Max(term->cur_y - n, (term->cur_y >= term->scroll_top) ? term->scroll_top : 0)); break;
        case 'B': term_move_to(term, term->cur_x, Min(term->cur_y + n, (term->cur_y <= term->scroll_bot) ? term->scroll_bot : term->rows - 1)); break;
        case 'C': case 'a': term_move_to(term, term->cur_x + n, term->cur_y); break;
        case 'D': term_move_to(term, term->cur_x - n, term->cur_y); break;
        case 'E': term_move_to(term, 0, Min(term->cur_y + n, (term->cur_y <= term->scroll_bot) ? term->scroll_bot : term->rows - 1)); break;
        case 'F': term_move_to(term, 0, Max(term->cur_y - n, (term->cur_y >= term->scroll_top) ? term->scroll_top : 0)); break;
        case 'G': case '`': term_move_to(term, n - 1, term->cur_y); break;
        case 'H': case 'f':
        {
            term_move_row(term, term_param(term, 0, 1) - 1);
            term->cur_x = clamp(0, term_param(term, 1, 1) - 1, term->cols - 1);
        }break;
        case 'I':
        {
            for (i32 k = 0; k < n; k += 1){
                i32 x = term->cur_x + 1;
                while (x < term->cols - 1 && !term->tabs[x]){
                    x += 1;
                }
                term->cur_x = Min(x, term->cols - 1);
            }
            term->pending_wrap = false;
        }break;
        case 'Z':
        {
            for (i32 k = 0; k < n; k += 1){
                i32 x = term->cur_x - 1;
                while (x > 0 && !term->tabs[x]){
                    x -= 1;
                }
                term->cur_x = Max(x, 0);
            }
            term->pending_wrap = false;
        }break;
        case 'J': term_erase_display(term, (term->param_count > 0) ? term->params[0] : 0); break;
        case 'K': term_erase_line(term, (term->param_count > 0) ? term->params[0] : 0); break;
        case 'L':
        {
            if (term->cur_y >= term->scroll_top && term->cur_y <= term->scroll_bot){
                term_scroll_down(term, term->cur_y, term->scroll_bot, n);
                term->cur_x = 0;
                term->pending_wrap = false;
            }
        }break;
        case 'M':
        {
            if (term->cur_y >= term->scroll_top && term->cur_y <= term->scroll_bot){
                // Lines deleted inside the region do not go to the scrollback.
                term_scroll_up(term, term->cur_y, term->scroll_bot, n, false);
                term->cur_x = 0;
                term->pending_wrap = false;
            }
        }break;
        case 'P':
        {
            n = Min(n, term->cols - term->cur_x);
            for (i32 i = term->cur_x; i + n < term->cols; i += 1){
                row[i] = row[i + n];
            }
            term_clear_row_range(term, row, term->cols - n, term->cols);
            term_fix_row(term, row, term->cols);
            term->pending_wrap = false;
        }break;
        case 'S': term_scroll_up(term, term->scroll_top, term->scroll_bot, n, true); break;
        case 'T': term_scroll_down(term, term->scroll_top, term->scroll_bot, n); break;
        case 'X':
        {
            n = Min(n, term->cols - term->cur_x);
            term_clear_row_range(term, row, term->cur_x, term->cur_x + n);
        }break;
        case 'b':
        {
            if (term->last_printed != 0){
                n = Min(n, 65536);
                for (i32 k = 0; k < n; k += 1){
                    term_put(term, term->last_printed);
                }
            }
        }break;
        case 'c':
        {
            if (term->private_marker == 0 && (term->param_count == 0 || term->params[0] == 0)){
                term_reply(term, "\x1b[?62;c");
            }
        }break;
        case 'd': term_move_row(term, n - 1); break;
        case 'e': term_move_to(term, term->cur_x, term->cur_y + n); break;
        case 'g':
        {
            i32 mode = (term->param_count > 0) ? term->params[0] : 0;
            if (mode == 0){
                term->tabs[term->cur_x] = false;
            }
            else if (mode == 3){
                for (i32 i = 0; i < term->cols; i += 1){
                    term->tabs[i] = false;
                }
            }
        }break;
        case 'h': case 'l':
        {
            for (i32 i = 0; i < Max(term->param_count, 1); i += 1){
                term_set_mode(term, term->params[i], priv, final == 'h');
            }
        }break;
        case 'm': term_sgr(term); break;
        case 'n':
        {
            i32 what = (term->param_count > 0) ? term->params[0] : 0;
            if (what == 5){
                term_reply(term, "\x1b[0n");
            }
            else if (what == 6){
                i32 y = term->cur_y + 1;
                if (term->mode_origin){
                    y = term->cur_y - term->scroll_top + 1;
                }
                if (priv){
                    term_replyf(term, "\x1b[?%d;%dR", y, term->cur_x + 1);
                }
                else{
                    term_replyf(term, "\x1b[%d;%dR", y, term->cur_x + 1);
                }
            }
        }break;
        case 'r':
        {
            i32 top = term_param(term, 0, 1) - 1;
            i32 bot = term_param(term, 1, term->rows) - 1;
            top = clamp(0, top, term->rows - 1);
            bot = clamp(0, bot, term->rows - 1);
            if (top < bot){
                term->scroll_top = top;
                term->scroll_bot = bot;
                term_move_to(term, 0, term->mode_origin ? top : 0);
            }
        }break;
        case 's': term_save_cursor(term); break;
        case 'u': term_restore_cursor(term); break;
        default: break;
    }
}

function void
term_osc(Term *term){
    term->string_buf[term->string_size] = 0;
    char *s = term->string_buf;
    i32 code = 0;
    while (*s >= '0' && *s <= '9'){
        code = code*10 + (*s - '0');
        s += 1;
    }
    if (*s == ';'){
        s += 1;
    }
    if (code == 0 || code == 2){
        i32 n = 0;
        for (; *s != 0 && n < TERM_TITLE_MAX - 1; s += 1){
            u8 c = (u8)*s;
            if (c >= 0x20 && c != 0x7F){
                term->title[n++] = (char)c;
            }
        }
        term->title[n] = 0;
    }
}

function void
term_esc(Term *term, u8 c){
    if (term->inter_count > 0){
        u8 inter = term->inter[0];
        if (inter == '(' || inter == ')'){
            u8 set = (c == '0') ? '0' : 'B';
            term->charset[inter == '(' ? 0 : 1] = set;
        }
        else if (inter == '#' && c == '8'){
            // DECALN
            Term_Cell **rows = term_rows(term);
            for (i32 r = 0; r < term->rows; r += 1){
                for (i32 x = 0; x < term->cols; x += 1){
                    Term_Cell cell = {};
                    cell.ch = 'E';
                    rows[r][x] = cell;
                }
            }
            term_move_to(term, 0, 0);
        }
        return;
    }
    switch (c){
        case '7': term_save_cursor(term); break;
        case '8': term_restore_cursor(term); break;
        case 'D': term_index(term); break;
        case 'E':
        {
            term->cur_x = 0;
            term->pending_wrap = false;
            term_index(term);
        }break;
        case 'M': term_reverse_index(term); break;
        case 'H': term->tabs[term->cur_x] = true; break;
        case '=': term->app_keypad = true; break;
        case '>': term->app_keypad = false; break;
        case 'Z': term_reply(term, "\x1b[?62;c"); break;
        case 'c':
        {
            term_set_alt(term, false, false, false);
            term->cur_bg = 0;
            term_reset_modes(term);
            term_move_to(term, 0, 0);
            term_clear_screen_plain(term, &term->main_screen);
            term_clear_screen_plain(term, &term->alt_screen);
        }break;
        default: break;
    }
}

function void
term_control(Term *term, u8 c){
    switch (c){
        case 0x08:
        {
            if (term->cur_x > 0){
                term->cur_x -= 1;
            }
            term->pending_wrap = false;
        }break;
        case 0x09:
        {
            i32 x = term->cur_x + 1;
            while (x < term->cols - 1 && !term->tabs[x]){
                x += 1;
            }
            term->cur_x = Min(x, term->cols - 1);
            term->pending_wrap = false;
        }break;
        case 0x0A: case 0x0B: case 0x0C:
        {
            term_index(term);
            if (term->mode_newline){
                term->cur_x = 0;
            }
            term->pending_wrap = false;
        }break;
        case 0x0D:
        {
            term->cur_x = 0;
            term->pending_wrap = false;
        }break;
        case 0x0E: term->gl = 1; break;
        case 0x0F: term->gl = 0; break;
        default: break;
    }
}

function void
term_start_sequence(Term *term){
    term->param_count = 0;
    term->param_seen = false;
    term->inter_count = 0;
    term->private_marker = 0;
    block_zero_array(term->params);
    block_zero_array(term->param_colon);
}

function void term_byte(Term *term, u8 c);

function void
term_byte(Term *term, u8 c){
    switch (term->state){
        case TermParse_Ground:
        {
            if (term->utf8_left > 0){
                if ((c & 0xC0) == 0x80){
                    term->utf8_code = (term->utf8_code << 6) | (c & 0x3F);
                    term->utf8_left -= 1;
                    if (term->utf8_left == 0){
                        u32 code = term->utf8_code;
                        if (code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)){
                            code = 0xFFFD;
                        }
                        term_put(term, code);
                    }
                    return;
                }
                // A broken sequence. Show the replacement character, then read c again.
                term->utf8_left = 0;
                term_put(term, 0xFFFD);
            }
            if (c < 0x20){
                if (c == 0x1B){
                    term->state = TermParse_Escape;
                    term_start_sequence(term);
                }
                else{
                    term_control(term, c);
                }
            }
            else if (c < 0x7F){
                term_put(term, c);
            }
            else if (c == 0x7F){
            }
            else if (c >= 0xC2 && c <= 0xDF){
                term->utf8_code = c & 0x1F;
                term->utf8_left = 1;
            }
            else if (c >= 0xE0 && c <= 0xEF){
                term->utf8_code = c & 0x0F;
                term->utf8_left = 2;
            }
            else if (c >= 0xF0 && c <= 0xF4){
                term->utf8_code = c & 0x07;
                term->utf8_left = 3;
            }
            else{
                term_put(term, 0xFFFD);
            }
        }break;

        case TermParse_Escape:
        case TermParse_EscapeIntermediate:
        {
            if (c == 0x1B){
                term_start_sequence(term);
                term->state = TermParse_Escape;
            }
            else if (c == 0x18 || c == 0x1A){
                term->state = TermParse_Ground;
            }
            else if (c < 0x20){
                term_control(term, c);
            }
            else if (c >= 0x20 && c <= 0x2F){
                if (term->inter_count < 4){
                    term->inter[term->inter_count++] = c;
                }
                term->state = TermParse_EscapeIntermediate;
            }
            else if (term->state == TermParse_Escape && c == '['){
                term->state = TermParse_Csi;
            }
            else if (term->state == TermParse_Escape &&
                     (c == ']' || c == 'P' || c == 'X' || c == '^' || c == '_')){
                term->string_kind = c;
                term->string_size = 0;
                term->state = TermParse_String;
            }
            else{
                term_esc(term, c);
                term->state = TermParse_Ground;
            }
        }break;

        case TermParse_Csi:
        {
            if (c == 0x1B){
                term_start_sequence(term);
                term->state = TermParse_Escape;
            }
            else if (c == 0x18 || c == 0x1A){
                term->state = TermParse_Ground;
            }
            else if (c < 0x20){
                term_control(term, c);
            }
            else if (c >= '0' && c <= '9'){
                if (term->inter_count == 0){
                    term->param_seen = true;
                    if (term->param_count < TERM_MAX_PARAMS){
                        i32 *p = &term->params[term->param_count];
                        if (*p < 100000){
                            *p = *p*10 + (c - '0');
                        }
                    }
                }
            }
            else if (c == ';' || c == ':'){
                if (term->inter_count == 0 && term->param_count < TERM_MAX_PARAMS){
                    term->param_count += 1;
                    if (term->param_count < TERM_MAX_PARAMS){
                        term->param_colon[term->param_count] = (c == ':');
                    }
                    term->param_seen = false;
                }
            }
            else if (c >= '<' && c <= '?'){
                if (!term->param_seen && term->param_count == 0 && term->private_marker == 0){
                    term->private_marker = c;
                }
            }
            else if (c >= 0x20 && c <= 0x2F){
                if (term->inter_count < 4){
                    term->inter[term->inter_count++] = c;
                }
            }
            else if (c >= 0x40 && c <= 0x7E){
                if ((term->param_seen || term->param_count > 0) && term->param_count < TERM_MAX_PARAMS){
                    term->param_count += 1;
                }
                term_csi(term, c);
                term->state = TermParse_Ground;
            }
            else{
                term->state = TermParse_Ground;
            }
        }break;

        case TermParse_String:
        {
            if (c == 0x07){
                if (term->string_kind == ']'){
                    term_osc(term);
                }
                term->state = TermParse_Ground;
            }
            else if (c == 0x1B){
                term->state = TermParse_StringEscape;
            }
            else if (c == 0x18 || c == 0x1A){
                term->state = TermParse_Ground;
            }
            else if (term->string_size < TERM_STRING_MAX - 1){
                term->string_buf[term->string_size++] = (char)c;
            }
        }break;

        case TermParse_StringEscape:
        {
            if (c == '\\'){
                if (term->string_kind == ']'){
                    term_osc(term);
                }
                term->state = TermParse_Ground;
            }
            else{
                // ESC and a new sequence. The string ends.
                term->state = TermParse_Escape;
                term_start_sequence(term);
                term_byte(term, c);
            }
        }break;
    }
}

void
term_feed(Term *term, u8 *data, u64 size){
    for (u64 i = 0; i < size; i += 1){
        term_byte(term, data[i]);
    }
    if (size > 0){
        term->generation += 1;
    }
}

////////////////////////////////

////////////////////////////////
// Reflow

struct Term_Out_Rows{
    Term_Cell **rows;
    i32 count;
    i32 cap;
};

function Term_Cell*
term_out_row(Term *term, Term_Out_Rows *out, i32 cols){
    if (out->count == out->cap){
        out->cap = Max(16, out->cap*2);
        out->rows = (Term_Cell**)realloc(out->rows, (size_t)out->cap*sizeof(Term_Cell*));
    }
    Term_Cell *row = term_alloc_row(term, cols);
    out->rows[out->count++] = row;
    return(row);
}

function b32
term_cell_is_blank(Term_Cell *cell){
    return(cell->ch == 0 && cell->bg == 0 && (cell->attr & ~TermAttr_Wrapped) == 0);
}

// Lays the main screen and its scrollback out again at a new width. A line is the rows that an
// automatic wrap joined (TermAttr_Wrapped on the last cell of each but the last). The cursor stays
// on the same character. Rows below the cursor that hold nothing are not part of it.
// (*cx, *cy) is the cursor of the main screen, and it is changed.
function void
term_reflow_main(Term *term, i32 old_cols, i32 old_rows, i32 cols, i32 rows, i32 *cx, i32 *cy, b32 pending_wrap, b32 *new_pending){
    Term_Cell **screen = term->main_screen.rows;
    // The last row of the screen that has something in it, or the cursor.
    i32 last = *cy;
    for (i32 r = old_rows - 1; r > last; r -= 1){
        b32 empty = true;
        for (i32 c = 0; c < old_cols; c += 1){
            if (!term_cell_is_blank(&screen[r][c])){
                empty = false;
                break;
            }
        }
        if (!empty){
            last = r;
            break;
        }
    }
    i32 src_count = term->sb_count + last + 1;
    i32 cursor_src = term->sb_count + *cy;
    i32 cursor_col = *cx + (pending_wrap ? 1 : 0);

    *new_pending = false;
    Term_Out_Rows out = {};
    i32 out_cursor_row = 0;
    i32 out_cursor_col = 0;
    Term_Cell *line = 0;
    i32 line_cap = 0;
    i32 i = 0;
    while (i < src_count){
        // One line: gather the rows that belong together.
        i32 len = 0;
        i32 cursor_off = -1;
        for (;; i += 1){
            Term_Cell *cells;
            i32 width;
            if (i < term->sb_count){
                i32 slot = (term->sb_start + i) % term->sb_max;
                cells = term->sb_lines[slot];
                width = term->sb_widths[slot];
            }
            else{
                cells = screen[i - term->sb_count];
                width = old_cols;
            }
            b32 wrapped = (i + 1 < src_count) && (width > 0) && ((cells[width - 1].attr & TermAttr_Wrapped) != 0);
            i32 take = width;
            if (wrapped){
                // A pad that a wide character left at the end of the row is not text.
                if (cells[width - 1].ch == 0 && (cells[width - 1].attr & TermAttr_WideTail) == 0){
                    take = width - 1;
                }
            }
            else{
                while (take > 0 && term_cell_is_blank(&cells[take - 1])){
                    take -= 1;
                }
            }
            if (i == cursor_src){
                cursor_off = len + cursor_col;
            }
            i32 need = len + Max(take, cursor_col) + 2;
            if (need > line_cap){
                line_cap = Max(line_cap*2, need + 64);
                line = (Term_Cell*)realloc(line, (size_t)line_cap*sizeof(Term_Cell));
            }
            for (i32 k = 0; k < take; k += 1){
                line[len + k] = cells[k];
                line[len + k].attr &= (u16)~TermAttr_Wrapped;
            }
            if (i == cursor_src && cursor_col > take){
                // The cursor is past the text: the cells between are blank.
                Term_Cell blank = {};
                for (i32 k = take; k < cursor_col; k += 1){
                    line[len + k] = blank;
                }
                take = cursor_col;
            }
            len += take;
            if (!wrapped){
                i += 1;
                break;
            }
        }
        // The cursor is just after the text of its line: it has no cell. It stays after the last
        // character, and at the end of a full row that is the pending wrap.
        b32 cursor_after = (cursor_off >= 0 && cursor_off >= len);
        // Lay it out in rows of the new width.
        Term_Cell *row = term_out_row(term, &out, cols);
        i32 x = 0;
        for (i32 k = 0; k < len; k += 1){
            Term_Cell cell = line[k];
            if ((cell.attr & TermAttr_WideTail) != 0){
                continue; // the head placed it
            }
            b32 wide = (k + 1 < len) && (line[k + 1].attr & TermAttr_WideTail) != 0 && term_char_width(cell.ch) == 2;
            if (wide && cols < 2){
                wide = false;
                cell.ch = 0xFFFD;
            }
            i32 w = wide ? 2 : 1;
            if (x + w > cols){
                // The row is full, or a wide character does not fit in the last column.
                row[cols - 1].attr |= TermAttr_Wrapped;
                row = term_out_row(term, &out, cols);
                x = 0;
            }
            if (k == cursor_off){
                out_cursor_row = out.count - 1;
                out_cursor_col = x;
            }
            row[x] = cell;
            if (wide){
                row[x + 1] = line[k + 1];
            }
            x += w;
        }
        if (cursor_after){
            out_cursor_row = out.count - 1;
            out_cursor_col = x;
            if (x >= cols){
                out_cursor_col = cols - 1;
                *new_pending = true;
            }
        }
    }
    free(line);
    if (out.count == 0){
        term_out_row(term, &out, cols);
    }

    // The screen shows the last rows. The cursor stays on it.
    i32 top = Max(0, out.count - rows);
    if (out_cursor_row < top){
        top = out_cursor_row;
    }
    // What was in the scrollback and on the screen goes.
    for (i32 k = 0; k < term->sb_count; k += 1){
        free(term->sb_lines[(term->sb_start + k) % term->sb_max]);
    }
    for (i32 r = 0; r < old_rows; r += 1){
        free(screen[r]);
    }
    free(screen);
    i32 old_sb_count = term->sb_count;
    term->sb_start = 0;
    term->sb_count = 0;
    i32 keep_from = 0;
    if (term->sb_max > 0){
        keep_from = Max(0, top - term->sb_max);
    }
    else{
        keep_from = top;
    }
    for (i32 r = 0; r < keep_from; r += 1){
        free(out.rows[r]);
    }
    for (i32 r = keep_from; r < top; r += 1){
        term->sb_lines[term->sb_count] = out.rows[r];
        term->sb_widths[term->sb_count] = cols;
        term->sb_count += 1;
    }
    term->sb_pushed += term->sb_count - old_sb_count;
    Term_Cell **new_rows = (Term_Cell**)calloc((size_t)rows, sizeof(Term_Cell*));
    for (i32 r = 0; r < rows; r += 1){
        i32 index = top + r;
        if (index < out.count){
            new_rows[r] = out.rows[index];
        }
        else{
            new_rows[r] = term_alloc_row(term, cols);
        }
    }
    for (i32 r = top + rows; r < out.count; r += 1){
        free(out.rows[r]); // below the screen: only if the cursor was above them
    }
    free(out.rows);
    term->main_screen.rows = new_rows;
    *cy = out_cursor_row - top;
    *cx = out_cursor_col;
}

function void
term_resize_screen(Term *term, Term_Screen *screen, i32 old_cols, i32 old_rows, i32 cols, i32 rows){
    Term_Cell **new_rows = (Term_Cell**)calloc((size_t)rows, sizeof(Term_Cell*));
    for (i32 r = 0; r < rows; r += 1){
        if (r < old_rows){
            Term_Cell *old_row = screen->rows[r];
            if (cols != old_cols){
                Term_Cell *row = term_alloc_row(term, cols);
                i32 keep = Min(cols, old_cols);
                memcpy(row, old_row, (size_t)keep*sizeof(Term_Cell));
                // Cut a wide character in two at the new edge.
                if (keep > 0 && keep < old_cols && (old_row[keep].attr & TermAttr_WideTail) != 0){
                    Term_Cell blank = {};
                    row[keep - 1] = blank;
                }
                free(old_row);
                new_rows[r] = row;
            }
            else{
                new_rows[r] = old_row;
            }
        }
        else{
            new_rows[r] = term_alloc_row(term, cols);
        }
    }
    for (i32 r = rows; r < old_rows; r += 1){
        free(screen->rows[r]);
    }
    free(screen->rows);
    screen->rows = new_rows;
}

void
term_resize(Term *term, i32 cols, i32 rows){
    cols = Max(cols, 1);
    rows = Max(rows, 1);
    if (cols == term->cols && rows == term->rows){
        return;
    }
    i32 old_cols = term->cols;
    i32 old_rows = term->rows;

    // A new width lays the main screen and its scrollback out again. When the alternate screen is
    // shown, the cursor of the main screen is the saved one.
    b32 reflowed = false;
    b32 reflow_pending = false;
    if (cols != old_cols){
        i32 *main_x = term->using_alt ? &term->saved_main.x : &term->cur_x;
        i32 *main_y = term->using_alt ? &term->saved_main.y : &term->cur_y;
        b32 pending = term->using_alt ? term->saved_main.pending_wrap : term->pending_wrap;
        b32 new_pending = false;
        term_reflow_main(term, old_cols, old_rows, cols, rows, main_x, main_y, pending, &new_pending);
        if (term->using_alt){
            term->saved_main.pending_wrap = new_pending;
        }
        else{
            reflow_pending = new_pending;
        }
        reflowed = true;
    }
    // The main screen keeps its cursor visible by scrolling the top lines out.
    if (!reflowed && rows < old_rows){
        i32 *main_y = term->using_alt ? &term->saved_main.y : &term->cur_y;
        Term_Cell **mrows = term->main_screen.rows;
        while (*main_y >= rows){
            Term_Cell *line = mrows[0];
            for (i32 r = 0; r + 1 < old_rows; r += 1){
                mrows[r] = mrows[r + 1];
            }
            mrows[old_rows - 1] = term_alloc_row(term, old_cols);
            term_sb_push(term, line, old_cols);
            *main_y -= 1;
        }
    }
    
    if (!reflowed){
        term_resize_screen(term, &term->main_screen, old_cols, old_rows, cols, rows);
    }
    term_resize_screen(term, &term->alt_screen, old_cols, old_rows, cols, rows);

    b8 *tabs = (b8*)calloc((size_t)cols, 1);
    for (i32 i = 0; i < cols; i += 1){
        tabs[i] = (i < old_cols) ? term->tabs[i] : (i % 8 == 0);
    }
    free(term->tabs);
    term->tabs = tabs;

    term->cols = cols;
    term->rows = rows;
    term->scroll_top = 0;
    term->scroll_bot = rows - 1;
    term->cur_x = clamp(0, term->cur_x, cols - 1);
    term->cur_y = clamp(0, term->cur_y, rows - 1);
    term->pending_wrap = reflow_pending && term->mode_wrap;
    term->saved_main.x = clamp(0, term->saved_main.x, cols - 1);
    term->saved_main.y = clamp(0, term->saved_main.y, rows - 1);
    term->saved_alt.x = clamp(0, term->saved_alt.x, cols - 1);
    term->saved_alt.y = clamp(0, term->saved_alt.y, rows - 1);
    term->generation += 1;
}

i32
term_scrollback_count(Term *term){
    return(term->using_alt ? 0 : term->sb_count);
}

Term_Cell*
term_view_line(Term *term, i32 r, i32 offset, i32 *width_out){
    offset = clamp(0, offset, term_scrollback_count(term));
    i32 index = term_scrollback_count(term) - offset + r;
    if (index < term_scrollback_count(term)){
        i32 slot = (term->sb_start + index) % term->sb_max;
        *width_out = term->sb_widths[slot];
        return(term->sb_lines[slot]);
    }
    index -= term_scrollback_count(term);
    r = clamp(0, index, term->rows - 1);
    *width_out = term->cols;
    return(term_rows(term)[r]);
}

i64
term_line_id(Term *term, i32 r, i32 offset){
    if (term->using_alt){
        return(r);
    }
    offset = clamp(0, offset, term->sb_count);
    return(term->sb_pushed - offset + r);
}

Term_Cell*
term_line_by_id(Term *term, i64 id, i32 *width_out){
    if (term->using_alt){
        if (id < 0 || id >= term->rows){
            return(0);
        }
        *width_out = term->cols;
        return(term_rows(term)[id]);
    }
    i64 oldest = term->sb_pushed - term->sb_count;
    if (id < oldest || id >= term->sb_pushed + term->rows){
        return(0);
    }
    if (id < term->sb_pushed){
        i32 slot = (term->sb_start + (i32)(id - oldest)) % term->sb_max;
        *width_out = term->sb_widths[slot];
        return(term->sb_lines[slot]);
    }
    *width_out = term->cols;
    return(term_rows(term)[id - term->sb_pushed]);
}

////////////////////////////////

function u32
term_utf8_encode(u32 code, u8 *out){
    if (code < 0x80){
        out[0] = (u8)code;
        return(1);
    }
    if (code < 0x800){
        out[0] = (u8)(0xC0 | (code >> 6));
        out[1] = (u8)(0x80 | (code & 0x3F));
        return(2);
    }
    if (code < 0x10000){
        out[0] = (u8)(0xE0 | (code >> 12));
        out[1] = (u8)(0x80 | ((code >> 6) & 0x3F));
        out[2] = (u8)(0x80 | (code & 0x3F));
        return(3);
    }
    out[0] = (u8)(0xF0 | (code >> 18));
    out[1] = (u8)(0x80 | ((code >> 12) & 0x3F));
    out[2] = (u8)(0x80 | ((code >> 6) & 0x3F));
    out[3] = (u8)(0x80 | (code & 0x3F));
    return(4);
}

b32
term_row_wrapped(Term_Cell *cells, i32 width){
    return(width > 0 && (cells[width - 1].attr & TermAttr_Wrapped) != 0);
}

u32
term_line_to_utf8_part(Term_Cell *cells, i32 width, u8 *out, u32 max, b32 keep_all){
    i32 last = -1;
    if (keep_all){
        // The row goes on in the next one: the spaces at its end are text. A pad that a wide
        // character left in the last column is not.
        last = width - 1;
        if (last >= 0 && cells[last].ch == 0 && (cells[last].attr & TermAttr_WideTail) == 0 && (cells[last].attr & TermAttr_Wrapped) != 0){
            last -= 1;
        }
    }
    else{
        for (i32 i = 0; i < width; i += 1){
            if ((cells[i].ch != 0 && cells[i].ch != ' ') || (cells[i].attr & TermAttr_WideTail) != 0){
                last = i;
            }
        }
    }
    u32 n = 0;
    for (i32 i = 0; i <= last; i += 1){
        if ((cells[i].attr & TermAttr_WideTail) != 0){
            continue;
        }
        u32 ch = (cells[i].ch == 0) ? ' ' : cells[i].ch;
        if (n + 4 > max){
            break;
        }
        n += term_utf8_encode(ch, out + n);
    }
    return(n);
}

u32
term_line_to_utf8(Term_Cell *cells, i32 width, u8 *out, u32 max){
    return(term_line_to_utf8_part(cells, width, out, max, false));
}

u32
term_select_text(Term *term, i64 id0, i32 col0, i64 id1, i32 col1, u8 *out, u32 max){
    if (id1 < id0 || (id1 == id0 && col1 < col0)){
        i64 ti = id0; id0 = id1; id1 = ti;
        i32 tc = col0; col0 = col1; col1 = tc;
    }
    u32 n = 0;
    for (i64 id = id0; id <= id1; id += 1){
        i32 width = 0;
        b32 joined = false;
        Term_Cell *cells = term_line_by_id(term, id, &width);
        i32 first = (id == id0) ? col0 : 0;
        i32 last = (id == id1) ? col1 : width - 1;
        if (cells != 0 && width > 0){
            first = clamp(0, first, width - 1);
            last = clamp(0, last, width - 1);
            // Take the whole of a wide character.
            if (first > 0 && (cells[first].attr & TermAttr_WideTail) != 0){
                first -= 1;
            }
            if (last + 1 < width && (cells[last + 1].attr & TermAttr_WideTail) != 0){
                last += 1;
            }
            // A line that was wrapped goes on in the next row: no line break there.
            if (id < id1 && last == width - 1 && term_row_wrapped(cells, width)){
                joined = true;
            }
            if (first <= last && n + 4 < max){
                n += term_line_to_utf8_part(cells + first, last - first + 1, out + n, max - n - 1, joined);
            }
        }
        if (id < id1 && !joined && n + 1 < max){
            out[n] = '\n';
            n += 1;
        }
    }
    return(n);
}

function b32
term_is_word_cell(Term_Cell *cell){
    u32 ch = cell->ch;
    if (ch == 0 || ch == ' '){
        return(false);
    }
    if (ch < 0x80){
        return((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') ||
               ch == '_' || ch == '-' || ch == '.' || ch == '/' || ch == '~');
    }
    return(true);
}

void
term_word_range(Term_Cell *cells, i32 width, i32 col, i32 *first, i32 *last){
    col = clamp(0, col, width - 1);
    b32 word = term_is_word_cell(&cells[col]);
    b32 blank = (cells[col].ch == 0 || cells[col].ch == ' ');
    i32 a = col;
    i32 b = col;
    for (;;){
        if (a == 0){
            break;
        }
        Term_Cell *cell = &cells[a - 1];
        b32 same = (cell->attr & TermAttr_WideTail) != 0 || (word ? term_is_word_cell(cell) : (blank ? (cell->ch == 0 || cell->ch == ' ') : (!term_is_word_cell(cell) && cell->ch != 0 && cell->ch != ' ')));
        if (!same){
            break;
        }
        a -= 1;
    }
    for (;;){
        if (b + 1 >= width){
            break;
        }
        Term_Cell *cell = &cells[b + 1];
        b32 same = (cell->attr & TermAttr_WideTail) != 0 || (word ? term_is_word_cell(cell) : (blank ? (cell->ch == 0 || cell->ch == ' ') : (!term_is_word_cell(cell) && cell->ch != 0 && cell->ch != ' ')));
        if (!same){
            break;
        }
        b += 1;
    }
    *first = a;
    *last = b;
}

////////////////////////////////

u32
term_encode_mouse(Term *term, i32 kind, i32 button, u32 mods, i32 x, i32 y, u8 *out, u32 max){
    if (term->mouse_mode == 0 || max < 32){
        return(0);
    }
    if (kind == TermMouse_Motion){
        if (term->mouse_mode == 1000){
            return(0);
        }
        if (term->mouse_mode == 1002 && button < 0){
            return(0);
        }
    }
    i32 code = 0;
    switch (kind){
        case TermMouse_WheelUp: code = 64; break;
        case TermMouse_WheelDown: code = 65; break;
        default:
        {
            code = (button < 0) ? 3 : clamp(0, button, 2);
        }break;
    }
    b32 sgr = (term->mouse_encoding == 1006);
    if (kind == TermMouse_Release && !sgr){
        code = 3;
    }
    if ((mods & TermMod_Shift) != 0){ code += 4; }
    if ((mods & TermMod_Alt) != 0){ code += 8; }
    if ((mods & TermMod_Control) != 0){ code += 16; }
    if (kind == TermMouse_Motion){ code += 32; }
    x = Max(x, 0) + 1;
    y = Max(y, 0) + 1;
    char text[64];
    if (sgr){
        i32 n = snprintf(text, sizeof(text), "\x1b[<%d;%d;%d%c", code, x, y, (kind == TermMouse_Release) ? 'm' : 'M');
        memcpy(out, text, (size_t)n);
        return((u32)n);
    }
    if (term->mouse_encoding == 1015){
        i32 n = snprintf(text, sizeof(text), "\x1b[%d;%d;%dM", code + 32, x, y);
        memcpy(out, text, (size_t)n);
        return((u32)n);
    }
    u32 n = 0;
    out[n++] = 0x1b;
    out[n++] = '[';
    out[n++] = 'M';
    out[n++] = (u8)(code + 32);
    if (term->mouse_encoding == 1005){
        n += term_utf8_encode((u32)(x + 32), out + n);
        n += term_utf8_encode((u32)(y + 32), out + n);
        return(n);
    }
    if (x + 32 > 255 || y + 32 > 255){
        return(0);
    }
    out[n++] = (u8)(x + 32);
    out[n++] = (u8)(y + 32);
    return(n);
}

////////////////////////////////

function u32
term_put_text(u8 *out, u32 max, const char *text){
    u32 n = (u32)strlen(text);
    if (n > max){
        return(0);
    }
    memcpy(out, text, n);
    return(n);
}

u32
term_encode_key(Term *term, Key_Code code, u32 mods, u8 *out, u32 max){
    if (max < 16){
        return(0);
    }
    b32 shift = (mods & TermMod_Shift) != 0;
    b32 alt = (mods & TermMod_Alt) != 0;
    b32 ctrl = (mods & TermMod_Control) != 0;
    i32 m = 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (ctrl ? 4 : 0);
    char text[32];

    // Cursor keys and the keys with a tilde code.
    char letter = 0;
    switch (code){
        case KeyCode_Up: letter = 'A'; break;
        case KeyCode_Down: letter = 'B'; break;
        case KeyCode_Right: letter = 'C'; break;
        case KeyCode_Left: letter = 'D'; break;
        case KeyCode_End: letter = 'F'; break;
        case KeyCode_Home: letter = 'H'; break;
    }
    if (letter != 0){
        if (m > 1){
            snprintf(text, sizeof(text), "\x1b[1;%d%c", m, letter);
        }
        else if (term->app_cursor_keys){
            snprintf(text, sizeof(text), "\x1bO%c", letter);
        }
        else{
            snprintf(text, sizeof(text), "\x1b[%c", letter);
        }
        return(term_put_text(out, max, text));
    }
    i32 tilde = 0;
    switch (code){
        case KeyCode_Insert: tilde = 2; break;
        case KeyCode_Delete: tilde = 3; break;
        case KeyCode_PageUp: tilde = 5; break;
        case KeyCode_PageDown: tilde = 6; break;
        case KeyCode_F5: tilde = 15; break;
        case KeyCode_F6: tilde = 17; break;
        case KeyCode_F7: tilde = 18; break;
        case KeyCode_F8: tilde = 19; break;
        case KeyCode_F9: tilde = 20; break;
        case KeyCode_F10: tilde = 21; break;
        case KeyCode_F11: tilde = 23; break;
        case KeyCode_F12: tilde = 24; break;
        case KeyCode_F13: tilde = 25; break;
        case KeyCode_F14: tilde = 26; break;
        case KeyCode_F15: tilde = 28; break;
        case KeyCode_F16: tilde = 29; break;
        case KeyCode_F17: tilde = 31; break;
        case KeyCode_F18: tilde = 32; break;
        case KeyCode_F19: tilde = 33; break;
        case KeyCode_F20: tilde = 34; break;
    }
    if (tilde != 0){
        if (m > 1){
            snprintf(text, sizeof(text), "\x1b[%d;%d~", tilde, m);
        }
        else{
            snprintf(text, sizeof(text), "\x1b[%d~", tilde);
        }
        return(term_put_text(out, max, text));
    }
    if (code >= KeyCode_F1 && code <= KeyCode_F4){
        char f = (char)('P' + (code - KeyCode_F1));
        if (m > 1){
            snprintf(text, sizeof(text), "\x1b[1;%d%c", m, f);
        }
        else{
            snprintf(text, sizeof(text), "\x1bO%c", f);
        }
        return(term_put_text(out, max, text));
    }

    // Keys that give one byte.
    i32 base = -1;
    switch (code){
        case KeyCode_Return: base = '\r'; break;
        case KeyCode_Escape: base = 0x1B; break;
        case KeyCode_Backspace: base = ctrl ? 0x08 : 0x7F; break;
        case KeyCode_Tab:
        {
            if (shift && !alt && !ctrl){
                return(term_put_text(out, max, "\x1b[Z"));
            }
            base = '\t';
        }break;
    }
    if (base >= 0){
        u32 n = 0;
        if (alt){
            out[n++] = 0x1B;
        }
        out[n++] = (u8)base;
        return(n);
    }

    // A printable key with Control or Alt. Control and Alt on a US layout.
    i32 ch = -1;
    if (code >= KeyCode_A && code <= KeyCode_Z){
        ch = 'a' + (code - KeyCode_A);
        if (shift){
            ch = 'A' + (code - KeyCode_A);
        }
    }
    else if (code >= KeyCode_0 && code <= KeyCode_9){
        ch = '0' + (code - KeyCode_0);
    }
    else{
        switch (code){
            case KeyCode_Space: ch = ' '; break;
            case KeyCode_Tick: ch = '`'; break;
            case KeyCode_Minus: ch = '-'; break;
            case KeyCode_Equal: ch = '='; break;
            case KeyCode_LeftBracket: ch = '['; break;
            case KeyCode_RightBracket: ch = ']'; break;
            case KeyCode_Semicolon: ch = ';'; break;
            case KeyCode_Quote: ch = '\''; break;
            case KeyCode_Comma: ch = ','; break;
            case KeyCode_Period: ch = '.'; break;
            case KeyCode_ForwardSlash: ch = '/'; break;
            case KeyCode_BackwardSlash: ch = '\\'; break;
        }
    }
    if (ch < 0 || (!ctrl && !alt)){
        return(0);
    }
    if (ctrl){
        i32 c = ch;
        if (c >= 'a' && c <= 'z'){
            c = c - 'a' + 1;
        }
        else if (c >= 'A' && c <= 'Z'){
            c = c - 'A' + 1;
        }
        else if (c == ' ' || c == '2'){
            c = 0;
        }
        else if (c == '[' || c == '3'){
            c = 0x1B;
        }
        else if (c == '\\' || c == '4'){
            c = 0x1C;
        }
        else if (c == ']' || c == '5'){
            c = 0x1D;
        }
        else if (c == '6'){
            c = 0x1E;
        }
        else if (c == '/' || c == '-' || c == '7'){
            c = 0x1F;
        }
        else if (c == '8'){
            c = 0x7F;
        }
        else{
            return(0);
        }
        ch = c;
    }
    u32 n = 0;
    if (alt){
        out[n++] = 0x1B;
    }
    out[n++] = (u8)ch;
    return(n);
}

u32
term_paste_begin(Term *term, u8 *out, u32 max){
    return(term->bracketed_paste ? term_put_text(out, max, "\x1b[200~") : 0);
}

u32
term_paste_end(Term *term, u8 *out, u32 max){
    return(term->bracketed_paste ? term_put_text(out, max, "\x1b[201~") : 0);
}
