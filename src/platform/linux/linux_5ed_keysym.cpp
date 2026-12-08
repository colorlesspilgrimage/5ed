// Linux platform layer: key symbols and key names to Key_Code.
//
// This file needs no display. The key symbols are those of xkbcommon. The
// backend finds the symbols of every hardware key; this file maps them.
// test_keysym (src/platform/linux/tests/5ed_keysym_test.cpp) tests it.

#include <xkbcommon/xkbcommon.h>

// The symbol of a key with none.
#define KEYSYM_NONE 0

struct Keysym_Code {
    u32 sym;
    Key_Code code;
};

// The size of the table that keysym_table_build writes.
#define KEYSYM_TABLE_MAX 300

// Writes the table of key symbols and their codes to table, which holds
// KEYSYM_TABLE_MAX entries, and returns the count. by_language also puts the
// letters, digits and punctuation in, by their key label. The physical table
// finds them by position instead.
internal i32
keysym_table_build(Keysym_Code* table, b32 by_language){
    Keysym_Code* p = table;
    
    if (by_language){
        for(unsigned int i = 0; i < 26; ++i) {
            *p++ = { XKB_KEY_a + i, KeyCode_A + i};
        }
    
        for(unsigned int i = 0; i < 26; ++i) {
            *p++ = { XKB_KEY_A + i, KeyCode_A + i};
        }
    
        for(unsigned int i = 0; i <= 9; ++i) {
            *p++ = { XKB_KEY_0 + i, KeyCode_0 + i};
        }
    
        *p++ = { XKB_KEY_grave, KeyCode_Tick };
        *p++ = { XKB_KEY_minus, KeyCode_Minus };
        *p++ = { XKB_KEY_equal, KeyCode_Equal };
        *p++ = { XKB_KEY_bracketleft, KeyCode_LeftBracket };
        *p++ = { XKB_KEY_bracketright, KeyCode_RightBracket };
        *p++ = { XKB_KEY_semicolon, KeyCode_Semicolon };
        *p++ = { XKB_KEY_apostrophe, KeyCode_Quote };
        *p++ = { XKB_KEY_comma, KeyCode_Comma };
        *p++ = { XKB_KEY_period, KeyCode_Period };
        *p++ = { XKB_KEY_slash, KeyCode_ForwardSlash };
        *p++ = { XKB_KEY_backslash, KeyCode_BackwardSlash };
    }
    
    *p++ = { XKB_KEY_space, KeyCode_Space };
    *p++ = { XKB_KEY_Tab, KeyCode_Tab };
    *p++ = { XKB_KEY_Escape, KeyCode_Escape };
    *p++ = { XKB_KEY_Pause, KeyCode_Pause };
    *p++ = { XKB_KEY_Up, KeyCode_Up };
    *p++ = { XKB_KEY_Down, KeyCode_Down };
    *p++ = { XKB_KEY_Left, KeyCode_Left };
    *p++ = { XKB_KEY_Right, KeyCode_Right };
    *p++ = { XKB_KEY_BackSpace, KeyCode_Backspace };
    *p++ = { XKB_KEY_Return, KeyCode_Return };
    *p++ = { XKB_KEY_Delete, KeyCode_Delete };
    *p++ = { XKB_KEY_Insert, KeyCode_Insert };
    *p++ = { XKB_KEY_Home, KeyCode_Home };
    *p++ = { XKB_KEY_End, KeyCode_End };
    *p++ = { XKB_KEY_Page_Up, KeyCode_PageUp };
    *p++ = { XKB_KEY_Page_Down, KeyCode_PageDown };
    *p++ = { XKB_KEY_Caps_Lock, KeyCode_CapsLock };
    *p++ = { XKB_KEY_Num_Lock, KeyCode_NumLock };
    *p++ = { XKB_KEY_Scroll_Lock, KeyCode_ScrollLock };
    *p++ = { XKB_KEY_Menu, KeyCode_Menu };
    *p++ = { XKB_KEY_Shift_L, KeyCode_Shift };
    *p++ = { XKB_KEY_Shift_R, KeyCode_Shift };
    *p++ = { XKB_KEY_Control_L, KeyCode_Control };
    *p++ = { XKB_KEY_Control_R, KeyCode_Control };
    *p++ = { XKB_KEY_Alt_L, KeyCode_Alt };
    *p++ = { XKB_KEY_Alt_R, KeyCode_Alt };
    *p++ = { XKB_KEY_Super_L, KeyCode_Command };
    *p++ = { XKB_KEY_Super_R, KeyCode_Command };
    
    for (Key_Code k = KeyCode_F1; k <= KeyCode_F24; ++k){
        *p++ = { XKB_KEY_F1 + (k - KeyCode_F1), k };
    }
    
    for (Key_Code k = KeyCode_NumPad0; k <= KeyCode_NumPad9; ++k){
        *p++ = { XKB_KEY_KP_0 + (k - KeyCode_NumPad0), k };
    }
    
    *p++ = { XKB_KEY_KP_Multiply, KeyCode_NumPadStar };
    *p++ = { XKB_KEY_KP_Add, KeyCode_NumPadPlus };
    *p++ = { XKB_KEY_KP_Subtract, KeyCode_NumPadMinus };
    *p++ = { XKB_KEY_KP_Decimal, KeyCode_NumPadDot };
    *p++ = { XKB_KEY_KP_Delete, KeyCode_NumPadDot }; // seems to take precedence over Decimal...
    *p++ = { XKB_KEY_KP_Divide, KeyCode_NumPadSlash };
    *p++ = { XKB_KEY_KP_Enter, KeyCode_Return }; // NumPadEnter?
    
    const i32 table_size = (i32)(p - table);
    Assert(table_size < KEYSYM_TABLE_MAX);
    return(table_size);
}

