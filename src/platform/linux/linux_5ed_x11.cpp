// Linux platform layer: the X11 and GLX window backend.
//
// This file is included by linux_5ed.cpp. It holds every Xlib, XKB, XIM, XFixes
// and GLX call of the platform layer. The rest of the platform layer reaches the
// window system through the window_* functions declared in linux_5ed.cpp and
// defined at the end of this file. A Wayland backend defines the same functions
// (see WAYLAND_PLAN.md).
// Credits: Andrew Chronister (chr) and Alex Baines (inso).

#include "platform/linux/linux_5ed_keysym.cpp"

struct X11_Vars {
    Display* dpy;
    Window win;
    
    b32 has_xfixes;
    int xfixes_selection_event;
    XIM xim;
    XIC xic;
    XkbDescPtr xkb;
    int xkb_event;
    int xkb_group; // active keyboard layout (0-3)
    KeyCode prev_filtered_key;
    
    XCursor xcursors[APP_MOUSE_CURSOR_COUNT];
    XCursor hidden_cursor;
    
    Atom atom_TARGETS;
    Atom atom_CLIPBOARD;
    Atom atom_UTF8_STRING;
    Atom atom__NET_WM_STATE;
    Atom atom__NET_WM_STATE_MAXIMIZED_HORZ;
    Atom atom__NET_WM_STATE_MAXIMIZED_VERT;
    Atom atom__NET_WM_STATE_FULLSCREEN;
    Atom atom__NET_WM_PING;
    Atom atom__NET_WM_WINDOW_TYPE;
    Atom atom__NET_WM_WINDOW_TYPE_NORMAL;
    Atom atom__NET_WM_PID;
    Atom atom_WM_DELETE_WINDOW;
};

global X11_Vars x11vars;

enum wm_state_mode {
    WM_STATE_DEL = 0,
    WM_STATE_ADD = 1,
    WM_STATE_TOGGLE = 2,
};

internal void
linux_set_wm_state(Atom one, Atom two, enum wm_state_mode mode){
    //NOTE(inso): this will only work after the window has been mapped
    
    XEvent e = {};
    e.xany.type = ClientMessage;
    e.xclient.message_type = x11vars.atom__NET_WM_STATE;
    e.xclient.format = 32;
    e.xclient.window = x11vars.win;
    e.xclient.data.l[0] = mode;
    e.xclient.data.l[1] = one;
    e.xclient.data.l[2] = two;
    e.xclient.data.l[3] = 1L;
    
    XSendEvent(x11vars.dpy,
               RootWindow(x11vars.dpy, 0),
               0, SubstructureNotifyMask | SubstructureRedirectMask, &e);
}

internal void
linux_window_fullscreen(enum wm_state_mode mode) {
    linux_set_wm_state(x11vars.atom__NET_WM_STATE_FULLSCREEN, 0, mode);
}

#include "platform/linux/linux_icon.h"
internal void
linux_set_icon(Display* d, Window w){
    Atom WM_ICON = XInternAtom(d, "_NET_WM_ICON", False);
    XChangeProperty(d, w, WM_ICON, XA_CARDINAL, 32, PropModeReplace, (unsigned char*)linux_icon, sizeof(linux_icon) / sizeof(long));
}

internal b32
glx_init(void) {
    int glx_maj, glx_min;
    
    if(!glXQueryVersion(x11vars.dpy, &glx_maj, &glx_min)) {
        return false;
    }
    
    return glx_maj > 1 || (glx_maj == 1 && glx_min >= 3);
}

internal b32
glx_get_config(GLXFBConfig* fb_config, XVisualInfo* vi) {
    
    static const int attrs[] = {
        GLX_X_RENDERABLE , True,
        GLX_DRAWABLE_TYPE, GLX_WINDOW_BIT,
        GLX_RENDER_TYPE  , GLX_RGBA_BIT,
        GLX_X_VISUAL_TYPE, GLX_TRUE_COLOR,
        GLX_RED_SIZE     , 8,
        GLX_GREEN_SIZE   , 8,
        GLX_BLUE_SIZE    , 8,
        GLX_ALPHA_SIZE   , 8,
        GLX_DEPTH_SIZE   , 24,
        GLX_STENCIL_SIZE , 8,
        GLX_DOUBLEBUFFER , True,
        None
    };
    
    int conf_count = 0;
    GLXFBConfig* conf_list = glXChooseFBConfig(x11vars.dpy, DefaultScreen(x11vars.dpy), attrs, &conf_count);
    if(!conf_count || conf_count <= 0) {
        return false;
    }
    
    *fb_config = *conf_list;
    XFree(conf_list);
    
    XVisualInfo* xvi = glXGetVisualFromFBConfig(x11vars.dpy, *fb_config);
    if(!xvi) {
        return false;
    }
    
    *vi = *xvi;
    XFree(xvi);
    
    return true;
}

internal b32 glx_ctx_error;

