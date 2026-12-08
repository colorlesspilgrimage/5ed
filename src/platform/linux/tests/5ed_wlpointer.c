/*
5ed_wlpointer.c - A virtual pointer for the Wayland smoke tests.
*/

// Usage: wlpointer
// Reads commands from standard input, one per line, and stays connected until the end of
// the input, so the compositor keeps one pointer (the pointer of wlrctl is gone after each
// command, so a window has no time to see it). Needs a compositor with the wlroots virtual
// pointer protocol (sway). The commands:
//   move X Y     move the pointer to the position X, Y in the output (pixels)
//   press        press the left button
//   release      release it
//   click        press and release
//   rpress       press the right button, and rrelease releases it
//   sleep MS     wait
// The extent of the output is the first argument, WIDTH HEIGHT (default 1280 800).

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <wayland-client.h>
#include "wlr-virtual-pointer-unstable-v1-client-protocol.h"

static struct wl_seat* seat;
static struct zwlr_virtual_pointer_manager_v1* manager;

static void
registry_global(void* data, struct wl_registry* registry, uint32_t name, const char* interface, uint32_t version){
    (void)data;
    if (strcmp(interface, "wl_seat") == 0){
        seat = wl_registry_bind(registry, name, &wl_seat_interface, 1);
    }
    else if (strcmp(interface, "zwlr_virtual_pointer_manager_v1") == 0){
        manager = wl_registry_bind(registry, name, &zwlr_virtual_pointer_manager_v1_interface, version < 2?version:2);
    }
}

static void registry_remove(void* data, struct wl_registry* registry, uint32_t name){ (void)data; (void)registry; (void)name; }

static uint32_t
now_ms(void){
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return((uint32_t)(ts.tv_sec*1000 + ts.tv_nsec/1000000));
}

int
main(int argc, char** argv){
    unsigned width = (argc > 2)?(unsigned)atoi(argv[1]):1280;
    unsigned height = (argc > 2)?(unsigned)atoi(argv[2]):800;
    struct wl_display* display = wl_display_connect(0);
    if (display == 0){
        fprintf(stderr, "wlpointer: no Wayland display\n");
        return 1;
    }
    struct wl_registry* registry = wl_display_get_registry(display);
    static const struct wl_registry_listener listener = { registry_global, registry_remove };
    wl_registry_add_listener(registry, &listener, 0);
    wl_display_roundtrip(display);
    if (manager == 0){
        fprintf(stderr, "wlpointer: the compositor has no virtual pointer protocol\n");
        return 77;
    }
    struct zwlr_virtual_pointer_v1* pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, seat);
    wl_display_roundtrip(display);
    
    char line[256];
    while (fgets(line, sizeof(line), stdin) != 0){
        unsigned x = 0, y = 0, ms = 0;
        if (sscanf(line, "move %u %u", &x, &y) == 2){
            zwlr_virtual_pointer_v1_motion_absolute(pointer, now_ms(), x, y, width, height);
            zwlr_virtual_pointer_v1_frame(pointer);
        }
        else if (strncmp(line, "press", 5) == 0 || strncmp(line, "release", 7) == 0 || strncmp(line, "click", 5) == 0 ||
                 strncmp(line, "rpress", 6) == 0 || strncmp(line, "rrelease", 8) == 0){
            uint32_t button = (line[0] == 'r' && line[1] != 'e')?0x111:0x110;
            if (strncmp(line, "release", 7) == 0 || strncmp(line, "rrelease", 8) == 0){
                zwlr_virtual_pointer_v1_button(pointer, now_ms(), button, WL_POINTER_BUTTON_STATE_RELEASED);
                zwlr_virtual_pointer_v1_frame(pointer);
            }
            else{
                zwlr_virtual_pointer_v1_button(pointer, now_ms(), button, WL_POINTER_BUTTON_STATE_PRESSED);
                zwlr_virtual_pointer_v1_frame(pointer);
                if (strncmp(line, "click", 5) == 0){
                    wl_display_roundtrip(display);
                    usleep(50000);
                    zwlr_virtual_pointer_v1_button(pointer, now_ms(), button, WL_POINTER_BUTTON_STATE_RELEASED);
                    zwlr_virtual_pointer_v1_frame(pointer);
                }
            }
        }
        else if (sscanf(line, "sleep %u", &ms) == 1){
            wl_display_roundtrip(display);
            usleep(ms*1000);
        }
        wl_display_roundtrip(display);
    }
    zwlr_virtual_pointer_v1_destroy(pointer);
    wl_display_roundtrip(display);
    wl_display_disconnect(display);
    return 0;
}
