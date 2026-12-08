/*
5ed_xkb_test.cpp - Test of the key tables from an xkbcommon keymap (src/platform/linux/linux_5ed_xkb.cpp).
*/

// Usage: test_xkb
// Builds keymaps from rule names (us, de, fr) with no compositor and checks the two tables: the physical
// table by key position and the language table by key label. Needs the xkb data files
// (xkb-data, normally /usr/share/X11/xkb). The test is skipped, and passes, when they are missing.

#include "base/5ed_base.cpp"
#include <stdio.h>
#include <string.h>
#include <xkbcommon/xkbcommon.h>

// The base wants these from the platform. Nothing in this test calls them.
void system_mutex_acquire(Plat_Handle){}
void system_mutex_release(Plat_Handle){}
void* system_memory_allocate(u64, String_Const_u8){ return(0); }
void system_memory_free(void*, u64){}

#include "platform/linux/linux_5ed_keysym.cpp"
#include "platform/linux/linux_5ed_xkb.cpp"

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

// Linux evdev key codes (input-event-codes.h). The xkb key code is the evdev code plus 8.
#define EV_KEY_Q 16
#define EV_KEY_W 17
#define EV_KEY_A 30
#define EV_KEY_Z 44
#define EV_KEY_Y_US 21
#define EV_KEY_SPACE 57
#define EV_KEY_ENTER 28
#define EV_KEY_ESC 1
#define EV_KEY_F1 59
#define EV_KEY_LEFT 105

function b32
make_tables(xkb_context* context, const char* layout, Key_Code* physical, Key_Code* language){
    struct xkb_rule_names names = {};
    names.layout = layout;
    xkb_keymap* keymap = xkb_keymap_new_from_names(context, &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
    if (keymap == 0){
        return(false);
    }
    xkb_state* state = xkb_state_new(keymap);
    xkb_build_key_tables(keymap, state, physical, language);
    xkb_state_unref(state);
    xkb_keymap_unref(keymap);
    return(true);
}

function void
test_layout(xkb_context* context, const char* layout, Key_Code expect_physical_z, Key_Code expect_language_q){
    Key_Code physical[XKB_KEY_TABLE_SIZE];
    Key_Code language[XKB_KEY_TABLE_SIZE];
    b32 ok = make_tables(context, layout, physical, language);
    CHECK(ok, "keymap %s", layout);
    if (!ok){
        return;
    }
    // Keys that are the same on every layout.
    CHECK(physical[EV_KEY_SPACE + 8] == KeyCode_Space, "%s space", layout);
    CHECK(language[EV_KEY_SPACE + 8] == KeyCode_Space, "%s space", layout);
    CHECK(physical[EV_KEY_ENTER + 8] == KeyCode_Return, "%s return", layout);
    CHECK(physical[EV_KEY_ESC + 8] == KeyCode_Escape, "%s escape", layout);
    CHECK(language[EV_KEY_F1 + 8] == KeyCode_F1, "%s F1", layout);
    CHECK(language[EV_KEY_LEFT + 8] == KeyCode_Left, "%s left", layout);
    // The key at the US position of Z, and the key that has the label Q.
    CHECK(physical[EV_KEY_Z + 8] == expect_physical_z, "%s physical z: %d", layout, (i32)physical[EV_KEY_Z + 8]);
    CHECK(language[EV_KEY_Q + 8] == expect_language_q, "%s language q: %d", layout, (i32)language[EV_KEY_Q + 8]);
    // Nothing is mapped past the last hardware key code.
    CHECK(physical[0] == 0 && language[0] == 0, "%s key 0", layout);
}

int
main(void){
    xkb_context* context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    if (context == 0){
        printf("skipped: no xkb context\n");
        return(0);
    }
    Key_Code probe_a[XKB_KEY_TABLE_SIZE];
    Key_Code probe_b[XKB_KEY_TABLE_SIZE];
    if (!make_tables(context, "us", probe_a, probe_b)){
        printf("skipped: no xkb data files\n");
        xkb_context_unref(context);
        return(0);
    }
    
    // us: the labels are the positions.
    CHECK(probe_a[EV_KEY_A + 8] == KeyCode_A, "us physical a");
    CHECK(probe_b[EV_KEY_A + 8] == KeyCode_A, "us language a");
    CHECK(probe_a[EV_KEY_Q + 8] == KeyCode_Q, "us physical q");
    CHECK(probe_b[EV_KEY_W + 8] == KeyCode_W, "us language w");
    test_layout(context, "us", KeyCode_Z, KeyCode_Q);
    // de: the key at the position of US Y has the label Z, and the position of US Z has the label Y.
    // The physical table keeps the position, the language table follows the label.
    test_layout(context, "de", KeyCode_Z, KeyCode_Q);
    Key_Code physical[XKB_KEY_TABLE_SIZE];
    Key_Code language[XKB_KEY_TABLE_SIZE];
    if (make_tables(context, "de", physical, language)){
        CHECK(physical[EV_KEY_Y_US + 8] == KeyCode_Y, "de physical y position");
        CHECK(language[EV_KEY_Y_US + 8] == KeyCode_Z, "de language label z at the US y position");
        CHECK(language[EV_KEY_Z + 8] == KeyCode_Y, "de language label y at the US z position");
    }
    // fr: the keys A and Q (and Z and W) swap places the same way.
    if (make_tables(context, "fr", physical, language)){
        CHECK(physical[EV_KEY_A + 8] == KeyCode_A, "fr physical a position");
        CHECK(language[EV_KEY_A + 8] == KeyCode_Q, "fr language label q at the US a position");
        CHECK(language[EV_KEY_Q + 8] == KeyCode_A, "fr language label a at the US q position");
    }
    
    xkb_context_unref(context);
    if (failures == 0){
        printf("PASS: xkb tables (%d checks)\n", checks);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", failures, checks);
    return(1);
}
