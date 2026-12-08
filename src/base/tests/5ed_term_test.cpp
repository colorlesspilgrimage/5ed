/*
5ed_term_test.cpp - Test of the terminal emulator (src/base/5ed_term.cpp).
*/

// Usage: test_term [-v] [-write] <golden-file>
// Feeds byte streams to the emulator and compares a text dump of the screen with
// <golden-file> (src/base/tests/term_golden.txt). The dump has the size, the cursor, the modes,
// the text of every row, the runs of colored or styled cells, the scrollback and the reply bytes.
// Every stream is fed twice, whole and one byte at a time, and the dumps must be equal.
// Then the test encodes keys, and feeds seeded random and mutated streams, with random resizes,
// and checks the invariants of the grid (cursor in range, wide characters in pairs) and that
// chunked feeding gives the same screen as whole feeding. -write rewrites the golden file from
// the current emulator: use it only for an intended change of its behaviour.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <vector>

global b32 verbose = false;
global i32 failures = 0;

#define FAIL(...) do{ printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); failures += 1; }while(0)

////////////////////////////////

struct Case{
    const char *name;
    i32 cols;
    i32 rows;
    i32 scrollback;
    // Each string is fed, then the screen is dumped, then the next one.
    // "<R:CxR>" at the start of a string resizes instead of feeding.
    std::vector<std::string> steps;
};

function std::string
dump_escaped(const u8 *data, u32 size){
    std::string out;
    char buf[8];
    for (u32 i = 0; i < size; i += 1){
        u8 c = data[i];
        if (c == 0x1B){
            out += "\\e";
        }
        else if (c >= 0x20 && c < 0x7F && c != '\\'){
            out += (char)c;
        }
        else{
            snprintf(buf, sizeof(buf), "\\x%02x", c);
            out += buf;
        }
    }
    return(out);
}

function std::string
color_name(u32 color){
    char buf[24];
    if (color == 0){
        return("-");
    }
    if ((color >> 24) == 1){
        snprintf(buf, sizeof(buf), "i%u", color & 0xFF);
    }
    else{
        snprintf(buf, sizeof(buf), "#%06x", color & 0xFFFFFF);
    }
    return(buf);
}

function std::string
dump_term(Term *term){
    std::string out;
    char buf[256];
    snprintf(buf, sizeof(buf), "size %dx%d cursor %d,%d%s region %d-%d alt %d\n",
             term->cols, term->rows, term->cur_x, term->cur_y,
             term->pending_wrap ? " wrap" : "", term->scroll_top, term->scroll_bot, term->using_alt);
    out += buf;
    snprintf(buf, sizeof(buf), "modes wrap=%d origin=%d insert=%d nl=%d cursor=%d appcur=%d appkp=%d paste=%d focus=%d mouse=%d\n",
             term->mode_wrap, term->mode_origin, term->mode_insert, term->mode_newline,
             term->cursor_visible, term->app_cursor_keys, term->app_keypad,
             term->bracketed_paste, term->focus_events, term->mouse_tracking);
    out += buf;
    if (term->title[0] != 0){
        out += std::string("title ") + term->title + "\n";
    }
    u8 line[4096];
    for (i32 r = 0; r < term->rows; r += 1){
        i32 width = 0;
        Term_Cell *cells = term_view_line(term, r, 0, &width);
        u32 n = term_line_to_utf8(cells, width, line, sizeof(line));
        out += "|";
        out += std::string((char*)line, n);
        out += "|\n";
    }
    for (i32 r = 0; r < term->rows; r += 1){
        i32 width = 0;
        Term_Cell *cells = term_view_line(term, r, 0, &width);
        i32 c = 0;
        while (c < width){
            Term_Cell *cell = &cells[c];
            if (cell->fg == 0 && cell->bg == 0 && (cell->attr & ~(TermAttr_WideTail | TermAttr_Wrapped)) == 0){
                c += 1;
                continue;
            }
            i32 end = c + 1;
            while (end < width && cells[end].fg == cell->fg && cells[end].bg == cell->bg &&
                   (cells[end].attr & ~(TermAttr_WideTail | TermAttr_Wrapped)) == (cell->attr & ~(TermAttr_WideTail | TermAttr_Wrapped))){
                end += 1;
            }
            snprintf(buf, sizeof(buf), "style %d:%d-%d fg=%s bg=%s attr=%x\n", r, c, end - 1,
                     color_name(cell->fg).c_str(), color_name(cell->bg).c_str(),
                     cell->attr & ~(TermAttr_WideTail | TermAttr_Wrapped));
            out += buf;
            c = end;
        }
    }
    i32 count = term_scrollback_count(term);
    if (count > 0){
        snprintf(buf, sizeof(buf), "scrollback %d\n", count);
        out += buf;
        for (i32 i = 0; i < count; i += 1){
            // The line i from the top of the scrollback is the first row seen at offset count - i.
            i32 width = 0;
            Term_Cell *cells = term_view_line(term, 0, count - i, &width);
            u32 n = term_line_to_utf8(cells, width, line, sizeof(line));
            out += "|";
            out += std::string((char*)line, n);
            out += "|\n";
        }
    }
    u8 reply[TERM_REPLY_MAX];
    u32 reply_size = term->reply_size;
    memcpy(reply, term->reply, reply_size);
    if (reply_size > 0){
        out += "reply " + dump_escaped(reply, reply_size) + "\n";
    }
    return(out);
}

function b32
is_resize(const std::string &step, i32 *cols, i32 *rows){
    if (step.size() > 4 && step[0] == '<' && step[1] == 'R' && step[2] == ':'){
        return(sscanf(step.c_str(), "<R:%dx%d>", cols, rows) == 2);
    }
    return(false);
}