internal int
glx_error_handler(Display* /*dpy*/, XErrorEvent* /*ev*/){
    glx_ctx_error = true;
    return 0;
}

typedef GLXContext (glXCreateContextAttribsARB_Function)(Display*, GLXFBConfig, GLXContext, Bool, const int*);
typedef void       (glXSwapIntervalEXT_Function)        (Display *dpy, GLXDrawable drawable, int interval);
typedef int        (glXSwapIntervalMESA_Function)       (unsigned int interval);
typedef int        (glXGetSwapIntervalMESA_Function)    (void);
typedef int        (glXSwapIntervalSGI_Function)        (int interval);

internal Bool
glx_make_current_proc(Display *dpy, GLXDrawable drawable, GLXContext ctx){
    return glXMakeCurrent(dpy, drawable, ctx);
}

internal void
glx_destroy_context_proc(Display *dpy, GLXContext ctx){
    glXDestroyContext(dpy, ctx);
}

internal b32
glx_create_context(GLXFBConfig fb_config){
    glXCreateContextAttribsARB_Function *glXCreateContextAttribsARB = 0;
    
#define GLXLOAD(f) f = (f##_Function*) glXGetProcAddressARB((const GLubyte*) #f);
    GLXLOAD(glXCreateContextAttribsARB);
#undef GLXLOAD
    
    if (glXCreateContextAttribsARB == 0){
        return false;
    }
    
    int (*old_handler)(Display*, XErrorEvent*) = XSetErrorHandler(&glx_error_handler);
    // A stale flag must not fail this attempt.
    glx_ctx_error = false;
    GLXContext ctx = glXCreateContextAttribsARB(x11vars.dpy, fb_config, 0, True,
                                                 opengl_context_attrib_list());
    
    XSync(x11vars.dpy, False);
    if (glx_ctx_error || ctx == 0){
        glx_fail_cleanup(x11vars.dpy, old_handler, ctx, 0,
                         glx_make_current_proc, glx_destroy_context_proc);
        return false;
    }
    
    XSync(x11vars.dpy, False);
    XSetErrorHandler(old_handler);
    
    if (!glXMakeCurrent(x11vars.dpy, x11vars.win, ctx)){
        XSetErrorHandler(&glx_error_handler);
        glx_fail_cleanup(x11vars.dpy, old_handler, ctx, 0,
                         glx_make_current_proc, glx_destroy_context_proc);
        return false;
    }
    if (!linux_gl_load_procs()){
        linux_gl_clear_procs();
        XSetErrorHandler(&glx_error_handler);
        glx_fail_cleanup(x11vars.dpy, old_handler, ctx, 1,
                         glx_make_current_proc, glx_destroy_context_proc);
        return false;
    }
    
    return true;
}