// The code of a symbol, or 0 when the table has none.
internal Key_Code
keysym_find(const Keysym_Code* table, i32 count, u32 sym){
    Key_Code result = 0;
    for (i32 i = 0; i < count; i += 1){
        if (table[i].sym == sym){
            result = table[i].code;
            break;
        }
    }
    return(result);
}

// The code of one hardware key. sym is the symbol with no modifier held and
// shift_sym is the one with Shift held (have_shift is false when there is none).
// current is the code the key has so far. A symbol that the table has wins. Else
// the Shift symbol is tried (needed for e.g. Belgian number keys to bind). Else a
// key that has a symbol and no code takes the next extra code, up to KeyCode_Ex29.
internal Key_Code
keysym_resolve(const Keysym_Code* table, i32 count, u32 sym, b32 have_shift, u32 shift_sym,
               Key_Code current, Key_Code* next_extra){
    Key_Code result = current;
    Key_Code code = keysym_find(table, count, sym);
    if (code != 0){
        result = code;
    }
    else if (have_shift){
        code = keysym_find(table, count, shift_sym);
        if (code != 0){
            result = code;
        }
        else if (sym != KEYSYM_NONE && *next_extra <= KeyCode_Ex29 && current == 0){
            result = (*next_extra)++;
        }
    }
    return(result);
}

// The code of a key by its position, from its XKB key name (four characters, not
// ended by a zero when there are four). The alphanumeric keys have names like
// AE01: E is the row (from B to E) and 01 is the column (01 to 12). To print the
// names: setxkbmap -print | xkbcomp - - | xkbprint -label name - out.ps
// current is the code the key has so far; it is returned for a key with no
// position code, and a numpad key keeps it when it has one (laptops with numpad keys
// inside the normal ones, switched by NumLock).
internal Key_Code
keycode_from_key_name(const char* name, Key_Code current){
    #define K(k) glue(KeyCode_, k)
        static const u8 positional_keys[] = {
            K(1), K(2), K(3), K(4), K(5), K(6), K(7), K(8), K(9), K(0), K(Minus), K(Equal),
            K(Q), K(W), K(E), K(R), K(T), K(Y), K(U), K(I), K(O), K(P), K(LeftBracket), K(RightBracket),
            K(A), K(S), K(D), K(F), K(G), K(H), K(J), K(K), K(L), K(Semicolon), K(Quote), /*uk hash*/0,
            K(Z), K(X), K(C), K(V), K(B), K(N), K(M), K(Comma), K(Period), K(ForwardSlash), 0, 0
        };
    #undef K
    
    static const int ncols = 12;
    static const int nrows = 4;
    
    Key_Code result = current;
    
    if(name[0] == 'A' && name[1] >= 'B' && name[1] <= 'E') {
        int row = (nrows - 1) - (name[1] - 'B');
        int col = (name[2] - '0') * 10 + (name[3] - '0') - 1;
        
        if(row >= 0 && row < nrows && col >= 0 && col < ncols) {
            result = positional_keys[row * ncols + col];
        }
    }
    else if(name[0] == 'K' && name[1] == 'P' && name[2] >= '0' && name[2] <= '9' && !name[3]) {
        if(current == 0) {
            result = KeyCode_NumPad0 + name[2] - '0';
        }
    }
    else if(memcmp(name, "TLDE", 4) == 0) {
        result = KeyCode_Tick;
    }
    else if(memcmp(name, "BKSL", 4) == 0) {
        result = KeyCode_BackwardSlash;
    }
    else if(memcmp(name, "LSGT", 4) == 0) {
        // UK extra key between left shift and Z
        // it prints \ and | with shift. KeyCode_Backslash will be where UK # is.
        result = KeyCode_Ex0;
    }
    return(result);
}