// Runs the steps. Chunked feeds the bytes one at a time.
function std::string
run_case(const Case &c, b32 chunked){
    Term term;
    term_init(&term, c.cols, c.rows, c.scrollback);
    std::string out;
    for (size_t i = 0; i < c.steps.size(); i += 1){
        i32 cols = 0;
        i32 rows = 0;
        if (is_resize(c.steps[i], &cols, &rows)){
            term_resize(&term, cols, rows);
            out += "-- resize\n";
        }
        else{
            const std::string &s = c.steps[i];
            if (chunked){
                for (size_t k = 0; k < s.size(); k += 1){
                    term_feed(&term, (u8*)&s[k], 1);
                }
            }
            else{
                term_feed(&term, (u8*)s.data(), s.size());
            }
            out += "-- step " + std::to_string(i) + "\n";
        }
        out += dump_term(&term);
    }
    term_free(&term);
    return(out);
}

////////////////////////////////

function std::vector<Case>
make_cases(void){
    std::vector<Case> v;
    auto add = [&](const char *name, i32 cols, i32 rows, i32 sb, std::vector<std::string> steps){
        Case c;
        c.name = name;
        c.cols = cols;
        c.rows = rows;
        c.scrollback = sb;
        c.steps = steps;
        v.push_back(c);
    };

    add("plain text and newlines", 10, 4, 0, {"hello\r\nworld\r\n!"});
    add("lf without cr", 10, 4, 0, {"ab\ncd\n  ef"});
    add("autowrap", 5, 3, 0, {"abcdefghijkl"});
    add("pending wrap then cr", 5, 3, 0, {"abcde\rXY"});
    add("autowrap off", 5, 3, 0, {"\x1b[?7labcdefgh\x1b[?7hZ"});
    add("scroll off the top", 6, 3, 0, {"one\r\ntwo\r\nthree\r\nfour\r\nfive"});
    add("backspace and tab", 20, 3, 0, {"ab\bc\tx\t\ty\r\n\tz"});
    add("cursor movement", 12, 6, 0, {"\x1b[3;5Hx\x1b[2Ay\x1b[3Bz\x1b[4Dw\x1b[2Cv\x1b[Gq\x1b[2;3H\x1b[Kk"});
    add("cursor clamps", 8, 4, 0, {"\x1b[99;99Hx\x1b[0;0Hy\x1b[99Dz\x1b[99Cw"});
    add("next and previous line", 8, 5, 0, {"\x1b[3;4H\x1b[2Eab\x1b[1Fcd"});
    add("cha vpa hpa", 10, 5, 0, {"\x1b[4;6H\x1b[3Gx\x1b[2dy\x1b[8`z"});
    add("erase in line", 10, 3, 0, {"0123456789\x1b[1;5H\x1b[K\r\n0123456789\x1b[2;5H\x1b[1K\r\n0123456789\x1b[3;5H\x1b[2K"});
    add("erase in display", 8, 4, 0, {"aaaaaaaa\r\nbbbbbbbb\r\ncccccccc\r\ndddddddd\x1b[2;4H\x1b[J"});
    add("erase display up and all", 8, 4, 0, {"aaaaaaaa\r\nbbbbbbbb\r\ncccccccc\r\ndddddddd\x1b[2;4H\x1b[1J", "\x1b[2J"});
    add("sgr colors", 20, 4, 0, {"\x1b[31mred\x1b[0m \x1b[1;42mbold on green\x1b[0m\r\n\x1b[90mgrey\x1b[107m on white\x1b[0m\r\n\x1b[7minv\x1b[27m \x1b[4mul\x1b[24m \x1b[9mst\x1b[0m"});
    add("sgr 256 and truecolor", 24, 4, 0, {"\x1b[38;5;196mA\x1b[48;5;21mB\x1b[0m\x1b[38;2;10;20;30mC\x1b[48;2;1;2;3mD\x1b[0m\r\n\x1b[38:2::9:8:7mE\x1b[38:2:6:5:4mF\x1b[38:5:100mG\x1b[0mH"});
    add("sgr reset and defaults", 16, 3, 0, {"\x1b[1;3;31;44mab\x1b[22;23;39;49mcd\x1b[mef\x1b[;mgh"});
    add("sgr attrs", 20, 3, 0, {"\x1b[2mdim\x1b[22m\x1b[3mit\x1b[5mbl\x1b[8mhid\x1b[0m"});
    add("bce erase uses background", 10, 3, 0, {"\x1b[44mab\x1b[K\x1b[2;1H\x1b[2J"});
    add("insert and delete chars", 12, 3, 0, {"abcdefghij\x1b[1;4H\x1b[2@XY\r\nabcdefghij\x1b[2;4H\x1b[3P\r\nabcdefghij\x1b[3;4H\x1b[3X"});
    add("insert and delete lines", 6, 5, 0, {"11\r\n22\r\n33\r\n44\r\n55\x1b[2;1H\x1b[L", "\x1b[2M"});
    add("scroll region", 6, 6, 0, {"top\x1b[2;5r\x1b[2;1Ha\r\nb\r\nc\r\nd\r\ne\r\nf\x1b[6;1Hbottom"});
    add("scroll region keeps scrollback clean", 6, 4, 10, {"a\r\nb\r\nc\r\nd\x1b[2;3r\x1b[3;1H\r\nx\r\ny"});
    add("su and sd", 6, 4, 0, {"1\r\n2\r\n3\r\n4\x1b[2S", "\x1b[1T"});
    add("reverse index", 6, 3, 0, {"ab\x1b[1;1H\x1bMcd\x1b[3;1H\x1bMef"});
    add("index and next line", 6, 3, 0, {"ab\x1b" "Dc\x1b" "Ed"});
    add("save and restore cursor", 10, 4, 0, {"\x1b[2;3H\x1b[1;31m\x1b" "7\x1b[4;1H\x1b[0mz\x1b" "8y"});
    add("save and restore cursor csi", 10, 4, 0, {"\x1b[2;3H\x1b[s\x1b[4;1Hq\x1b[uw"});
    add("origin mode", 8, 6, 0, {"\x1b[2;4r\x1b[?6h\x1b[1;1Hx\x1b[9;9Hy\x1b[6n"});
    add("tabs", 24, 3, 0, {"\x1b[3g\x1b[1;5H\x1bH\x1b[1;1H\ta\t\tb\x1b[Z!"});
    add("tab clear", 24, 3, 0, {"\tx\x1b[g\x1b[1;1H\ty"});
    add("cht and cbt", 30, 3, 0, {"\x1b[2Ia\x1b[1Zb"});
    add("repeat", 10, 3, 0, {"a\x1b[4bb\x1b[2b"});
    add("utf-8 text", 12, 3, 0, {"h\xc3\xa9llo \xe2\x82\xac \xf0\x9f\x98\x80!"});
    add("wide characters", 8, 4, 0, {"\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e\xe3\x81\xae\xe6\x97\xa5xy", "\x1b[3;2Hab\x1b[3;1H\xe6\x97\xa5"});
    add("wide character at the edge", 5, 3, 0, {"abcd\xe6\x97\xa5z"});
    add("overwrite half of a wide character", 6, 2, 0, {"\xe6\x97\xa5\x1b[1;2Hx\x1b[2;1H\xe6\x97\xa5\x1b[2;1Hy"});
    add("invalid utf-8", 12, 2, 0, {"a\xc3(b\xff" "c\xe2\x82" "d\xf8"});
    add("dec line drawing", 8, 3, 0, {"\x1b(0lqqk\r\nx  x\r\nmqqj\x1b(Bq"});
    add("shift out and in", 8, 2, 0, {"\x1b)0a\x0e" "q\x0f" "q"});
    add("alternate screen", 10, 4, 0, {"main text\x1b[?1049h\x1b[2;3Halt\x1b[2;1H", "\x1b[?1049lback"});
    add("alternate screen has no scrollback", 4, 2, 10, {"a\r\nb\r\nc\x1b[?1049h1\r\n2\r\n3\r\n4"});
    add("alternate screen 47", 6, 3, 0, {"abc\x1b[?47hxyz\x1b[?47l"});
    add("scrollback", 6, 3, 4, {"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8"});
    add("scrollback limit", 4, 2, 2, {"1\r\n2\r\n3\r\n4\r\n5\r\n6"});
    add("clear scrollback", 4, 2, 5, {"1\r\n2\r\n3\r\n4\x1b[3J"});
    add("title", 8, 2, 0, {"\x1b]0;my title\x07x\x1b]2;second\x1b\\y"});
    add("osc is not drawn", 12, 2, 0, {"a\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\b\x1b]52;c;aGk=\x07z"});
    add("dcs and apc are skipped", 8, 2, 0, {"a\x1bP+q544e\x1b\\b\x1b_Gi=1;x\x1b\\c"});
    add("cursor visibility", 8, 2, 0, {"\x1b[?25lx\x1b[?25h"});
    add("bracketed paste mode", 8, 2, 0, {"\x1b[?2004h\x1b[?1004h\x1b[?1000h\x1b[?1006h\x1b[?1h\x1b="});
    add("insert mode", 10, 2, 0, {"abcdef\x1b[1;3H\x1b[4hXY\x1b[4l"});
    add("newline mode", 8, 3, 0, {"\x1b[20hab\ncd"});
    add("device status", 10, 4, 0, {"\x1b[3;4H\x1b[5n\x1b[6n\x1b[?6n"});
    add("device attributes", 10, 2, 0, {"\x1b[c\x1b[0c\x1b[>c\x1bZ"});
    add("mode query", 10, 2, 0, {"\x1b[?2004$p\x1b[?2004h\x1b[?2004$p\x1b[?9999$p\x1b[4$p"});
    add("decaln", 5, 3, 0, {"\x1b#8"});
    add("full reset", 8, 3, 0, {"\x1b[31mab\x1b[?7l\x1b[2;3r\x1b" "c" "c"});
    add("unknown sequences are ignored", 12, 2, 0, {"a\x1b[?9999hb\x1b[99zc\x1b[ qd\x1b[!pe\x1b[>4;2mf"});
    add("aborted sequences", 12, 2, 0, {"a\x1b[1\x18" "b\x1b[1\x1a" "c\x1b\x1b[31md"});
    add("controls inside sequences", 12, 3, 0, {"\x1b[1\r;3Hx\x1b[2\nHy"});
    add("too many parameters", 12, 2, 0, {"\x1b[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;20mx\x1b[99999999999999999999Hy"});
    add("resize shrink and grow", 8, 4, 5, {"a\r\nb\r\nc\r\nd", "<R:4x2>", "<R:10x5>", "x"});
    add("resize keeps cursor visible", 6, 5, 5, {"1\r\n2\r\n3\r\n4\r\n5", "<R:6x3>"});
    add("resize on the alternate screen", 6, 4, 5, {"main\x1b[?1049halt", "<R:4x2>", "\x1b[?1049l"});
    add("resize cuts a wide character", 6, 2, 0, {"abcd\xe6\x97\xa5", "<R:5x2>"});
    add("reflow joins a wrapped line", 8, 3, 5, {"abcdefghijkl", "<R:12x3>", "<R:5x3>", "<R:20x3>"});
    add("reflow keeps a hard break", 8, 4, 5, {"abcdefghij\r\nxy", "<R:12x4>", "<R:4x4>"});
    add("reflow moves the cursor with its character", 6, 4, 5, {"abcdefgh\x1b[2D", "<R:4x4>", "<R:10x4>", "Z"});
    add("reflow into the scrollback", 4, 3, 10, {"1111222233334444", "<R:2x3>", "<R:16x3>"});
    add("reflow with a full row and the cursor after it", 4, 3, 5, {"abcd", "<R:8x3>", "ef", "<R:2x3>"});
    add("reflow keeps colors", 6, 3, 5, {"\x1b[31mredred\x1b[0mblue", "<R:4x3>", "<R:12x3>"});
    add("reflow a wide character at the edge", 6, 3, 5, {"ab\xe6\x97\xa5\xe6\x97\xa5\xe6\x97\xa5x", "<R:5x3>", "<R:12x3>"});
    add("reflow after a cleared line", 6, 3, 5, {"abcdefgh\x1b[1;1H\x1b[K", "<R:10x3>"});
    add("reflow on the alternate screen", 6, 3, 5, {"abcdefgh\x1b[?1049hxyz", "<R:3x3>", "\x1b[?1049l", "<R:12x3>"});
    add("resize resets the region", 6, 5, 0, {"\x1b[2;3r", "<R:6x4>", "\x1b[1;1H"});
    add("full screen program", 20, 6, 0, {"\x1b[?1049h\x1b[2J\x1b[H\x1b[7m status \x1b[0m\x1b[3;1H\xe2\x94\x8c\xe2\x94\x80\xe2\x94\x90\x1b[4;1H\xe2\x94\x82 \xe2\x94\x82\x1b[5;1H\xe2\x94\x94\xe2\x94\x80\xe2\x94\x98\x1b[?25l"});
    return(v);
}