internal void
x11_init(int argc, char** argv, Plat_Settings* settings) {
    
    Display* dpy = XOpenDisplay(0);
    if (!dpy){
        fprintf(stderr, "FATAL: Cannot open X11 Display!\n");
        exit(1);
    }
    
    x11vars.dpy = dpy;
    
#define LOAD_ATOM(x) x11vars.atom_##x = XInternAtom(x11vars.dpy, #x, False);
    
    LOAD_ATOM(TARGETS);
    LOAD_ATOM(CLIPBOARD);
    LOAD_ATOM(UTF8_STRING);
    LOAD_ATOM(_NET_WM_STATE);
    LOAD_ATOM(_NET_WM_STATE_MAXIMIZED_HORZ);
    LOAD_ATOM(_NET_WM_STATE_MAXIMIZED_VERT);
    LOAD_ATOM(_NET_WM_STATE_FULLSCREEN);
    LOAD_ATOM(_NET_WM_PING);
    LOAD_ATOM(_NET_WM_WINDOW_TYPE);
    LOAD_ATOM(_NET_WM_WINDOW_TYPE_NORMAL);
    LOAD_ATOM(_NET_WM_PID);
    LOAD_ATOM(WM_DELETE_WINDOW);
    
#undef LOAD_ATOM
    
    if (!glx_init()){
        system_fatal_error("Your XServer's GLX version is too old. GLX 1.3+ is required.");
    }
    
    GLXFBConfig fb_config;
    XVisualInfo vi;
    if (!glx_get_config(&fb_config, &vi)){
        system_fatal_error("Could not get a matching GLX FBConfig. Check your OpenGL drivers are installed correctly.");
    }
    
#define WINDOW_W_DEFAULT 800
#define WINDOW_H_DEFAULT 600
    int w = WINDOW_W_DEFAULT;
    int h = WINDOW_H_DEFAULT;
    // -w WIDTH HEIGHT
    if (settings->set_window_size){
        if (settings->window_w >= 50 && settings->window_w <= 16384){
            w = settings->window_w;
        }
        if (settings->window_h >= 50 && settings->window_h <= 16384){
            h = settings->window_h;
        }
    }
    
    render_target.width = w;
    render_target.height = h;
    
    XSetWindowAttributes swa = {};
    swa.backing_store = WhenMapped;
    swa.event_mask = StructureNotifyMask;
    swa.bit_gravity = NorthWestGravity;
    swa.colormap = XCreateColormap(dpy, RootWindow(dpy, vi.screen), vi.visual, AllocNone);
    
    u32 CWflags = CWBackingStore|CWBitGravity|CWBackPixel|CWBorderPixel|CWColormap|CWEventMask;
    x11vars.win = XCreateWindow(dpy, RootWindow(dpy, vi.screen), 0, 0, w, h, 0, vi.depth, InputOutput, vi.visual, CWflags, &swa);
    
    if (!x11vars.win){
        system_fatal_error("XCreateWindow failed. Make sure your display is set up correctly.");
    }
    
    //NOTE(inso): Set the window's type to normal
    XChangeProperty(x11vars.dpy, x11vars.win, x11vars.atom__NET_WM_WINDOW_TYPE, XA_ATOM, 32, PropModeReplace, (unsigned char*)&x11vars.atom__NET_WM_WINDOW_TYPE_NORMAL, 1);
    
    //NOTE(inso): window managers want the PID as a window property for some reason.
    pid_t pid = getpid();
    XChangeProperty(x11vars.dpy, x11vars.win, x11vars.atom__NET_WM_PID, XA_CARDINAL, 32, PropModeReplace, (unsigned char*)&pid, 1);
    
    //NOTE(inso): set wm properties
    XStoreName(x11vars.dpy, x11vars.win, WINDOW_NAME);
    
    XSizeHints *sz_hints = XAllocSizeHints();
    XWMHints   *wm_hints = XAllocWMHints();
    XClassHint *cl_hints = XAllocClassHint();
    
    sz_hints->flags = PMinSize | PMaxSize | PWinGravity;
    
    sz_hints->min_width = 50;
    sz_hints->min_height = 50;
    
    sz_hints->max_width = sz_hints->max_height = (1UL << 16UL);
    sz_hints->win_gravity = NorthWestGravity;
    
    if (settings->set_window_pos){
        sz_hints->flags |= USPosition;
        sz_hints->x = settings->window_x;
        sz_hints->y = settings->window_y;
    }
    
    wm_hints->flags |= InputHint | StateHint;
    wm_hints->input = True;
    wm_hints->initial_state = NormalState;
    
    cl_hints->res_name = (char*)"5ed";
    cl_hints->res_class = (char*)"5ed";
    
    char win_name_buf[] = WINDOW_NAME;
    char* win_name_list[] = { win_name_buf };
    XTextProperty win_name;
    XStringListToTextProperty(win_name_list, 1, &win_name);
    
    XSetWMProperties(x11vars.dpy, x11vars.win, &win_name, NULL, argv, argc, sz_hints, wm_hints, cl_hints);
    
    XFree(win_name.value);
    XFree(sz_hints);
    XFree(wm_hints);
    XFree(cl_hints);
    
    linux_set_icon(x11vars.dpy, x11vars.win);
    
    // NOTE(inso): make the window visible
    XMapWindow(x11vars.dpy, x11vars.win);
    
    if(!glx_create_context(fb_config)) {
        system_fatal_error("Unable to create GLX context.");
    }
    
    XRaiseWindow(x11vars.dpy, x11vars.win);
    
    if (settings->set_window_pos){
        XMoveWindow(x11vars.dpy, x11vars.win, settings->window_x, settings->window_y);
    }
    
    if (settings->maximize_window){
        linux_set_wm_state(x11vars.atom__NET_WM_STATE_MAXIMIZED_HORZ, x11vars.atom__NET_WM_STATE_MAXIMIZED_VERT, WM_STATE_ADD);
    } else if (settings->fullscreen_window){
        linux_set_wm_state(x11vars.atom__NET_WM_STATE_FULLSCREEN, 0, WM_STATE_ADD);
    }
    
    XSync(x11vars.dpy, False);
    
    Atom wm_protos[] = {
        x11vars.atom_WM_DELETE_WINDOW,
        x11vars.atom__NET_WM_PING
    };
    
    XSetWMProtocols(x11vars.dpy, x11vars.win, wm_protos, 2);
    
    // XFixes extension for clipboard notification.
    {
        int xfixes_version_unused, xfixes_err_unused;
        Bool has_xfixes = XQueryExtension(x11vars.dpy, "XFIXES", &xfixes_version_unused, &x11vars.xfixes_selection_event, &xfixes_err_unused);
        x11vars.has_xfixes = (has_xfixes == True);
        
        // request notifications for CLIPBOARD updates.
        if(has_xfixes) {
            XFixesSelectSelectionInput(x11vars.dpy, x11vars.win, x11vars.atom_CLIPBOARD, XFixesSetSelectionOwnerNotifyMask);
        }
    }
    
    // Input handling init
    
    setlocale(LC_ALL, "");
    XSetLocaleModifiers("");
    b32 locale_supported = XSupportsLocale();
    
    if (!locale_supported){
        setlocale(LC_ALL, "C");
    }
    
    x11vars.xim = XOpenIM(dpy, 0, 0, 0);
    if (!x11vars.xim){
        // NOTE(inso): Try falling back to the internal XIM implementation that
        // should in theory always exist.
        XSetLocaleModifiers("@im=none");
        x11vars.xim = XOpenIM(dpy, 0, 0, 0);
    }
    
    // No input method is available.
    if (!x11vars.xim){
        system_fatal_error("Could not initialize X Input.");
    }
    
    XIMStyles *styles = NULL;
    const XIMStyle style_want = (XIMPreeditNothing | XIMStatusNothing);
    b32 found_style = false;
    
    if (!XGetIMValues(x11vars.xim, XNQueryInputStyle, &styles, NULL) && styles){
        for (i32 i = 0; i < styles->count_styles; ++i){
            XIMStyle style = styles->supported_styles[i];
            if (style == style_want) {
                found_style = true;
                break;
            }
        }
    }
    
    if(!found_style) {
        system_fatal_error("Could not find supported X Input style.");
    }
    
    XFree(styles);
    
    x11vars.xic = XCreateIC(x11vars.xim,
                              XNInputStyle, style_want,
                              XNClientWindow, x11vars.win,
                              XNFocusWindow, x11vars.win,
                              NULL);
    
    if(!x11vars.xic) {
        system_fatal_error("Error creating X Input context.");
    }
    
    int xim_event_mask;
    if (XGetICValues(x11vars.xic, XNFilterEvents, &xim_event_mask, NULL)){
        xim_event_mask = 0;
    }
    
    u32 event_mask = ExposureMask
        | KeyPressMask | KeyReleaseMask
        | ButtonPressMask | ButtonReleaseMask
        | EnterWindowMask | LeaveWindowMask
        | PointerMotionMask
        | FocusChangeMask
        | StructureNotifyMask
        | ExposureMask | VisibilityChangeMask
        | xim_event_mask;
    
    XSelectInput(x11vars.dpy, x11vars.win, event_mask);
    
    // init XKB keyboard extension
    
    if(!XkbQueryExtension(x11vars.dpy, 0, &x11vars.xkb_event, 0, 0, 0)) {
        system_fatal_error("XKB Extension not available.");
    }
    
    XkbSelectEvents(x11vars.dpy, XkbUseCoreKbd, XkbAllEventsMask, XkbAllEventsMask);
    x11vars.xkb = XkbGetMap(x11vars.dpy, XkbKeyTypesMask | XkbKeySymsMask, XkbUseCoreKbd);
    if(!x11vars.xkb) {
        system_fatal_error("Error getting XKB keyboard map.");
    }
    
    if(XkbGetNames(x11vars.dpy, XkbKeyNamesMask, x11vars.xkb) != Success) {
        system_fatal_error("Error getting XKB key names.");
    }
    
    // closer to windows behaviour (holding key doesn't generate release events)
    XkbSetDetectableAutoRepeat(x11vars.dpy, True, NULL);
    
    XCursor cursors[APP_MOUSE_CURSOR_COUNT] = {
        None,
        None,
        XCreateFontCursor(x11vars.dpy, XC_xterm),
        XCreateFontCursor(x11vars.dpy, XC_sb_h_double_arrow),
        XCreateFontCursor(x11vars.dpy, XC_sb_v_double_arrow)
    };
    block_copy(x11vars.xcursors, cursors, sizeof(cursors));
    
    // sneaky invisible cursor
    {
        char data = 0;
        XColor c  = {};
        Pixmap p  = XCreateBitmapFromData(x11vars.dpy, x11vars.win, &data, 1, 1);
        
        x11vars.hidden_cursor = XCreatePixmapCursor(x11vars.dpy, p, p, &c, &c, 0, 0);
        
        XFreePixmap(x11vars.dpy, p);
    }
}

