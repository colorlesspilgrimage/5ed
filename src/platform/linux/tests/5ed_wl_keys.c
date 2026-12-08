/*
5ed_wl_keys.c - Sends keys and pointer events to a Wayland compositor for the GUI smoke test.
*/

// Usage: wl_keys [-o WIDTHxHEIGHT] <action>...
// An action is a key name, or modifiers joined to a name with '+'. Examples:
//   Z   ctrl+s   alt+F4   Return   ctrl+shift+s
// "type:text" types the characters of text (letters, digits, space, _ . / -).
// "mouse:move:X,Y" moves the pointer to the position X,Y of the output. "mouse:down:N",
// "mouse:up:N" and "mouse:click:N" press, release and click button N (1 left, 2 middle,
// 3 right). "mouse:wheel:up" and "mouse:wheel:down" turn the wheel one step.
// "mouse:double:N" and "mouse:triple:N" click quickly two and three times.
// "hold:shift" (or ctrl, alt) presses a modifier and keeps it down, until "release:shift".
// "sleep:MS" waits.
// The name is an xkb key symbol name. The modifiers are ctrl, alt, shift and super. The tool
// waits 150 ms between actions. The keys go to the window that has the keyboard focus, so the
// caller waits until the window is up. The size of the output (default 1280x800) is the extent
// of the pointer positions.
// It makes one virtual keyboard (the keymap of the default xkb rules, as XKB_DEFAULT_* set
// them) and one virtual pointer, so it needs the protocols of wlroots: sway has them.
// Exit status: 0, 1 on an error, 77 when the compositor lacks the protocols.

#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <sys/mman.h>
#include <xkbcommon/xkbcommon.h>
#include <wayland-client.h>
#include <virtual-keyboard-unstable-v1-client-protocol.h>
#include <wlr-virtual-pointer-unstable-v1-client-protocol.h>

static struct wl_display* display;
static struct wl_seat* seat;
static struct zwp_virtual_keyboard_manager_v1* keyboard_manager;
static struct zwlr_virtual_pointer_manager_v1* pointer_manager;
static struct zwp_virtual_keyboard_v1* keyboard;
static struct zwlr_virtual_pointer_v1* pointer;
static struct xkb_context* context;
static struct xkb_keymap* keymap;
static struct xkb_state* state;
static unsigned out_width = 1280;
static unsigned out_height = 800;

static void
registry_global(void* data, struct wl_registry* registry, uint32_t name, const char* interface, uint32_t version){
    (void)data;
    if (strcmp(interface, "wl_seat") == 0 && seat == 0){
        seat = wl_registry_bind(registry, name, &wl_seat_interface, 1);
    }
    else if (strcmp(interface, "zwp_virtual_keyboard_manager_v1") == 0){
        keyboard_manager = wl_registry_bind(registry, name, &zwp_virtual_keyboard_manager_v1_interface, 1);
    }
    else if (strcmp(interface, "zwlr_virtual_pointer_manager_v1") == 0){
        pointer_manager = wl_registry_bind(registry, name, &zwlr_virtual_pointer_manager_v1_interface, version < 2?version:2);
    }
}

static void registry_remove(void* data, struct wl_registry* registry, uint32_t name){ (void)data; (void)registry; (void)name; }

static uint32_t
now_ms(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return((uint32_t)(ts.tv_sec*1000 + ts.tv_nsec/1000000));
}

static void
flush(void){
    wl_display_roundtrip(display);
}

// Sends the modifier state that the local xkb state has after a key.
static void
send_modifiers(void){
    zwp_virtual_keyboard_v1_modifiers(keyboard,
        xkb_state_serialize_mods(state, XKB_STATE_MODS_DEPRESSED),
        xkb_state_serialize_mods(state, XKB_STATE_MODS_LATCHED),
        xkb_state_serialize_mods(state, XKB_STATE_MODS_LOCKED),
        xkb_state_serialize_layout(state, XKB_STATE_LAYOUT_EFFECTIVE));
}

// Presses or releases a key (an xkb key code, the evdev code plus 8).
static void
press(xkb_keycode_t code, int down){
    zwp_virtual_keyboard_v1_key(keyboard, now_ms(), code - 8,
        down?WL_KEYBOARD_KEY_STATE_PRESSED:WL_KEYBOARD_KEY_STATE_RELEASED);
    xkb_state_update_key(state, code, down?XKB_KEY_DOWN:XKB_KEY_UP);
    send_modifiers();
    flush();
}

// Finds the key that makes the symbol. level is 0 (no Shift) or 1 (Shift).
static xkb_keycode_t
find_key(xkb_keysym_t sym, int* level){
    xkb_keycode_t min = xkb_keymap_min_keycode(keymap);
    xkb_keycode_t max = xkb_keymap_max_keycode(keymap);
    for (int wanted = 0; wanted < 2; wanted += 1){
        for (xkb_keycode_t code = min; code <= max; code += 1){
            const xkb_keysym_t* syms = 0;
            int count = xkb_keymap_key_get_syms_by_level(keymap, code, 0, (xkb_level_index_t)wanted, &syms);
            if (count == 1 && syms[0] == sym){
                *level = wanted;
                return(code);
            }
        }
    }
    return(XKB_KEYCODE_INVALID);
}

