/*
5ed_keysym_test.cpp - Test of the key symbol and key name tables (src/platform/linux/linux_5ed_keysym.cpp).
*/

// Usage: test_keysym
// The tables map key symbols (the values of xkbcommon) and XKB key names to Key_Code. They need
// no display, so this test runs them on known symbols and names: the language table, the physical
// table, a key that needs its Shift symbol, the extra codes for unknown keys and the position names.

#include "base/5ed_base.cpp"
#include <stdio.h>
#include <string.h>

// The base wants these from the platform. Nothing in this test calls them.
void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

#include "platform/linux/linux_5ed_keysym.cpp"

global i32 failures = 0;
global i32 checks = 0;

#define CHECK(cond, ...) do{ \
checks += 1; \
if (!(cond)){ \
failures += 1; \
printf("FAIL: %s:%d: %s: ", __FILE__, __LINE__, #cond); \
printf(__VA_ARGS__); \
printf("\n"); \
} } while(0)

function void
test_language_table(void){
    Keysym_Code table[KEYSYM_TABLE_MAX];
    i32 count = keysym_table_build(table, true);
    CHECK(count > 100 && count < KEYSYM_TABLE_MAX, "count %d", count);
    CHECK(keysym_find(table, count, XKB_KEY_a) == KeyCode_A, "a");
    CHECK(keysym_find(table, count, XKB_KEY_A) == KeyCode_A, "A");
    CHECK(keysym_find(table, count, XKB_KEY_z) == KeyCode_Z, "z");
    CHECK(keysym_find(table, count, XKB_KEY_0) == KeyCode_0, "0");
    CHECK(keysym_find(table, count, XKB_KEY_9) == KeyCode_9, "9");
    CHECK(keysym_find(table, count, XKB_KEY_grave) == KeyCode_Tick, "grave");
    CHECK(keysym_find(table, count, XKB_KEY_minus) == KeyCode_Minus, "minus");
    CHECK(keysym_find(table, count, XKB_KEY_backslash) == KeyCode_BackwardSlash, "backslash");
    CHECK(keysym_find(table, count, XKB_KEY_space) == KeyCode_Space, "space");
    CHECK(keysym_find(table, count, XKB_KEY_Return) == KeyCode_Return, "Return");
    CHECK(keysym_find(table, count, XKB_KEY_KP_Enter) == KeyCode_Return, "KP_Enter");
    CHECK(keysym_find(table, count, XKB_KEY_Page_Down) == KeyCode_PageDown, "Page_Down");
    CHECK(keysym_find(table, count, XKB_KEY_F1) == KeyCode_F1, "F1");
    CHECK(keysym_find(table, count, XKB_KEY_F12) == KeyCode_F12, "F12");
    CHECK(keysym_find(table, count, XKB_KEY_F24) == KeyCode_F24, "F24");
    CHECK(keysym_find(table, count, XKB_KEY_KP_0) == KeyCode_NumPad0, "KP_0");
    CHECK(keysym_find(table, count, XKB_KEY_KP_7) == KeyCode_NumPad7, "KP_7");
    CHECK(keysym_find(table, count, XKB_KEY_KP_Decimal) == KeyCode_NumPadDot, "KP_Decimal");
    CHECK(keysym_find(table, count, XKB_KEY_KP_Delete) == KeyCode_NumPadDot, "KP_Delete");
    CHECK(keysym_find(table, count, XKB_KEY_KP_Divide) == KeyCode_NumPadSlash, "KP_Divide");
    CHECK(keysym_find(table, count, XKB_KEY_Shift_L) == KeyCode_Shift, "Shift_L");
    CHECK(keysym_find(table, count, XKB_KEY_Shift_R) == KeyCode_Shift, "Shift_R");
    CHECK(keysym_find(table, count, XKB_KEY_Control_R) == KeyCode_Control, "Control_R");
    CHECK(keysym_find(table, count, XKB_KEY_Alt_L) == KeyCode_Alt, "Alt_L");
    CHECK(keysym_find(table, count, XKB_KEY_Super_R) == KeyCode_Command, "Super_R");
    CHECK(keysym_find(table, count, XKB_KEY_eacute) == 0, "eacute is not in the table");
    CHECK(keysym_find(table, count, KEYSYM_NONE) == 0, "KEYSYM_NONE");
    // Every entry has a code, and no symbol is in the table twice with different codes.
    for (i32 i = 0; i < count; i += 1){
        CHECK(table[i].code != 0, "entry %d has no code", i);
        CHECK(keysym_find(table, count, table[i].sym) == table[i].code, "symbol 0x%x is in the table twice", table[i].sym);
    }
}