// A key code is 8 bits (XkbMaxLegalKeyCode is 255), so the tables hold 256 entries.
global Key_Code keycode_lookup_table_physical[256];
global Key_Code keycode_lookup_table_language[256];

// Fills a table from the key symbols of the current layout. by_language also
// finds the letters, digits and punctuation by their key label; the physical
// table finds them by position afterwards.
internal void
linux_keycode_init_table(Key_Code* keycode_lookup_table, b32 by_language){
    Keysym_Code sym_table[KEYSYM_TABLE_MAX];
    i32 table_size = keysym_table_build(sym_table, by_language);
    
    Key_Code next_extra = KeyCode_Ex1;
    
    for(int i = XkbMinLegalKeyCode; i <= XkbMaxLegalKeyCode; ++i) {
        KeySym sym = NoSymbol;
        
        // lookup key in current layout with no modifiers held (0)
        if(!XkbTranslateKeyCode(x11vars.xkb, i, XkbBuildCoreState(0, x11vars.xkb_group), NULL, &sym)) {
            continue;
        }
        
        // with shift held (needed for e.g. belgian numbers to bind)
        KeySym shift_sym = NoSymbol;
        b32 have_shift = XkbTranslateKeyCode(x11vars.xkb, i, XkbBuildCoreState(ShiftMask, x11vars.xkb_group), NULL, &shift_sym);
        
        keycode_lookup_table[i] = keysym_resolve(sym_table, table_size, (u32)sym, have_shift, (u32)shift_sym,
                                                 keycode_lookup_table[i], &next_extra);
    }
}

