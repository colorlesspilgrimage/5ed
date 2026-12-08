// Linux platform layer: the key tables from an xkbcommon keymap.
//
// The Wayland backend gets its keymap from the compositor. This file builds the
// same two Key_Code tables that the X11 backend builds from XKB (see
// linux_5ed_keysym.cpp for the rules): one by the label of the key (language) and
// one by its position (physical). It needs no display. test_xkb tests it with
// keymaps made from rule names.

// A hardware key code of xkbcommon is the evdev code plus 8. It is 8 bits.
#define XKB_KEY_TABLE_SIZE 256

// Fills both tables for the keymap in the layout (group) that state has.
internal void
xkb_build_key_tables(struct xkb_keymap* keymap, struct xkb_state* state, Key_Code* physical, Key_Code* language){
    block_zero(physical, sizeof(Key_Code)*XKB_KEY_TABLE_SIZE);
    block_zero(language, sizeof(Key_Code)*XKB_KEY_TABLE_SIZE);
    
    xkb_keycode_t min_key = xkb_keymap_min_keycode(keymap);
    xkb_keycode_t max_key = xkb_keymap_max_keycode(keymap);
    if (max_key >= XKB_KEY_TABLE_SIZE){
        max_key = XKB_KEY_TABLE_SIZE - 1;
    }
    
    for (i32 pass = 0; pass < 2; pass += 1){
        Key_Code* table = (pass == 0)?physical:language;
        b32 by_language = (pass == 1);
        Keysym_Code sym_table[KEYSYM_TABLE_MAX];
        i32 table_size = keysym_table_build(sym_table, by_language);
        Key_Code next_extra = KeyCode_Ex1;
        
        for (xkb_keycode_t key = min_key; key <= max_key; key += 1){
            xkb_layout_index_t layout = xkb_state_key_get_layout(state, key);
            const xkb_keysym_t* syms = 0;
            // The symbol with no modifier held.
            if (xkb_keymap_key_get_syms_by_level(keymap, key, layout, 0, &syms) < 1){
                continue;
            }
            u32 sym = syms[0];
            // The symbol with Shift held (needed for e.g. Belgian numbers to bind). A key
            // with one level has the same symbol with Shift.
            u32 shift_sym = sym;
            if (xkb_keymap_num_levels_for_key(keymap, key, layout) > 1){
                const xkb_keysym_t* shift_syms = 0;
                if (xkb_keymap_key_get_syms_by_level(keymap, key, layout, 1, &shift_syms) >= 1){
                    shift_sym = shift_syms[0];
                }
            }
            table[key] = keysym_resolve(sym_table, table_size, sym, true, shift_sym, table[key], &next_extra);
        }
        
        if (!by_language){
            // The other keys by their position. A key name is four characters at most.
            for (xkb_keycode_t key = min_key; key <= max_key; key += 1){
                const char* name = xkb_keymap_key_get_name(keymap, key);
                if (name == 0){
                    continue;
                }
                char padded[4] = {};
                for (i32 i = 0; i < 4 && name[i] != 0; i += 1){
                    padded[i] = name[i];
                }
                table[key] = keycode_from_key_name(padded, table[key]);
            }
        }
    }
}