////////////////////////////////

function void
check_key(Term *term, Key_Code code, u32 mods, const char *expected, const char *what){
    u8 out[32];
    u32 n = term_encode_key(term, code, mods, out, sizeof(out));
    std::string got = dump_escaped(out, n);
    if (got != expected){
        FAIL("key %s: want '%s', got '%s'", what, expected, got.c_str());
    }
    else if (verbose){
        printf("ok key %s\n", what);
    }
}

function void
test_keys(void){
    Term term;
    term_init(&term, 10, 3, 0);
    const u32 S = TermMod_Shift;
    const u32 A = TermMod_Alt;
    const u32 C = TermMod_Control;
    check_key(&term, KeyCode_Return, 0, "\\x0d", "return");
    check_key(&term, KeyCode_Escape, 0, "\\e", "escape");
    check_key(&term, KeyCode_Backspace, 0, "\\x7f", "backspace");
    check_key(&term, KeyCode_Backspace, C, "\\x08", "ctrl backspace");
    check_key(&term, KeyCode_Backspace, A, "\\e\\x7f", "alt backspace");
    check_key(&term, KeyCode_Tab, 0, "\\x09", "tab");
    check_key(&term, KeyCode_Tab, S, "\\e[Z", "shift tab");
    check_key(&term, KeyCode_Up, 0, "\\e[A", "up");
    check_key(&term, KeyCode_Down, 0, "\\e[B", "down");
    check_key(&term, KeyCode_Right, 0, "\\e[C", "right");
    check_key(&term, KeyCode_Left, 0, "\\e[D", "left");
    check_key(&term, KeyCode_Home, 0, "\\e[H", "home");
    check_key(&term, KeyCode_End, 0, "\\e[F", "end");
    check_key(&term, KeyCode_Up, C, "\\e[1;5A", "ctrl up");
    check_key(&term, KeyCode_Left, S | A, "\\e[1;4D", "shift alt left");
    check_key(&term, KeyCode_Insert, 0, "\\e[2~", "insert");
    check_key(&term, KeyCode_Delete, 0, "\\e[3~", "delete");
    check_key(&term, KeyCode_Delete, C, "\\e[3;5~", "ctrl delete");
    check_key(&term, KeyCode_PageUp, 0, "\\e[5~", "page up");
    check_key(&term, KeyCode_PageDown, 0, "\\e[6~", "page down");
    check_key(&term, KeyCode_F1, 0, "\\eOP", "f1");
    check_key(&term, KeyCode_F4, 0, "\\eOS", "f4");
    check_key(&term, KeyCode_F1, S, "\\e[1;2P", "shift f1");
    check_key(&term, KeyCode_F5, 0, "\\e[15~", "f5");
    check_key(&term, KeyCode_F12, 0, "\\e[24~", "f12");
    check_key(&term, KeyCode_F5, C, "\\e[15;5~", "ctrl f5");
    check_key(&term, KeyCode_A, C, "\\x01", "ctrl a");
    check_key(&term, KeyCode_C, C, "\\x03", "ctrl c");
    check_key(&term, KeyCode_Z, C | S, "\\x1a", "ctrl shift z");
    check_key(&term, KeyCode_Space, C, "\\x00", "ctrl space");
    check_key(&term, KeyCode_LeftBracket, C, "\\e", "ctrl [");
    check_key(&term, KeyCode_BackwardSlash, C, "\\x1c", "ctrl backslash");
    check_key(&term, KeyCode_ForwardSlash, C, "\\x1f", "ctrl slash");
    check_key(&term, KeyCode_X, A, "\\ex", "alt x");
    check_key(&term, KeyCode_X, A | S, "\\eX", "alt shift x");
    check_key(&term, KeyCode_1, A, "\\e1", "alt 1");
    check_key(&term, KeyCode_Period, A, "\\e.", "alt period");
    check_key(&term, KeyCode_X, C | A, "\\e\\x18", "ctrl alt x");
    // No encoding: the typed text goes to the program.
    check_key(&term, KeyCode_A, 0, "", "plain a");
    check_key(&term, KeyCode_A, S, "", "shift a");
    check_key(&term, KeyCode_Shift, 0, "", "shift key");
    check_key(&term, KeyCode_Control, 0, "", "control key");
    term_feed(&term, (u8*)"\x1b[?1h", 5);
    check_key(&term, KeyCode_Up, 0, "\\eOA", "app up");
    check_key(&term, KeyCode_Home, 0, "\\eOH", "app home");
    check_key(&term, KeyCode_Up, C, "\\e[1;5A", "app ctrl up");

    u8 out[16];
    if (term_paste_begin(&term, out, sizeof(out)) != 0){
        FAIL("paste markers without bracketed paste");
    }
    term_feed(&term, (u8*)"\x1b[?2004h", 8);
    u32 n = term_paste_begin(&term, out, sizeof(out));
    if (dump_escaped(out, n) != "\\e[200~"){
        FAIL("paste begin");
    }
    n = term_paste_end(&term, out, sizeof(out));
    if (dump_escaped(out, n) != "\\e[201~"){
        FAIL("paste end");
    }
    term_free(&term);
}