internal void
linux_keycode_init_physical(Key_Code* keycode_lookup_table){
    
    // Find common keys by their key label
    linux_keycode_init_table(keycode_lookup_table, false);
    
    // Find the others by physical position, and map to QWERTY KeyCodes
    for(int i = XkbMinLegalKeyCode; i <= XkbMaxLegalKeyCode; ++i) {
        keycode_lookup_table[i] = keycode_from_key_name(x11vars.xkb->names->keys[i].name, keycode_lookup_table[i]);
    }
}

internal void
linux_keycode_init(void){
    block_zero_array(keycode_lookup_table_physical);
    block_zero_array(keycode_lookup_table_language);
    
    linux_keycode_init_physical(keycode_lookup_table_physical);
    linux_keycode_init_table(keycode_lookup_table_language, true);
}

internal void
linux_clipboard_send(XSelectionRequestEvent* req) {
    
    XSelectionEvent rsp = {};
    rsp.type = SelectionNotify;
    rsp.requestor = req->requestor;
    rsp.selection = req->selection;
    rsp.target = req->target;
    rsp.time = req->time;
    rsp.property = None;
    
    Atom formats[] = {
        x11vars.atom_UTF8_STRING,
        XA_STRING,
    };
    
    if(linuxvars.clipboard_contents.size == 0) {
        goto done;
    }
    
    if(req->selection != x11vars.atom_CLIPBOARD || req->property == None) {
        goto done;
    }
    
    if (req->target == x11vars.atom_TARGETS){
        
        XChangeProperty(
                        req->display,
                        req->requestor,
                        req->property,
                        XA_ATOM,
                        32,
                        PropModeReplace,
                        (u8*)formats,
                        ArrayCount(formats));
        
        rsp.property = req->property;
        
    } else {
        
        int i;
        for(i = 0; i < ArrayCount(formats); ++i){
            if (req->target == formats[i]){
                break;
            }
        }
        
        if (i != ArrayCount(formats)){
            XChangeProperty(
                            req->display,
                            req->requestor,
                            req->property,
                            req->target,
                            8,
                            PropModeReplace,
                            linuxvars.clipboard_contents.str,
                            linuxvars.clipboard_contents.size
                            );
            
            rsp.property = req->property;
        }
    }
    
    done:
    XSendEvent(req->display, req->requestor, True, 0, (XEvent*)&rsp);
}

internal String_Const_u8
linux_clipboard_recv(Arena *arena){
    Atom type;
    int fmt;
    unsigned long nitems;
    unsigned long bytes_left;
    u8 *data;
    
    int result = XGetWindowProperty(x11vars.dpy,
                                    x11vars.win,
                                    x11vars.atom_CLIPBOARD,
                                    0L, 0x20000000L, False,
                                    x11vars.atom_UTF8_STRING,
                                    &type, &fmt, &nitems,
                                    &bytes_left, &data);
    
    String_Const_u8 clip = {};
    if(result == Success && fmt == 8){
        clip= push_string_copy(arena, SCu8(data, nitems));
        XFree(data);
        XDeleteProperty(x11vars.dpy, x11vars.win, x11vars.atom_CLIPBOARD);
    }
    
    return(clip);
}

internal void
linux_clipboard_recv(XSelectionEvent* ev) {
    
    if(ev->selection != x11vars.atom_CLIPBOARD ||
       ev->target != x11vars.atom_UTF8_STRING ||
       ev->property == None) {
        return;
    }
    
    Scratch_Block scratch(&linuxvars.tctx);
    String_Const_u8 clip = linux_clipboard_recv(scratch);
    if (clip.size > 0){
        linalloc_clear(&linuxvars.clipboard_arena);
        linuxvars.clipboard_contents = push_string_copy(&linuxvars.clipboard_arena, clip);
        linuxvars.received_new_clipboard = true;
        linux_schedule_step();
    }
}

String_Const_u8
system_get_clipboard(Arena* arena, i32 /*index*/){
    // TODO(inso): index?
    return(push_string_copy(arena, linuxvars.clipboard_contents));
}

