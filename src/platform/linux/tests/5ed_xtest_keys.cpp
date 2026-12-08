/*
5ed_xtest_keys.cpp - Sends key presses to the X server with the XTEST extension.
*/

// TOP

// Usage: xtest_keys <key>...
// A key is a name, or modifiers joined to a name with '+'. Examples:
//   Z   ctrl+s   alt+F4   Return   ctrl+shift+s
// "type:text" types the characters of text (letters, digits, space, _ . / -).
// "mouse:move:X,Y" moves the pointer to the window position X,Y. "mouse:down:N", "mouse:up:N" and
// "mouse:click:N" press, release and click button N (1 left, 2 middle, 3 right).
// "mouse:wheel:up" and "mouse:wheel:down" turn the wheel one step. "mouse:double:N" and
// "mouse:triple:N" click quickly two and three times. The positions are of the screen, which is
// the window position when the window is at 0,0, as it is under Xvfb with no window manager.
// "hold:shift" (or ctrl, alt) presses a modifier and keeps it down, until "release:shift".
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
extern "C" int XTestFakeMotionEvent(Display *display, int screen, int x, int y, unsigned long delay);
extern "C" int XTestFakeButtonEvent(Display *display, unsigned int button, int is_press, unsigned long delay);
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
send_mouse(Display *dpy, char *spec){
    char *what = spec + 6;
    if (strncmp(what, "move:", 5) == 0){
        int x = 0;
        int y = 0;
        if (sscanf(what + 5, "%d,%d", &x, &y) != 2){
            fprintf(stderr, "xtest_keys: bad position in '%s'\n", spec);
            return(1);
        }
        XTestFakeMotionEvent(dpy, DefaultScreen(dpy), x, y, 0);
        XFlush(dpy);
        return(0);
    }
    if (strncmp(what, "wheel:", 6) == 0){
        unsigned int button = (strcmp(what + 6, "up") == 0) ? 4 : 5;
        XTestFakeButtonEvent(dpy, button, 1, 0);
        XTestFakeButtonEvent(dpy, button, 0, 0);
        XFlush(dpy);
        return(0);
    }
    int clicks = 0;
    int down = 0;
    int up = 0;
    char *number = 0;
    if (strncmp(what, "down:", 5) == 0){ down = 1; number = what + 5; }
    else if (strncmp(what, "up:", 3) == 0){ up = 1; number = what + 3; }
    else if (strncmp(what, "click:", 6) == 0){ clicks = 1; number = what + 6; }
    else if (strncmp(what, "double:", 7) == 0){ clicks = 2; number = what + 7; }
    else if (strncmp(what, "triple:", 7) == 0){ clicks = 3; number = what + 7; }
    if (number == 0 || atoi(number) < 1 || atoi(number) > 3){
        fprintf(stderr, "xtest_keys: bad mouse action '%s'\n", spec);
        return(1);
    }
    unsigned int button = (unsigned int)atoi(number);
    if (down){
        XTestFakeButtonEvent(dpy, button, 1, 0);
    }
    if (up){
        XTestFakeButtonEvent(dpy, button, 0, 0);
    }
    for (int i = 0; i < clicks; i += 1){
        XTestFakeButtonEvent(dpy, button, 1, 0);
        XFlush(dpy);
        usleep(40*1000);
        XTestFakeButtonEvent(dpy, button, 0, 0);
        XFlush(dpy);
        usleep(40*1000);
    }
    XFlush(dpy);
    return(0);
}

static int
send_hold(Display *dpy, char *spec, int down){
    char *name = spec + (down ? 5 : 8);
    KeySym sym = NoSymbol;
    if (strcmp(name, "ctrl") == 0){ sym = XK_Control_L; }
    else if (strcmp(name, "alt") == 0){ sym = XK_Alt_L; }
    else if (strcmp(name, "shift") == 0){ sym = XK_Shift_L; }
    else{
        fprintf(stderr, "xtest_keys: unknown modifier '%s'\n", name);
        return(1);
    }
    press(dpy, XKeysymToKeycode(dpy, sym), down);
    return(0);
}

static int
send_key(Display *dpy, char *spec){
    if (strncmp(spec, "hold:", 5) == 0){
        return(send_hold(dpy, spec, 1));
    }
    if (strncmp(spec, "release:", 8) == 0){
        return(send_hold(dpy, spec, 0));
    }
    if (strncmp(spec, "mouse:", 6) == 0){
        return(send_mouse(dpy, spec));
    }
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