function void
check_mouse(Term *term, i32 kind, i32 button, u32 mods, i32 x, i32 y, const char *expected, const char *what){
    u8 out[64];
    u32 n = term_encode_mouse(term, kind, button, mods, x, y, out, sizeof(out));
    std::string got = dump_escaped(out, n);
    if (got != expected){
        FAIL("mouse %s: want '%s', got '%s'", what, expected, got.c_str());
    }
    else if (verbose){
        printf("ok mouse %s\n", what);
    }
}

function void
feed_text(Term *term, const char *text){
    term_feed(term, (u8*)text, strlen(text));
}

function void
test_mouse(void){
    Term term;
    term_init(&term, 80, 24, 100);
    // Nothing is reported until the program asks.
    check_mouse(&term, TermMouse_Press, 0, 0, 0, 0, "", "off");

    // The classic encoding: ESC [ M, then button, column and row, each plus 32 (and 1 for the position).
    feed_text(&term, "\x1b[?1000h");
    if (term.mouse_mode != 1000 || !term.mouse_tracking){
        FAIL("mouse mode 1000 not set");
    }
    check_mouse(&term, TermMouse_Press, 0, 0, 0, 0, "\\e[M !!", "classic left press at 0,0");
    check_mouse(&term, TermMouse_Press, 2, 0, 9, 4, "\\e[M\"*%", "classic right press at 9,4");
    check_mouse(&term, TermMouse_Release, 0, 0, 9, 4, "\\e[M#*%", "classic release");
    check_mouse(&term, TermMouse_WheelUp, -1, 0, 1, 1, "\\e[M`\"\"", "classic wheel up");
    check_mouse(&term, TermMouse_WheelDown, -1, 0, 1, 1, "\\e[Ma\"\"", "classic wheel down");
    check_mouse(&term, TermMouse_Press, 0, TermMod_Shift | TermMod_Control, 0, 0, "\\e[M4!!", "classic modifiers");
    check_mouse(&term, TermMouse_Motion, 0, 0, 3, 3, "", "1000 reports no motion");
    check_mouse(&term, TermMouse_Press, 0, 0, 300, 2, "", "classic position out of range");

    // Button motion (1002) reports motion with a button down. All motion (1003) reports every motion.
    feed_text(&term, "\x1b[?1002h");
    check_mouse(&term, TermMouse_Motion, 0, 0, 3, 3, "\\e[M@$$", "1002 drag");
    check_mouse(&term, TermMouse_Motion, -1, 0, 3, 3, "", "1002 no button");
    feed_text(&term, "\x1b[?1003h");
    check_mouse(&term, TermMouse_Motion, -1, 0, 3, 3, "\\e[MC$$", "1003 motion, no button");

    // SGR (1006): decimal numbers, and the release has the final m and keeps the button.
    feed_text(&term, "\x1b[?1006h");
    check_mouse(&term, TermMouse_Press, 0, 0, 0, 0, "\\e[<0;1;1M", "sgr left press");
    check_mouse(&term, TermMouse_Release, 0, 0, 0, 0, "\\e[<0;1;1m", "sgr left release");
    check_mouse(&term, TermMouse_Press, 2, TermMod_Alt, 299, 49, "\\e[<10;300;50M", "sgr right press with alt, far position");
    check_mouse(&term, TermMouse_Motion, 0, 0, 5, 6, "\\e[<32;6;7M", "sgr drag");
    check_mouse(&term, TermMouse_WheelUp, -1, 0, 5, 6, "\\e[<64;6;7M", "sgr wheel up");
    check_mouse(&term, TermMouse_WheelDown, -1, TermMod_Control, 5, 6, "\\e[<81;6;7M", "sgr wheel down with control");

    // urxvt (1015) and UTF-8 (1005).
    feed_text(&term, "\x1b[?1006l\x1b[?1015h");
    check_mouse(&term, TermMouse_Press, 0, 0, 0, 0, "\\e[32;1;1M", "urxvt press");
    feed_text(&term, "\x1b[?1015l\x1b[?1005h");
    check_mouse(&term, TermMouse_Press, 0, 0, 200, 0, "\\e[M \\xc3\\xa9!", "utf8 press, column 200");

    // Turning the mode off, and the mode query.
    feed_text(&term, "\x1b[?1003l");
    if (term.mouse_mode != 0 || term.mouse_tracking){
        FAIL("mouse mode 1003 off");
    }
    feed_text(&term, "\x1b[?1000h\x1b[?1000$p");
    u8 reply[64];
    u32 n = term_take_reply(&term, reply, sizeof(reply));
    if (dump_escaped(reply, n) != "\\e[?1000;1$y"){
        FAIL("mode query of 1000: got '%s'", dump_escaped(reply, n).c_str());
    }
    term_free(&term);
}