void
system_post_clipboard(String_Const_u8 str, i32 /*index*/){
    // TODO(inso): index?
    linalloc_clear(&linuxvars.clipboard_arena);
    linuxvars.clipboard_contents = push_u8_stringf(&linuxvars.clipboard_arena, "%.*s", string_expand(str));
    XSetSelectionOwner(x11vars.dpy, x11vars.atom_CLIPBOARD, x11vars.win, CurrentTime);
}

internal String_Const_u8
linux_filter_text(Arena* arena, u8* buf, int len) {
    u8* const result = push_array(arena, u8, len);
    u8* outp = result;
    
    for(int i = 0; i < len; ++i) {
        u8 c = buf[i];
        
        if(c == '\r') {
            *outp++ = '\n';
        } else if(c > 127 || (' ' <= c && c <= '~') || c == '\t') {
            *outp++ = c;
        }
    }
    
    return SCu8(result, outp - result);
}

internal KeyCode
linux_numlock_convert(KeyCode in){
    static const KeyCode lookup[] = {
        KeyCode_Insert,
        KeyCode_End,
        KeyCode_Down,
        KeyCode_PageDown,
        KeyCode_Left,
        0,
        KeyCode_Right,
        KeyCode_Home,
        KeyCode_Up,
        KeyCode_PageUp,
        0, 0, 0,
        KeyCode_Delete,
    };
    
    if(in >= KeyCode_NumPad0 && in <= KeyCode_NumPadDot) {
        KeyCode ret = lookup[in - KeyCode_NumPad0];
        if(ret != 0) {
            return ret;
        }
    }
    
    return in;
}

