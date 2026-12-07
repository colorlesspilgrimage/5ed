/*
5ed_xtest_keys.cpp - Sends key presses to the X server with the XTEST extension.
*/

// TOP

// Usage: xtest_keys <key>...
// A key is a name, or modifiers joined to a name with '+'. Examples:
//   Z   ctrl+s   alt+F4   Return   ctrl+shift+s
// "type:text" types the characters of text (letters, digits, space, _ . / -).
// "wait-window" waits up to 60 s for a viewable top-level window and gives it
// the input focus. Keys sent before the window is mapped go to the root window
// and are lost, so a test sends this before its first key.
// The name is an X key symbol name (XStringToKeysym). The modifiers are
// ctrl, alt, shift and super. The tool waits 150 ms between keys.
// It does not use xdotool. The XTEST header is not needed: the three calls
// are declared here and the tool links the XTEST library.

#include <X11/Xlib.h>
#include <X11/keysym.h>
#include <X11/XKBlib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

extern "C" int XTestFakeKeyEvent(Display *display, unsigned int keycode, int is_press, unsigned long delay);
extern "C" int XTestQueryExtension(Display *display, int *event_base, int *error_base, int *major, int *minor);

static void
press(Display *dpy, KeyCode code, int down){
    XTestFakeKeyEvent(dpy, code, down, 0);
    XFlush(dpy);
}

static int send_key(Display *dpy, char *spec);

// Finds a viewable top-level window, or returns 0.
static Window
find_top_window(Display *dpy){
    Window root_return = 0;
    Window parent = 0;
    Window *children = 0;
    unsigned int count = 0;
    Window result = 0;
    if (XQueryTree(dpy, DefaultRootWindow(dpy), &root_return, &parent, &children, &count)){
        for (unsigned int i = 0; i < count; i += 1){
            XWindowAttributes attr = {};
            if (XGetWindowAttributes(dpy, children[i], &attr) &&
                attr.map_state == IsViewable &&
                attr.c_class == InputOutput &&
                !attr.override_redirect){
                result = children[i];
            }
        }
        if (children != 0){
            XFree(children);
        }
    }
    return(result);
}

static int
wait_window(Display *dpy){
    for (int i = 0; i < 600; i += 1){
        Window win = find_top_window(dpy);
        if (win != 0){
            XSetInputFocus(dpy, win, RevertToParent, CurrentTime);
            XSync(dpy, False);
            return(0);
        }
        usleep(100*1000);
    }
    fprintf(stderr, "xtest_keys: no window appeared within 60 s\n");
    return(1);
}

// Types a string, one key per character.
static int
send_text(Display *dpy, const char *text){
    for (const char *c = text; *c != 0; c += 1){
        char name[2] = {*c, 0};
        const char *key = name;
        if (*c == ' '){
            key = "space";
        }
        else if (*c == '_'){
            key = "underscore";
        }
        else if (*c == '.'){
            key = "period";
        }
        else if (*c == '/'){
            key = "slash";
        }
        else if (*c == '-'){
            key = "minus";
        }
        char copy[32];
        snprintf(copy, sizeof(copy), "%s", key);
        if (send_key(dpy, copy) != 0){
            return(1);
        }
        usleep(40*1000);
    }
    return(0);
}

static int
send_key(Display *dpy, char *spec){
    if (strncmp(spec, "type:", 5) == 0){
        return(send_text(dpy, spec + 5));
    }
    if (strcmp(spec, "wait-window") == 0){
        return(wait_window(dpy));
    }
    KeyCode mods[4] = {};
    int mod_count = 0;
    char *name = spec;
    for (;;){
        char *plus = strchr(name, '+');
        if (plus == 0 || plus[1] == 0){
            break;
        }
        *plus = 0;
        KeySym sym = NoSymbol;
        if (strcmp(name, "ctrl") == 0){
            sym = XK_Control_L;
        }
        else if (strcmp(name, "alt") == 0){
            sym = XK_Alt_L;
        }
        else if (strcmp(name, "shift") == 0){
            sym = XK_Shift_L;
        }
        else if (strcmp(name, "super") == 0){
            sym = XK_Super_L;
        }
        else{
            fprintf(stderr, "xtest_keys: unknown modifier '%s'\n", name);
            return(1);
        }
        if (mod_count < 4){
            mods[mod_count++] = XKeysymToKeycode(dpy, sym);
        }
        name = plus + 1;
    }
    KeySym sym = XStringToKeysym(name);
    if (sym == NoSymbol){
        fprintf(stderr, "xtest_keys: unknown key '%s'\n", name);
        return(1);
    }
    KeyCode code = XKeysymToKeycode(dpy, sym);
    if (code == 0){
        fprintf(stderr, "xtest_keys: key '%s' has no key code\n", name);
        return(1);
    }
    // A symbol on the shifted level of its key (for example Z or underscore) needs shift.
    int need_shift = 0;
    if (XkbKeycodeToKeysym(dpy, code, 0, 0) != sym && XkbKeycodeToKeysym(dpy, code, 0, 1) == sym){
        need_shift = 1;
    }
    for (int i = 0; i < mod_count; i += 1){
        press(dpy, mods[i], 1);
    }
    if (need_shift){
        press(dpy, XKeysymToKeycode(dpy, XK_Shift_L), 1);
    }
    press(dpy, code, 1);
    press(dpy, code, 0);
    if (need_shift){
        press(dpy, XKeysymToKeycode(dpy, XK_Shift_L), 0);
    }
    for (int i = mod_count - 1; i >= 0; i -= 1){
        press(dpy, mods[i], 0);
    }
    return(0);
}

int
main(int argc, char **argv){
    Display *dpy = XOpenDisplay(0);
    if (dpy == 0){
        fprintf(stderr, "xtest_keys: cannot open the display\n");
        return(1);
    }
    int event_base = 0;
    int error_base = 0;
    int major = 0;
    int minor = 0;
    if (!XTestQueryExtension(dpy, &event_base, &error_base, &major, &minor)){
        fprintf(stderr, "xtest_keys: the server has no XTEST extension\n");
        return(1);
    }
    for (int i = 1; i < argc; i += 1){
        if (send_key(dpy, argv[i]) != 0){
            return(1);
        }
        usleep(150*1000);
    }
    XSync(dpy, False);
    XCloseDisplay(dpy);
    return(0);
}

// BOTTOM