static xkb_keycode_t
modifier_key(const char* name){
    const char* sym_name = 0;
    if (strcmp(name, "ctrl") == 0){ sym_name = "Control_L"; }
    else if (strcmp(name, "alt") == 0){ sym_name = "Alt_L"; }
    else if (strcmp(name, "shift") == 0){ sym_name = "Shift_L"; }
    else if (strcmp(name, "super") == 0){ sym_name = "Super_L"; }
    else{
        fprintf(stderr, "wl_keys: unknown modifier '%s'\n", name);
        return(XKB_KEYCODE_INVALID);
    }
    int level = 0;
    xkb_keycode_t code = find_key(xkb_keysym_from_name(sym_name, XKB_KEYSYM_NO_FLAGS), &level);
    if (code == XKB_KEYCODE_INVALID){
        fprintf(stderr, "wl_keys: the keymap has no %s key\n", sym_name);
    }
    return(code);
}

static int send_action(char* spec);

// Types a string, one key per character.
static int
send_text(const char* text){
    for (const char* c = text; *c != 0; c += 1){
        char name[2] = {*c, 0};
        const char* key = name;
        if (*c == ' '){ key = "space"; }
        else if (*c == '_'){ key = "underscore"; }
        else if (*c == '.'){ key = "period"; }
        else if (*c == '/'){ key = "slash"; }
        else if (*c == '-'){ key = "minus"; }
        char copy[32];
        snprintf(copy, sizeof(copy), "%s", key);
        if (send_action(copy) != 0){
            return(1);
        }
        usleep(40*1000);
    }
    return(0);
}

static void
pointer_button(uint32_t button, int down){
    zwlr_virtual_pointer_v1_button(pointer, now_ms(), button, down?WL_POINTER_BUTTON_STATE_PRESSED:WL_POINTER_BUTTON_STATE_RELEASED);
    zwlr_virtual_pointer_v1_frame(pointer);
    flush();
}

static int
send_mouse(char* spec){
    char* what = spec + 6;
    if (strncmp(what, "move:", 5) == 0){
        int x = 0;
        int y = 0;
        if (sscanf(what + 5, "%d,%d", &x, &y) != 2){
            fprintf(stderr, "wl_keys: bad position in '%s'\n", spec);
            return(1);
        }
        zwlr_virtual_pointer_v1_motion_absolute(pointer, now_ms(), (uint32_t)x, (uint32_t)y, out_width, out_height);
        zwlr_virtual_pointer_v1_frame(pointer);
        flush();
        return(0);
    }
    if (strncmp(what, "wheel:", 6) == 0){
        // One notch: 15 units of scroll and one discrete step. Up is negative.
        int up = (strcmp(what + 6, "up") == 0);
        zwlr_virtual_pointer_v1_axis_source(pointer, WL_POINTER_AXIS_SOURCE_WHEEL);
        zwlr_virtual_pointer_v1_axis_discrete(pointer, now_ms(), WL_POINTER_AXIS_VERTICAL_SCROLL,
                                              wl_fixed_from_int(up?-15:15), up?-1:1);
        zwlr_virtual_pointer_v1_frame(pointer);
        flush();
        return(0);
    }
    int clicks = 0;
    int down = 0;
    int up = 0;
    char* number = 0;
    if (strncmp(what, "down:", 5) == 0){ down = 1; number = what + 5; }
    else if (strncmp(what, "up:", 3) == 0){ up = 1; number = what + 3; }
    else if (strncmp(what, "click:", 6) == 0){ clicks = 1; number = what + 6; }
    else if (strncmp(what, "double:", 7) == 0){ clicks = 2; number = what + 7; }
    else if (strncmp(what, "triple:", 7) == 0){ clicks = 3; number = what + 7; }
    if (number == 0 || atoi(number) < 1 || atoi(number) > 3){
        fprintf(stderr, "wl_keys: bad mouse action '%s'\n", spec);
        return(1);
    }
    // Linux button codes: BTN_LEFT 0x110, BTN_RIGHT 0x111, BTN_MIDDLE 0x112.
    static const uint32_t buttons[3] = {0x110, 0x112, 0x111};
    uint32_t button = buttons[atoi(number) - 1];
    if (down){ pointer_button(button, 1); }
    if (up){ pointer_button(button, 0); }
    for (int i = 0; i < clicks; i += 1){
        pointer_button(button, 1);
        usleep(40*1000);
        pointer_button(button, 0);
        usleep(40*1000);
    }
    return(0);
}

static int
send_hold(char* spec, int down){
    xkb_keycode_t code = modifier_key(spec + (down?5:8));
    if (code == XKB_KEYCODE_INVALID){
        return(1);
    }
    press(code, down);
    return(0);
}