function void
test_physical_table(void){
    // The physical table has no letters, digits or punctuation: they come from the position.
    Keysym_Code table[KEYSYM_TABLE_MAX];
    i32 count = keysym_table_build(table, false);
    CHECK(keysym_find(table, count, XKB_KEY_a) == 0, "a is not in the physical table");
    CHECK(keysym_find(table, count, XKB_KEY_0) == 0, "0 is not in the physical table");
    CHECK(keysym_find(table, count, XKB_KEY_grave) == 0, "grave is not in the physical table");
    CHECK(keysym_find(table, count, XKB_KEY_space) == KeyCode_Space, "space");
    CHECK(keysym_find(table, count, XKB_KEY_F5) == KeyCode_F5, "F5");
    CHECK(keysym_find(table, count, XKB_KEY_Escape) == KeyCode_Escape, "Escape");
    Keysym_Code language[KEYSYM_TABLE_MAX];
    i32 language_count = keysym_table_build(language, true);
    CHECK(language_count > count, "the language table is the larger: %d and %d", language_count, count);
}

function void
test_resolve(void){
    Keysym_Code table[KEYSYM_TABLE_MAX];
    i32 count = keysym_table_build(table, true);
    Key_Code next_extra = KeyCode_Ex1;
    // A symbol of the table wins, even over a code the key has.
    CHECK(keysym_resolve(table, count, XKB_KEY_q, true, XKB_KEY_Q, 0, &next_extra) == KeyCode_Q, "q");
    CHECK(keysym_resolve(table, count, XKB_KEY_q, false, 0, KeyCode_Space, &next_extra) == KeyCode_Q, "q without shift");
    CHECK(next_extra == KeyCode_Ex1, "no extra was used");
    // A key whose plain symbol is unknown takes its Shift symbol: on a Belgian layout the
    // number row gives ampersand, eacute, quotedbl and so on, and 1, 2, 3 with Shift.
    CHECK(keysym_resolve(table, count, XKB_KEY_ampersand, true, XKB_KEY_1, 0, &next_extra) == KeyCode_1, "belgian 1");
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, true, XKB_KEY_2, 0, &next_extra) == KeyCode_2, "belgian 2");
    CHECK(next_extra == KeyCode_Ex1, "no extra was used for the Shift symbols");
    // With no Shift symbol the key keeps its code.
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, false, 0, 0, &next_extra) == 0, "no shift symbol");
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, false, 0, KeyCode_Home, &next_extra) == KeyCode_Home, "no shift symbol, has a code");
    CHECK(next_extra == KeyCode_Ex1, "no extra for a key with no Shift symbol");
    // An unknown key takes the next extra code, once, in order.
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, true, XKB_KEY_Eacute, 0, &next_extra) == KeyCode_Ex1, "first extra");
    CHECK(keysym_resolve(table, count, XKB_KEY_aacute, true, XKB_KEY_Aacute, 0, &next_extra) == KeyCode_Ex2, "second extra");
    CHECK(next_extra == KeyCode_Ex3, "next extra %d", next_extra);
    // A key with a code does not take an extra code, and a key with no symbol takes none.
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, true, XKB_KEY_Eacute, KeyCode_Home, &next_extra) == KeyCode_Home, "has a code");
    CHECK(keysym_resolve(table, count, KEYSYM_NONE, true, KEYSYM_NONE, 0, &next_extra) == 0, "no symbol");
    CHECK(next_extra == KeyCode_Ex3, "extras unchanged");
    // The extras run out after Ex29.
    next_extra = KeyCode_Ex29;
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, true, XKB_KEY_Eacute, 0, &next_extra) == KeyCode_Ex29, "last extra");
    CHECK(keysym_resolve(table, count, XKB_KEY_eacute, true, XKB_KEY_Eacute, 0, &next_extra) == 0, "no extra left");
}