internal void
linux_handle_x11_events() {
    b32 should_step = false;
    
    while (XPending(x11vars.dpy)) {
        XEvent event;
        XNextEvent(x11vars.dpy, &event);
        
        b32 filtered = false;
        if (XFilterEvent(&event, None) == True){
            filtered = true;
            if(event.type != KeyPress && event.type != KeyRelease) {
                continue;
            }
        }
        
        switch(event.type) {
            case KeyPress: {
                should_step = true;
                
                Input_Modifier_Set_Fixed* mods = &linuxvars.input.pers.modifiers;
                
                int state = event.xkey.state;
                set_modifier(mods, KeyCode_Shift, state & ShiftMask);
                set_modifier(mods, KeyCode_Control, state & ControlMask);
                set_modifier(mods, KeyCode_CapsLock, state & LockMask);
                set_modifier(mods, KeyCode_Alt, state & Mod1Mask);
                
                event.xkey.state &= ~(ControlMask);
                
                Status status;
                KeySym keysym = NoSymbol;
                u8 buf[256] = {};
                
                int len = Xutf8LookupString(x11vars.xic, &event.xkey, (char*)buf, sizeof(buf) - 1, &keysym, &status);
                
                if (status == XBufferOverflow){
                    Xutf8ResetIC(x11vars.xic);
                    XSetICFocus(x11vars.xic);
                }
                
                if (keysym == XK_ISO_Left_Tab){
                    add_modifier(mods, KeyCode_Shift);
                }
                
                Key_Code key;
                if(linuxvars.key_mode == KeyMode_Physical) {
                    key = keycode_lookup_table_physical[(u8)event.xkey.keycode];
                } else {
                    key = keycode_lookup_table_language[(u8)event.xkey.keycode];
                }
                
                if(!(state & Mod2Mask)) {
                    key = linux_numlock_convert(key);
                }
                
                b32 is_dead = false;
                if (keysym >= XK_dead_grave && keysym <= XK_dead_greek && len == 0) {
                    is_dead = true;
                }
                
                if(!is_dead && filtered) {
                    x11vars.prev_filtered_key = key;
                    break;
                }
                
                // send a keycode for the key after the dead key
                if(!key && x11vars.prev_filtered_key) {
                    key = x11vars.prev_filtered_key;
                    x11vars.prev_filtered_key = 0;
                }
                
                Input_Event* key_event = NULL;
                if(key) {
                    add_modifier(mods, key);
                    
                    key_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
                    key_event->kind = InputEventKind_KeyStroke;
                    key_event->key.code = key;
                    key_event->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);
                    key_event->key.flags = 0;
                    if (is_dead){
                        key_event->key.flags |= KeyFlag_IsDeadKey;
                    }
                }
                
                Input_Event* text_event = NULL;
                if(status == XLookupChars || status == XLookupBoth) {
                    String_Const_u8 str = linux_filter_text(&linuxvars.frame_arena, buf, len);
                    if(str.size) {
                        text_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
                        text_event->kind = InputEventKind_TextInsert;
                        text_event->text.string = str;
                    }
                }
                
                if(key_event && text_event) {
                    key_event->key.first_dependent_text = text_event;
                }
            } break;
            
            case KeyRelease: {
                should_step = true;
                
                Input_Modifier_Set_Fixed* mods = &linuxvars.input.pers.modifiers;
                
                int state = event.xkey.state;
                set_modifier(mods, KeyCode_Shift, state & ShiftMask);
                set_modifier(mods, KeyCode_Control, state & ControlMask);
                set_modifier(mods, KeyCode_CapsLock, state & LockMask);
                set_modifier(mods, KeyCode_Alt, state & Mod1Mask);
                
                Key_Code key;
                if(linuxvars.key_mode == KeyMode_Physical) {
                    key = keycode_lookup_table_physical[(u8)event.xkey.keycode];
                } else {
                    key = keycode_lookup_table_language[(u8)event.xkey.keycode];
                }
                
                // num lock off -> convert KP keys to Insert, Home, End etc.
                if(!(state & Mod2Mask)) {
                    key = linux_numlock_convert(key);
                }
                
                Input_Event* key_event = NULL;
                if(key) {
                    remove_modifier(mods, key);
                    key_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
                    key_event->kind = InputEventKind_KeyRelease;
                    key_event->key.code = key;
                    key_event->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);
                }
            } break;
            
            case MotionNotify: {
                int x = clamp(0, event.xmotion.x, render_target.width - 1);
                int y = clamp(0, event.xmotion.y, render_target.height - 1);
                linuxvars.input.pers.mouse = { x, y };
                should_step = true;
            } break;
            
            case ButtonPress: {
                should_step = true;
                switch(event.xbutton.button) {
                    case Button1: {
                        linuxvars.input.trans.mouse_l_press = true;
                        linuxvars.input.pers.mouse_l = true;
                        
                        // NOTE(inso): improves selection dragging (especially in notepad-like mode).
                        // we will still get mouse events when the pointer leaves the window if it's dragging.
                        XGrabPointer(
                                     x11vars.dpy,
                                     x11vars.win,
                                     True, PointerMotionMask | ButtonPressMask | ButtonReleaseMask,
                                     GrabModeAsync, GrabModeAsync,
                                     None, None, CurrentTime);
                        
                    } break;
                    
                    case Button2: {
                        linuxvars.input.trans.mouse_m_press = true;
                        linuxvars.input.pers.mouse_m = true;
                    } break;
                    
                    case Button3: {
                        linuxvars.input.trans.mouse_r_press = true;
                        linuxvars.input.pers.mouse_r = true;
                    } break;
                    
                    case Button4: {
                        linuxvars.input.trans.mouse_wheel = -100;
                    } break;
                    
                    case Button5: {
                        linuxvars.input.trans.mouse_wheel = +100;
                    } break;
                }
            } break;
            
            case ButtonRelease: {
                should_step = true;
                switch(event.xbutton.button) {
                    case Button1: {
                        linuxvars.input.trans.mouse_l_release = true;
                        linuxvars.input.pers.mouse_l = false;
                        
                        XUngrabPointer(x11vars.dpy, CurrentTime);
                    } break;
                    
                    case Button2: {
                        linuxvars.input.trans.mouse_m_release = true;
                        linuxvars.input.pers.mouse_m = false;
                    } break;
                    
                    case Button3: {
                        linuxvars.input.trans.mouse_r_release = true;
                        linuxvars.input.pers.mouse_r = false;
                    } break;
                }
            } break;
            
            case FocusIn:
            case FocusOut: {
                linuxvars.input.pers.mouse_l = false;
                linuxvars.input.pers.mouse_r = false;
                linuxvars.input.pers.mouse_m = false;
                block_zero_struct(&linuxvars.input.pers.modifiers);
            } break;
            
            case EnterNotify: {
                linuxvars.input.pers.mouse_out_of_window = 0;
            } break;
            
            case LeaveNotify: {
                linuxvars.input.pers.mouse_out_of_window = 1;
            } break;
            
            case ConfigureNotify: {
                i32 w = event.xconfigure.width;
                i32 h = event.xconfigure.height;
                
                if (w != render_target.width || h != render_target.height){
                    should_step = true;
                    render_target.width = w;
                    render_target.height = h;
                }
            } break;
            
            case ClientMessage: {
                Atom atom = event.xclient.data.l[0];
                
                // Window X button clicked
                if(atom == x11vars.atom_WM_DELETE_WINDOW) {
                    should_step = true;
                    linuxvars.input.trans.trying_to_kill = true;
                }
                
                // Notify WM that we're still responding (don't grey our window out).
                else if(atom == x11vars.atom__NET_WM_PING) {
                    event.xclient.window = DefaultRootWindow(x11vars.dpy);
                    XSendEvent(x11vars.dpy,
                               event.xclient.window,
                               False,
                               SubstructureRedirectMask | SubstructureNotifyMask,
                               &event);
                }
            } break;
            
            case SelectionRequest: {
                linux_clipboard_send((XSelectionRequestEvent*)&event);
            } break;
            
            case SelectionNotify: {
                linux_clipboard_recv((XSelectionEvent*)&event);
            } break;
            
            case SelectionClear: {
                if(event.xselectionclear.selection == x11vars.atom_CLIPBOARD) {
                    linalloc_clear(&linuxvars.clipboard_arena);
                    block_zero_struct(&linuxvars.clipboard_contents);
                }
            } break;
            
            case Expose:
            case VisibilityNotify: {
                should_step = true;
            } break;
            
            default: {
                // clipboard update notification - ask for the new content
                if (event.type == x11vars.xfixes_selection_event) {
                    XFixesSelectionNotifyEvent* sne = (XFixesSelectionNotifyEvent*)&event;
                    if (sne->subtype == XFixesSelectionNotify && sne->owner != x11vars.win){
                        XConvertSelection(x11vars.dpy,
                                          x11vars.atom_CLIPBOARD,
                                          x11vars.atom_UTF8_STRING,
                                          x11vars.atom_CLIPBOARD,
                                          x11vars.win,
                                          CurrentTime);
                    }
                }
                
                else if(event.type == x11vars.xkb_event) {
                    XkbEvent* kb = (XkbEvent*)&event;
                    
                    // Keyboard layout changed, refresh lookup table.
                    if(kb->any.xkb_type == XkbStateNotify && kb->state.group != x11vars.xkb_group) {
                        x11vars.xkb_group = kb->state.group;
                        XkbRefreshKeyboardMapping((XkbMapNotifyEvent*)kb);
                        linux_keycode_init();
                    }
                }
            } break;
        }
    }
    
    if(should_step) {
        linux_schedule_step();
    }
}