function void
test_select(void){
    Term term;
    term_init(&term, 10, 3, 5);
    // Six lines on a screen of three: the first three are in the scrollback.
    feed_text(&term, "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
    if (term.sb_pushed != 3 || term.sb_count != 3){
        FAIL("scrollback of the select test: pushed %lld, count %d", (long long)term.sb_pushed, term.sb_count);
    }
    // The id of a row is stable when the picture scrolls.
    i64 id_live0 = term_line_id(&term, 0, 0);
    i64 id_back1 = term_line_id(&term, 1, 1);
    if (id_live0 != 3 || id_back1 != 3){
        FAIL("line ids: %lld and %lld, want 3 and 3", (long long)id_live0, (long long)id_back1);
    }
    i32 width = 0;
    Term_Cell *line = term_line_by_id(&term, 0, &width);
    if (line == 0 || line[0].ch != 'o'){
        FAIL("line 0 is not 'one'");
    }
    if (term_line_by_id(&term, -1, &width) != 0 || term_line_by_id(&term, 6, &width) != 0){
        FAIL("lines outside the scrollback and the screen are found");
    }
    u8 out[128];
    u32 n = term_select_text(&term, 1, 1, 4, 1, out, sizeof(out));
    if (std::string((char*)out, n) != "wo\nthree\nfour\nfi"){
        FAIL("selected text: got '%s'", dump_escaped(out, n).c_str());
    }
    // The ends in either order.
    n = term_select_text(&term, 4, 1, 1, 1, out, sizeof(out));
    if (std::string((char*)out, n) != "wo\nthree\nfour\nfi"){
        FAIL("selected text, reverse order");
    }
    // The text is bounded.
    n = term_select_text(&term, 0, 0, 5, 9, out, 8);
    if (n >= 8){
        FAIL("selected text overflows a small buffer: %u", n);
    }
    // The scrollback is a ring: the oldest lines go and their ids are gone.
    feed_text(&term, "\r\nseven\r\neight\r\nnine\r\nten\r\neleven");
    if (term_line_by_id(&term, 0, &width) != 0){
        FAIL("a line that left the scrollback is still found");
    }
    // The alternate screen has its own ids, the rows.
    feed_text(&term, "\x1b[?1049h\x1b[Halt");
    if (term_line_id(&term, 2, 0) != 2){
        FAIL("alternate screen line id");
    }
    line = term_line_by_id(&term, 0, &width);
    if (line == 0 || line[0].ch != 'a'){
        FAIL("alternate screen line 0");
    }
    term_free(&term);

    // A line that wrapped is one line: no line break at the wrap, and its spaces stay.
    term_init(&term, 6, 4, 0);
    feed_text(&term, "ab cdef  ghij\r\nnext");
    n = term_select_text(&term, 0, 0, 3, 3, out, sizeof(out));
    if (std::string((char*)out, n) != "ab cdef  ghij\nnext"){
        FAIL("a wrapped line is copied whole: got '%s'", dump_escaped(out, n).c_str());
    }
    n = term_select_text(&term, 0, 3, 1, 3, out, sizeof(out));
    if (std::string((char*)out, n) != "cdef  g"){
        FAIL("a selection across a wrap: got '%s'", dump_escaped(out, n).c_str());
    }
    term_free(&term);

    // A wide character is taken whole, and a word is found.
    term_init(&term, 12, 2, 0);
    feed_text(&term, "ab \xe4\xb8\xad cd/ef g");
    n = term_select_text(&term, 0, 4, 0, 4, out, sizeof(out));
    if (std::string((char*)out, n) != "\xe4\xb8\xad"){
        FAIL("a selection that starts on the tail of a wide character: got '%s'", dump_escaped(out, n).c_str());
    }
    line = term_line_by_id(&term, 0, &width);
    i32 first = 0;
    i32 last = 0;
    term_word_range(line, width, 7, &first, &last);
    if (first != 6 || last != 10){
        FAIL("word range at 7: %d to %d", first, last);
    }
    term_word_range(line, width, 2, &first, &last);
    if (first != 2 || last != 2){
        FAIL("range of a space: %d to %d", first, last);
    }
    term_free(&term);
}

function void
test_replies(void){
    Term term;
    term_init(&term, 10, 3, 0);
    term_feed(&term, (u8*)"\x1b[5n", 4);
    u8 out[8];
    u32 n = term_take_reply(&term, out, 3);
    if (dump_escaped(out, n) != "\\e[0" || term.reply_size != 1){
        FAIL("partial take of a reply");
    }
    n = term_take_reply(&term, out, sizeof(out));
    if (dump_escaped(out, n) != "n" || term.reply_size != 0){
        FAIL("rest of a reply");
    }
    // The reply buffer is bounded.
    for (i32 i = 0; i < 400; i += 1){
        term_feed(&term, (u8*)"\x1b[6n", 4);
    }
    if (term.reply_size > TERM_REPLY_MAX){
        FAIL("reply overflow");
    }
    term_free(&term);
}

////////////////////////////////

struct Rng{
    u64 state;
};

function u64
rng_next(Rng *rng){
    u64 x = rng->state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    rng->state = x;
    return(x * 0x2545F4914F6CDD1Dull);
}

function u64
rng_below(Rng *rng, u64 n){
    return(rng_next(rng) % n);
}

function b32
check_invariants(Term *term, const char *what){
    if (term->cols < 1 || term->rows < 1){
        FAIL("%s: size", what);
        return(false);
    }
    if (term->cur_x < 0 || term->cur_x >= term->cols || term->cur_y < 0 || term->cur_y >= term->rows){
        FAIL("%s: cursor %d,%d outside %dx%d", what, term->cur_x, term->cur_y, term->cols, term->rows);
        return(false);
    }
    if (term->scroll_top < 0 || term->scroll_bot >= term->rows || term->scroll_top >= term->scroll_bot){
        if (!(term->rows == 1 && term->scroll_top == 0 && term->scroll_bot == 0)){
            FAIL("%s: region %d-%d", what, term->scroll_top, term->scroll_bot);
            return(false);
        }
    }
    for (i32 offset = 0; offset <= term_scrollback_count(term); offset += Max(1, term_scrollback_count(term))){
        for (i32 r = 0; r < term->rows; r += 1){
            i32 width = 0;
            Term_Cell *cells = term_view_line(term, r, offset, &width);
            if (cells == 0 || width < 1){
                FAIL("%s: line %d", what, r);
                return(false);
            }
            for (i32 c = 0; c < width; c += 1){
                Term_Cell *cell = &cells[c];
                if (cell->ch > 0x10FFFF || (cell->ch >= 0xD800 && cell->ch <= 0xDFFF)){
                    FAIL("%s: bad code point %x", what, cell->ch);
                    return(false);
                }
                if ((cell->attr & TermAttr_WideTail) != 0){
                    if (c == 0 || term_char_width(cells[c - 1].ch) != 2){
                        FAIL("%s: wide tail at %d,%d without a wide head", what, r, c);
                        return(false);
                    }
                }
                else if (term_char_width(cell->ch) == 2){
                    if (c + 1 >= width || (cells[c + 1].attr & TermAttr_WideTail) == 0){
                        FAIL("%s: wide head at %d,%d without a tail", what, r, c);
                        return(false);
                    }
                }
            }
        }
    }
    return(true);
}

function std::string
fuzz_stream(Rng *rng, i32 kind){
    static const char *pieces[] = {
        "\x1b[", "\x1b]", "\x1b", "\x1bP", "\x1b_", "\x07", "\x1b\\", "\x1b[?1049h", "\x1b[?1049l",
        "\x1b[2J", "\x1b[H", "\x1b[K", "\x1b[3;5r", "\x1b[r", "\x1b[31m", "\x1b[0m", "\x1b[38;5;9m",
        "\x1b[38;2;1;2;3m", "\x1b[L", "\x1b[M", "\x1b[@", "\x1b[P", "\x1b[3S", "\x1b[2T", "\x1b[?6h",
        "\x1b[?7l", "\x1b[4h", "\x1bM", "\x1b" "D", "\x1b" "7", "\x1b" "8", "\x1b(0", "\x1b(B", "\x0e",
        "\x0f", "\r\n", "\n", "\t", "\b", "\xe6\x97\xa5", "\xc3\xa9", "\xf0\x9f\x98\x80", "\xff", "\x80",
        "hello", "x", ";", ":", "1", "99", "?", "5n", "6n", "c", "b", "m", "H", "J", "X", "I", "Z",
    };
    std::string s;
    i32 count = 1 + (i32)rng_below(rng, 60);
    for (i32 i = 0; i < count; i += 1){
        if (kind == 0){
            s += (char)rng_below(rng, 256);
        }
        else{
            s += pieces[rng_below(rng, ArrayCount(pieces))];
        }
    }
    return(s);
}

function void
test_fuzz(void){
    i32 streams = 0;
    for (i32 kind = 0; kind < 2; kind += 1){
        Rng rng = {1234567 + (u64)kind};
        for (i32 i = 0; i < 4000; i += 1){
            i32 cols = 1 + (i32)rng_below(&rng, 12);
            i32 rows = 1 + (i32)rng_below(&rng, 8);
            i32 sb = (i32)rng_below(&rng, 5);
            Case c;
            c.name = "fuzz";
            c.cols = cols;
            c.rows = rows;
            c.scrollback = sb;
            i32 steps = 1 + (i32)rng_below(&rng, 4);
            for (i32 k = 0; k < steps; k += 1){
                if (rng_below(&rng, 4) == 0){
                    char buf[32];
                    snprintf(buf, sizeof(buf), "<R:%dx%d>", 1 + (i32)rng_below(&rng, 12), 1 + (i32)rng_below(&rng, 8));
                    c.steps.push_back(buf);
                }
                else{
                    c.steps.push_back(fuzz_stream(&rng, kind));
                }
            }
            std::string whole = run_case(c, false);
            std::string bytes = run_case(c, true);
            if (whole != bytes){
                FAIL("fuzz %d/%d: chunked feeding differs from whole feeding", kind, i);
                return;
            }
            // Invariants on the final state.
            Term term;
            term_init(&term, cols, rows, sb);
            for (size_t k = 0; k < c.steps.size(); k += 1){
                i32 rc = 0;
                i32 rr = 0;
                if (is_resize(c.steps[k], &rc, &rr)){
                    term_resize(&term, rc, rr);
                }
                else{
                    term_feed(&term, (u8*)c.steps[k].data(), c.steps[k].size());
                }
                if (!check_invariants(&term, "fuzz")){
                    printf("stream kind %d number %d step %zu, start size %dx%d scrollback %d\n", kind, i, k, cols, rows, sb);
                    for (size_t q = 0; q <= k; q += 1){
                        printf("  step %zu: %s\n", q, dump_escaped((u8*)c.steps[q].data(), (u32)c.steps[q].size()).c_str());
                    }
                    term_free(&term);
                    return;
                }
            }
            term_free(&term);
            streams += 1;
        }
    }
    if (verbose){
        printf("ok %d fuzz streams\n", streams);
    }
}

////////////////////////////////

function b32
read_file(const char *name, std::string *out){
    FILE *file = fopen(name, "rb");
    if (file == 0){
        return(false);
    }
    out->clear();
    char buffer[1 << 16];
    for (;;){
        size_t got = fread(buffer, 1, sizeof(buffer), file);
        if (got == 0){
            break;
        }
        out->append(buffer, got);
    }
    fclose(file);
    return(true);
}

// The rows of the screen after the stream, without trailing spaces, then the cursor as "x y".
// This is the format of the expected files in term_streams, which come from tmux.
function std::string
dump_stream(i32 cols, i32 rows, const std::string &stream, b32 byte_by_byte){
    Term term;
    term_init(&term, cols, rows, 0);
    if (byte_by_byte){
        for (size_t i = 0; i < stream.size(); i += 1){
            term_feed(&term, (u8*)stream.data() + i, 1);
        }
    }
    else{
        term_feed(&term, (u8*)stream.data(), stream.size());
    }
    std::string out;
    u8 line[4096];
    for (i32 r = 0; r < rows; r += 1){
        i32 width = 0;
        Term_Cell *cells = term_view_line(&term, r, 0, &width);
        u32 n = term_line_to_utf8(cells, width, line, sizeof(line));
        out.append((char*)line, n);
        out += "\n";
    }
    char cursor[64];
    snprintf(cursor, sizeof(cursor), "%d %d\n", term.cur_x, term.cur_y);
    out += cursor;
    term_free(&term);
    return(out);
}

// test_term -dump <cols> <rows> <stream-file>: prints dump_stream, for comparing with another emulator.
function int
dump_main(i32 cols, i32 rows, const char *stream_name){
    std::string stream;
    if (!read_file(stream_name, &stream)){
        printf("FAIL: cannot read %s\n", stream_name);
        return(1);
    }
    std::string out = dump_stream(cols, rows, stream, false);
    fwrite(out.data(), 1, out.size(), stdout);
    return(0);
}

// Recorded output of real programs, with what tmux shows for it (see term_streams/README.txt).
function void
test_streams(const char *dir){
    std::string manifest;
    if (!read_file((std::string(dir) + "/manifest.txt").c_str(), &manifest)){
        FAIL("cannot read %s/manifest.txt", dir);
        return;
    }
    i32 count = 0;
    size_t at = 0;
    while (at < manifest.size()){
        size_t end = manifest.find('\n', at);
        if (end == std::string::npos){
            end = manifest.size();
        }
        std::string line = manifest.substr(at, end - at);
        at = end + 1;
        char name[256];
        i32 cols = 0;
        i32 rows = 0;
        if (sscanf(line.c_str(), "%255s %d %d", name, &cols, &rows) != 3){
            continue;
        }
        std::string stream;
        std::string want;
        if (!read_file((std::string(dir) + "/" + name + ".bin").c_str(), &stream) ||
            !read_file((std::string(dir) + "/" + name + ".txt").c_str(), &want)){
            FAIL("stream '%s': cannot read its files", name);
            continue;
        }
        std::string whole = dump_stream(cols, rows, stream, false);
        std::string bytes = dump_stream(cols, rows, stream, true);
        if (whole != want){
            FAIL("stream '%s': the screen differs from tmux", name);
            if (verbose){
                printf("--- got\n%s--- want\n%s", whole.c_str(), want.c_str());
            }
        }
        if (bytes != whole){
            FAIL("stream '%s': feeding one byte at a time differs", name);
        }
        count += 1;
    }
    if (count == 0){
        FAIL("no streams in %s", dir);
    }
    else{
        printf("ok %d recorded streams match tmux\n", count);
    }
}

int
main(int argc, char **argv){
    if (argc == 5 && strcmp(argv[1], "-dump") == 0){
        return(dump_main(atoi(argv[2]), atoi(argv[3]), argv[4]));
    }
    b32 write = false;
    const char *golden_name = 0;
    const char *streams_dir = 0;
    for (i32 i = 1; i < argc; i += 1){
        if (strcmp(argv[i], "-v") == 0){
            verbose = true;
        }
        else if (strcmp(argv[i], "-write") == 0){
            write = true;
        }
        else if (strcmp(argv[i], "-streams") == 0 && i + 1 < argc){
            streams_dir = argv[i + 1];
            i += 1;
        }
        else{
            golden_name = argv[i];
        }
    }
    if (golden_name == 0){
        printf("usage: test_term [-v] [-write] [-streams <dir>] <golden-file>\n");
        return(1);
    }

    std::string all;
    std::vector<Case> cases = make_cases();
    for (size_t i = 0; i < cases.size(); i += 1){
        std::string whole = run_case(cases[i], false);
        std::string bytes = run_case(cases[i], true);
        if (whole != bytes){
            FAIL("case '%s': feeding one byte at a time differs from feeding the whole stream", cases[i].name);
        }
        all += std::string("==== ") + cases[i].name + "\n" + whole;
    }

    test_keys();
    test_mouse();
    test_select();
    test_replies();
    test_fuzz();
    if (streams_dir != 0){
        test_streams(streams_dir);
    }

    if (write){
        FILE *file = fopen(golden_name, "wb");
        if (file == 0){
            printf("FAIL: cannot write %s\n", golden_name);
            return(1);
        }
        fwrite(all.data(), 1, all.size(), file);
        fclose(file);
        printf("wrote %zu cases to %s\n", cases.size(), golden_name);
        return(failures == 0 ? 0 : 1);
    }

    std::string golden;
    if (!read_file(golden_name, &golden)){
        printf("FAIL: cannot read %s\n", golden_name);
        return(1);
    }
    if (golden != all){
        // Report the first case that differs.
        size_t at = 0;
        while (at < golden.size() && at < all.size() && golden[at] == all[at]){
            at += 1;
        }
        size_t start = all.rfind("==== ", at);
        size_t end = all.find('\n', start);
        FAIL("golden file differs from the output, first in case '%s' (byte %zu)",
             all.substr(start + 5, end - start - 5).c_str(), at);
        if (verbose){
            printf("want: %s\n", golden.substr(at > 80 ? at - 80 : 0, 200).c_str());
            printf("got:  %s\n", all.substr(at > 80 ? at - 80 : 0, 200).c_str());
        }
    }
    printf("%s: terminal emulator: %zu cases, %d failures\n", failures == 0 ? "PASS" : "FAIL", cases.size(), failures);
    return(failures == 0 ? 0 : 1);
}