function void
test_key_names(void){
    // Rows: E is the number row (1 2 3 ...), D is Q W E ..., C is A S D ..., B is Z X C ...
    CHECK(keycode_from_key_name("AE01", 0) == KeyCode_1, "AE01");
    CHECK(keycode_from_key_name("AE10", 0) == KeyCode_0, "AE10");
    CHECK(keycode_from_key_name("AE11", 0) == KeyCode_Minus, "AE11");
    CHECK(keycode_from_key_name("AE12", 0) == KeyCode_Equal, "AE12");
    CHECK(keycode_from_key_name("AD01", 0) == KeyCode_Q, "AD01");
    CHECK(keycode_from_key_name("AD10", 0) == KeyCode_P, "AD10");
    CHECK(keycode_from_key_name("AD11", 0) == KeyCode_LeftBracket, "AD11");
    CHECK(keycode_from_key_name("AD12", 0) == KeyCode_RightBracket, "AD12");
    CHECK(keycode_from_key_name("AC01", 0) == KeyCode_A, "AC01");
    CHECK(keycode_from_key_name("AC09", 0) == KeyCode_L, "AC09");
    CHECK(keycode_from_key_name("AC10", 0) == KeyCode_Semicolon, "AC10");
    CHECK(keycode_from_key_name("AC11", 0) == KeyCode_Quote, "AC11");
    CHECK(keycode_from_key_name("AB01", 0) == KeyCode_Z, "AB01");
    CHECK(keycode_from_key_name("AB07", 0) == KeyCode_M, "AB07");
    CHECK(keycode_from_key_name("AB08", 0) == KeyCode_Comma, "AB08");
    CHECK(keycode_from_key_name("AB10", 0) == KeyCode_ForwardSlash, "AB10");
    // The UK hash key and the places with no key have no code, and the position
    // codes overwrite what the label found.
    CHECK(keycode_from_key_name("AC12", KeyCode_Home) == 0, "AC12 has no code");
    CHECK(keycode_from_key_name("AB11", KeyCode_Home) == 0, "AB11 has no code");
    CHECK(keycode_from_key_name("AE01", KeyCode_Home) == KeyCode_1, "AE01 overwrites");
    // Names outside the grid keep the code the key has.
    CHECK(keycode_from_key_name("AE13", KeyCode_Home) == KeyCode_Home, "AE13");
    CHECK(keycode_from_key_name("AA01", KeyCode_Home) == KeyCode_Home, "AA01");
    CHECK(keycode_from_key_name("AF01", KeyCode_Home) == KeyCode_Home, "AF01");
    CHECK(keycode_from_key_name("SPCE", KeyCode_Space) == KeyCode_Space, "SPCE");
    CHECK(keycode_from_key_name("RTRN", 0) == 0, "RTRN");
    // Special keys.
    CHECK(keycode_from_key_name("TLDE", 0) == KeyCode_Tick, "TLDE");
    CHECK(keycode_from_key_name("BKSL", 0) == KeyCode_BackwardSlash, "BKSL");
    CHECK(keycode_from_key_name("LSGT", 0) == KeyCode_Ex0, "LSGT");
    // The numpad: a key that has a code keeps it.
    CHECK(keycode_from_key_name("KP0\0", 0) == KeyCode_NumPad0, "KP0");
    CHECK(keycode_from_key_name("KP9\0", 0) == KeyCode_NumPad9, "KP9");
    CHECK(keycode_from_key_name("KP5\0", KeyCode_Home) == KeyCode_Home, "KP5 keeps the code");
    CHECK(keycode_from_key_name("KPDL", 0) == 0, "KPDL");
}

int
main(void){
    test_language_table();
    test_physical_table();
    test_resolve();
    test_key_names();
    if (failures == 0){
        printf("PASS: keysym tables (%d checks)\n", checks);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", failures, checks);
    return(1);
}