////////////////////////////////
// The window_* functions.

internal void
window_init(int argc, char** argv, Plat_Settings* settings){
    x11_init(argc, argv, settings);
    linux_keycode_init();
}

// The file descriptor that becomes readable when the window system has events.
internal int
window_event_fd(void){
    return(ConnectionNumber(x11vars.dpy));
}

// The pixel scale: the larger of the horizontal and vertical dots per inch of
// the screen, over 96.
internal f32
window_get_scale(void){
    int scr = DefaultScreen(x11vars.dpy);
    int dw = DisplayWidth(x11vars.dpy, scr);
    int dh = DisplayHeight(x11vars.dpy, scr);
    int dw_mm = DisplayWidthMM(x11vars.dpy, scr);
    int dh_mm = DisplayHeightMM(x11vars.dpy, scr);
    int dpi_x = dw_mm ? dw / (dw_mm / 25.4) : 96;
    int dpi_y = dh_mm ? dh / (dh_mm / 25.4) : 96;
    int dpi = dpi_x > dpi_y ? dpi_x : dpi_y;
    return dpi / 96.0f;
}

internal void
window_show_cursor(i32 show){
    XDefineCursor(x11vars.dpy, x11vars.win, show ? None : x11vars.hidden_cursor);
}

internal b32
window_set_fullscreen(b32 full_screen){
    linux_window_fullscreen(full_screen ? WM_STATE_ADD : WM_STATE_DEL);
    return true;
}

internal b32
window_is_fullscreen(void){
    b32 result = 0;
    
    // NOTE(inso): This will get the "true" state of fullscreen,
    // even if it was toggled outside of 5ed.
    // (e.g. super-F11 on some WMs sets fullscreen for any window/program)
    
    Atom type, *prop;
    unsigned long nitems, pad;
    int fmt;
    int ret = XGetWindowProperty(x11vars.dpy,
                                 x11vars.win,
                                 x11vars.atom__NET_WM_STATE,
                                 0, 32, False, XA_ATOM,
                                 &type, &fmt, &nitems, &pad,
                                 (unsigned char**)&prop);
    
    if(ret == Success && prop){
        result = *prop == x11vars.atom__NET_WM_STATE_FULLSCREEN;
        XFree((unsigned char*)prop);
    }
    
    return result;
}

internal b32
window_has_pending_events(void){
    return XEventsQueued(x11vars.dpy, QueuedAlready) != 0;
}

internal void
window_handle_events(void){
    linux_handle_x11_events();
}

// True when the window system does not announce clipboard changes.
internal b32
window_clipboard_needs_poll(void){
    return !x11vars.has_xfixes;
}

internal void
window_request_clipboard(void){
    XConvertSelection(x11vars.dpy, x11vars.atom_CLIPBOARD, x11vars.atom_UTF8_STRING, x11vars.atom_CLIPBOARD, x11vars.win, CurrentTime);
}

internal void
window_set_title(char* title){
    XStoreName(x11vars.dpy, x11vars.win, title);
}

internal void
window_set_cursor(Application_Mouse_Cursor cursor){
    if (linuxvars.cursor_show){
        XDefineCursor(x11vars.dpy, x11vars.win, x11vars.xcursors[cursor]);
    }
}

internal void
window_swap_buffers(void){
    glXSwapBuffers(x11vars.dpy, x11vars.win);
}