static int
send_action(char* spec){
    if (strncmp(spec, "hold:", 5) == 0){
        return(send_hold(spec, 1));
    }
    if (strncmp(spec, "release:", 8) == 0){
        return(send_hold(spec, 0));
    }
    if (strncmp(spec, "mouse:", 6) == 0){
        return(send_mouse(spec));
    }
    if (strncmp(spec, "type:", 5) == 0){
        return(send_text(spec + 5));
    }
    if (strncmp(spec, "sleep:", 6) == 0){
        flush();
        usleep((useconds_t)atoi(spec + 6)*1000);
        return(0);
    }
    xkb_keycode_t mods[4] = {};
    int mod_count = 0;
    char* name = spec;
    for (;;){
        char* plus = strchr(name, '+');
        if (plus == 0 || plus[1] == 0){
            break;
        }
        *plus = 0;
        xkb_keycode_t code = modifier_key(name);
        if (code == XKB_KEYCODE_INVALID){
            return(1);
        }
        if (mod_count < 4){
            mods[mod_count++] = code;
        }
        name = plus + 1;
    }
    xkb_keysym_t sym = xkb_keysym_from_name(name, XKB_KEYSYM_NO_FLAGS);
    if (sym == XKB_KEY_NoSymbol){
        fprintf(stderr, "wl_keys: unknown key '%s'\n", name);
        return(1);
    }
    int level = 0;
    xkb_keycode_t code = find_key(sym, &level);
    if (code == XKB_KEYCODE_INVALID){
        fprintf(stderr, "wl_keys: key '%s' has no key code\n", name);
        return(1);
    }
    // A symbol on the shifted level of its key (for example Z or underscore) needs Shift.
    int level_one = (level == 1);
    int level_one_shift = 0;
    xkb_keycode_t shift = 0;
    if (level_one){
        int unused = 0;
        shift = find_key(xkb_keysym_from_name("Shift_L", XKB_KEYSYM_NO_FLAGS), &unused);
        level_one_shift = 1;
    }
    for (int i = 0; i < mod_count; i += 1){
        press(mods[i], 1);
    }
    if (level_one_shift){
        press(shift, 1);
    }
    press(code, 1);
    press(code, 0);
    if (level_one_shift){
        press(shift, 0);
    }
    for (int i = mod_count - 1; i >= 0; i -= 1){
        press(mods[i], 0);
    }
    return(0);
}

int
main(int argc, char** argv){
    int first = 1;
    if (argc > 2 && strcmp(argv[1], "-o") == 0){
        if (sscanf(argv[2], "%ux%u", &out_width, &out_height) != 2){
            fprintf(stderr, "wl_keys: bad output size '%s'\n", argv[2]);
            return(1);
        }
        first = 3;
    }
    display = wl_display_connect(0);
    if (display == 0){
        fprintf(stderr, "wl_keys: cannot connect to a Wayland display\n");
        return(1);
    }
    struct wl_registry* registry = wl_display_get_registry(display);
    static const struct wl_registry_listener listener = { registry_global, registry_remove };
    wl_registry_add_listener(registry, &listener, 0);
    wl_display_roundtrip(display);
    if (seat == 0 || keyboard_manager == 0 || pointer_manager == 0){
        fprintf(stderr, "wl_keys: the compositor has no virtual keyboard or pointer protocol\n");
        return(77);
    }
    context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    struct xkb_rule_names names = {};
    keymap = xkb_keymap_new_from_names(context, &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
    if (keymap == 0){
        fprintf(stderr, "wl_keys: cannot make the keymap\n");
        return(1);
    }
    state = xkb_state_new(keymap);
    char* text = xkb_keymap_get_as_string(keymap, XKB_KEYMAP_FORMAT_TEXT_V1);
    size_t size = strlen(text) + 1;
    int fd = memfd_create("wl_keys-keymap", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, (off_t)size) != 0){
        fprintf(stderr, "wl_keys: cannot make the keymap file\n");
        return(1);
    }
    void* map = mmap(0, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    memcpy(map, text, size);
    munmap(map, size);
    free(text);
    keyboard = zwp_virtual_keyboard_manager_v1_create_virtual_keyboard(keyboard_manager, seat);
    zwp_virtual_keyboard_v1_keymap(keyboard, WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1, fd, (uint32_t)size);
    close(fd);
    pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(pointer_manager, seat);
    flush();
    // The window sees the new keyboard in the seat. Give it a moment to ask for the keymap.
    usleep(200*1000);
    flush();
    for (int i = first; i < argc; i += 1){
        if (send_action(argv[i]) != 0){
            return(1);
        }
        usleep(150*1000);
    }
    flush();
    // Let the compositor deliver the last events before the keyboard goes away.
    usleep(100*1000);
    zwp_virtual_keyboard_v1_destroy(keyboard);
    zwlr_virtual_pointer_v1_destroy(pointer);
    flush();
    wl_display_disconnect(display);
    return(0);
}

// BOTTOM
