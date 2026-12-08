// Linux platform layer. Credits: Andrew Chronister (chr) and Alex Baines (inso).

#include <stdio.h>

// 1 builds the Wayland backend (CMake option FIVEED_WAYLAND). The default build is X11 only.
#ifndef FIVEED_WAYLAND_ICON
#define FIVEED_WAYLAND_ICON 0
#endif
#ifndef FIVEED_WAYLAND
#define FIVEED_WAYLAND 0
#endif

#define FPS 60
#define frame_useconds (Million(1) / FPS)

#include "core/5ed_font_interface.h"
#include "core/5ed_font_set.h"
#include "core/5ed_render_target.h"
#include "core/5ed.h"

#include "platform/5ed_font_provider_freetype.h"
#include "platform/5ed_font_provider_freetype.cpp"

#include <dirent.h>
#include <fcntl.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <locale.h>
#include <errno.h>
#include <pthread.h>

#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <poll.h>
#include <signal.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/timerfd.h>
#include <sys/eventfd.h>
#include <sys/syscall.h>

#define Cursor XCursor
#undef function
#undef internal
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/cursorfont.h>
#include <X11/Xatom.h>
#include <X11/extensions/Xfixes.h>
#include <X11/XKBlib.h>
#include <X11/keysym.h>
#define function static
#undef Cursor

#define internal static

#include <GL/glx.h>
#if FIVEED_WAYLAND
#define EGL_NO_X11 1
// The listener structs of the Wayland headers have a member named global.
#pragma push_macro("global")
#undef global
#include <wayland-client.h>
#include <wayland-egl.h>
#include <xkbcommon/xkbcommon.h>
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <wayland-cursor.h>
#include <xkbcommon/xkbcommon-compose.h>
#include <xdg-shell-client-protocol.h>
#include <viewporter-client-protocol.h>
#include <cursor-shape-v1-client-protocol.h>
#include <fractional-scale-v1-client-protocol.h>
#include <text-input-unstable-v3-client-protocol.h>
#include <xdg-decoration-unstable-v1-client-protocol.h>
#if FIVEED_WAYLAND_ICON
#include <xdg-toplevel-icon-v1-client-protocol.h>
#endif
#pragma pop_macro("global")
#endif
#include "platform/opengl/5ed_opengl_context.h"
#include "platform/opengl/5ed_opengl_fail.h"

#ifdef INSO_DEBUG
#define LINUX_FN_DEBUG(fmt, ...) do { \
fprintf(stderr, "%s: " fmt "\n", __func__, ##__VA_ARGS__);\
} while (0)

// Print the assert text, then stop.
#undef AssertBreak
#define AssertBreak(m) ({\
fprintf(stderr, "\n** ASSERTION FAILURE: %s:%d: %s\n\n", __FILE__, __LINE__, #m);\
*((volatile u64*)0) = 0xba771e70ad5;\
})
#else
#define LINUX_FN_DEBUG(...)
#endif


struct Linux_Input_Chunk_Transient {
    Input_List event_list;
    b8 mouse_l_press;
    b8 mouse_l_release;
    b8 mouse_r_press;
    b8 mouse_r_release;
    b8 mouse_m_press;
    b8 mouse_m_release;
    i8 mouse_wheel;
    b8 trying_to_kill;
};

struct Linux_Input_Chunk_Persistent {
    Vec2_i32 mouse;
    Input_Modifier_Set_Fixed modifiers;
    b8 mouse_l;
    b8 mouse_r;
    b8 mouse_m;
    b8 mouse_out_of_window;
};

struct Linux_Input_Chunk {
    Linux_Input_Chunk_Transient trans;
    Linux_Input_Chunk_Persistent pers;
};

struct Linux_Memory_Tracker_Node {
    Linux_Memory_Tracker_Node* prev;
    Linux_Memory_Tracker_Node* next;
    String_Const_u8 location;
    u64 size;
};

struct Linux_Vars {
    Thread_Context tctx;
    Arena frame_arena;
    
    Linux_Input_Chunk input;
    Key_Mode key_mode;
    
    int epoll;
    int step_timer_fd;
    u64 last_step_time;
    
    Application_Mouse_Cursor cursor;
    i32 cursor_show;
    i32 prev_cursor_show;
    
    Node free_linux_objects;
    Node timer_objects;
    
    System_Mutex global_frame_mutex;
    pthread_mutex_t memory_tracker_mutex;
    Linux_Memory_Tracker_Node* memory_tracker_head;
    Linux_Memory_Tracker_Node* memory_tracker_tail;
    int memory_tracker_count;
    
    Arena clipboard_arena;
    String_Const_u8 clipboard_contents;
    b32 received_new_clipboard;
    b32 clipboard_catch_all;
};

global Linux_Vars linuxvars;
global Render_Target render_target;

// An epoll_event data.ptr is one of these event types.

typedef i32 Epoll_Kind;
enum {
    EPOLL_STEP_TIMER,
    EPOLL_WINDOW,
    EPOLL_CLI_PIPE,
    EPOLL_USER_TIMER,
};

// Static tags are for events with no extra data.
// Use container_of when the event needs more fields.

internal Epoll_Kind epoll_tag_step_timer = EPOLL_STEP_TIMER;
internal Epoll_Kind epoll_tag_window = EPOLL_WINDOW;
internal Epoll_Kind epoll_tag_cli_pipe = EPOLL_CLI_PIPE;

typedef i32 Linux_Object_Kind;
enum {
    LinuxObjectKind_ERROR = 0,
    LinuxObjectKind_Timer = 1,
    LinuxObjectKind_Thread = 2,
    LinuxObjectKind_Mutex = 3,
    LinuxObjectKind_ConditionVariable = 4,
};

struct Linux_Object {
    Linux_Object_Kind kind;
    Node node;
    union {
        struct {
            int fd;
            Epoll_Kind epoll_tag;
        } timer;
        struct {
            pthread_t pthread;
            Thread_Function* proc;
            void* ptr;
        } thread;
        pthread_mutex_t mutex;
        pthread_cond_t condition_variable;
    };
};

Linux_Object*
handle_to_object(Plat_Handle ph){
    Linux_Object* obj = 0;
    memcpy(&obj, &ph, sizeof(obj));
    return obj;
}

Plat_Handle
object_to_handle(Linux_Object* obj) {
    Plat_Handle ph = {};
    memcpy(&ph, &obj, sizeof(obj));
    return ph;
}

internal Linux_Object*
linux_alloc_object(Linux_Object_Kind kind){
    Linux_Object* result = NULL;
    
    if (linuxvars.free_linux_objects.next != &linuxvars.free_linux_objects) {
        result = CastFromMember(Linux_Object, node, linuxvars.free_linux_objects.next);
    }
    
    if (result == NULL) {
        i32 count = 512;
        
        Linux_Object* objects = (Linux_Object*)system_memory_allocate(
                                                                      sizeof(Linux_Object) * count,
                                                                      file_name_line_number_lit_u8
                                                                      );
        
        objects[0].node.prev = &linuxvars.free_linux_objects;
        linuxvars.free_linux_objects.next = &objects[0].node;
        for (i32 i = 1; i < count; ++i) {
            objects[i - 1].node.next = &objects[i].node;
            objects[i].node.prev = &objects[i - 1].node;
        }
        objects[count - 1].node.next = &linuxvars.free_linux_objects;
        linuxvars.free_linux_objects.prev = &objects[count - 1].node;
        
        result = CastFromMember(Linux_Object, node, linuxvars.free_linux_objects.next);
    }
    
    Assert(result != 0);
    dll_remove(&result->node);
    block_zero_struct(result);
    result->kind = kind;
    return result;
}

internal int
linux_compare_file_infos(File_Info** a, File_Info** b) {
    b32 a_hidden = (*a)->file_name.str[0] == '.';
    b32 b_hidden = (*b)->file_name.str[0] == '.';
    
    // hidden files lower in list
    if(a_hidden != b_hidden) {
        return a_hidden - b_hidden;
    }
    
    // push_stringf seems to null terminate
    return strcoll((char*)(*a)->file_name.str, (char*)(*b)->file_name.str);
}

internal u64
linux_us_from_timespec(const struct timespec timespec) {
    return timespec.tv_nsec/Thousand(1) + Million(1) * timespec.tv_sec;
}

internal File_Attribute_Flag
linux_convert_file_attribute_flags(int mode) {
    File_Attribute_Flag result = {};
    MovFlag(mode, S_IFDIR, result, FileAttribute_IsDirectory);
    return result;
}

internal File_Attributes
linux_file_attributes_from_struct_stat(struct stat* file_stat) {
    File_Attributes result = {};
    result.size = file_stat->st_size;
    result.last_write_time = linux_us_from_timespec(file_stat->st_mtim);
    result.flags = linux_convert_file_attribute_flags(file_stat->st_mode);
    return(result);
}

internal void*
linux_thread_proc_start(void* arg) {
    Linux_Object* info = (Linux_Object*)arg;
    Assert(info->kind == LinuxObjectKind_Thread);
    info->thread.proc(info->thread.ptr);
    return NULL;
}

void
system_fatal_error(const char *msg){
    fprintf(stderr, "Fatal Error: %s\n", msg);
    exit(1);
}

// The window system. The X11 backend defines these in linux_5ed_x11.cpp. A
// Wayland backend defines the same functions (see WAYLAND_PLAN.md). Everything
// else in the platform layer calls them and no Xlib or GLX function.
internal void window_init(int argc, char** argv, Plat_Settings* settings);
internal void window_set_clipboard_owner(void);
internal int window_event_fd(void);
internal b32 window_has_pending_events(void);
internal void window_handle_events(void);
internal b32 window_clipboard_needs_poll(void);
internal void window_request_clipboard(void);
internal void window_set_title(char* title);
internal void window_set_cursor(Application_Mouse_Cursor cursor);
internal void window_show_cursor(i32 show);
internal void window_swap_buffers(void);
internal f32 window_get_scale(void);
internal b32 window_set_fullscreen(b32 full_screen);
internal b32 window_is_fullscreen(void);

#include "platform/linux/linux_5ed_functions.cpp"
#include "platform/linux/linux_5ed_pty.cpp"
#include "platform/linux/linux_5ed_dirwatch.cpp"
#include "platform/linux/linux_5ed_run.cpp"

#include <GL/gl.h>
#include "platform/opengl/5ed_opengl_defines.h"
#include "platform/opengl/5ed_opengl_load.h"
#include "platform/opengl/5ed_opengl_render.cpp"

u32
graphics_get_texture(Vec3_i32 dim, Texture_Kind texture_kind){
    return(gl__get_texture(dim, texture_kind));
}

b32
graphics_fill_texture(Texture_Kind texture_kind, u32 texture, Vec3_i32 p, Vec3_i32 dim, void *data){
    return(gl__fill_texture(texture_kind, texture, p, dim, data));
}

Face*
font_make_face(Arena* arena, Face_Description* description, f32 scale_factor) {
    
    Face_Description local_description = *description;
    String_Const_u8* name = &local_description.font.file_name;
    
    // if description->font.file_name is a relative path, prepend the font directory.
    if(string_get_character(*name, 0) != '/') {
        String_Const_u8 binary = system_get_path(arena, SystemPath_Binary);
        *name = push_u8_stringf(arena, "%.*sfonts/%.*s", string_expand(binary), string_expand(*name));
    }
    
    Face* result = ft__font_make_face(arena, &local_description, scale_factor);
    
    if(!result) {
        char msg[4096];
        snprintf(msg, sizeof(msg), "Unable to load font: %.*s", string_expand(*name));
        system_fatal_error(msg);
    }
    
    return(result);
}

#if FIVEED_WAYLAND
// A window backend can add file descriptors of its own (the pipes of the
// clipboard on Wayland). A ready descriptor calls window_handle_events.
// events is EPOLLIN or EPOLLOUT; the descriptor is level triggered.
internal void
linux_window_watch_fd(int fd, u32 events){
    struct epoll_event e = {};
    e.events = events;
    e.data.ptr = &epoll_tag_window;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, fd, &e);
}

internal void
linux_window_unwatch_fd(int fd){
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_DEL, fd, 0);
}
#endif

// The window system backends.
#include "platform/linux/linux_5ed_x11.cpp"
#if FIVEED_WAYLAND
#include "platform/linux/linux_5ed_wayland.cpp"
#endif

// The backend is chosen when the window opens. Without FIVEED_WAYLAND it is X11.
typedef i32 Window_Backend;
enum {
    WindowBackend_X11,
    WindowBackend_Wayland,
};
global Window_Backend window_backend = WindowBackend_X11;

#if FIVEED_WAYLAND
#define WINDOW_CALL(name, ...) (window_backend == WindowBackend_Wayland)?wayland_window_##name(__VA_ARGS__):x11_window_##name(__VA_ARGS__)
#else
#define WINDOW_CALL(name, ...) x11_window_##name(__VA_ARGS__)
#endif

// FIVEED_BACKEND=wayland or x11 chooses. Without it, Wayland is tried first when
// WAYLAND_DISPLAY is set, and X11 is the fallback.
internal void
window_init(int argc, char** argv, Plat_Settings* settings){
#if FIVEED_WAYLAND
    const char* want = getenv("FIVEED_BACKEND");
    b32 force_x11 = (want != 0 && strcmp(want, "x11") == 0);
    b32 force_wayland = (want != 0 && strcmp(want, "wayland") == 0);
    const char* wayland_display = getenv("WAYLAND_DISPLAY");
    if (!force_x11 && (force_wayland || (wayland_display != 0 && wayland_display[0] != 0))){
        if (wayland_window_init(argc, argv, settings)){
            window_backend = WindowBackend_Wayland;
            return;
        }
        if (force_wayland){
            system_fatal_error("FIVEED_BACKEND=wayland: could not connect to a Wayland compositor.");
        }
    }
#endif
    window_backend = WindowBackend_X11;
    x11_window_init(argc, argv, settings);
}

internal int window_event_fd(void){ return(WINDOW_CALL(event_fd)); }
internal b32 window_has_pending_events(void){ return(WINDOW_CALL(has_pending_events)); }
internal void window_handle_events(void){ WINDOW_CALL(handle_events); }
internal b32 window_clipboard_needs_poll(void){ return(WINDOW_CALL(clipboard_needs_poll)); }
internal void window_request_clipboard(void){ WINDOW_CALL(request_clipboard); }
internal void window_set_clipboard_owner(void){ WINDOW_CALL(set_clipboard_owner); }
internal void window_set_title(char* title){ WINDOW_CALL(set_title, title); }
internal void window_set_cursor(Application_Mouse_Cursor cursor){ WINDOW_CALL(set_cursor, cursor); }
internal void window_show_cursor(i32 show){ WINDOW_CALL(show_cursor, show); }
internal void window_swap_buffers(void){ WINDOW_CALL(swap_buffers); }
internal f32 window_get_scale(void){ return(WINDOW_CALL(get_scale)); }
internal b32 window_set_fullscreen(b32 full_screen){ return(WINDOW_CALL(set_fullscreen, full_screen)); }
internal b32 window_is_fullscreen(void){ return(WINDOW_CALL(is_fullscreen)); }

internal void
linux_epoll_init(void) {
    struct epoll_event e = {};
    e.events = EPOLLIN | EPOLLET;
    
    linuxvars.step_timer_fd = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK);
    linuxvars.epoll = epoll_create(16);
    
    e.data.ptr = &epoll_tag_window;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, window_event_fd(), &e);
    
    e.data.ptr = &epoll_tag_step_timer;
    epoll_ctl(linuxvars.epoll, EPOLL_CTL_ADD, linuxvars.step_timer_fd, &e);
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
    window_set_clipboard_owner();
}

void
system_set_clipboard_catch_all(b32 enabled){
    LINUX_FN_DEBUG("%d", enabled);
    linuxvars.clipboard_catch_all = !!enabled;
}

internal b32
linux_epoll_process(struct epoll_event* events, int num_events) {
    b32 do_step = false;
    
    for (int i = 0; i < num_events; ++i){
        struct epoll_event* ev = events + i;
        Epoll_Kind* tag = (Epoll_Kind*)ev->data.ptr;
        
        switch (*tag){
            case EPOLL_WINDOW: {
                window_handle_events();
            } break;
            
            case EPOLL_STEP_TIMER: {
                u64 count;
                int ret;
                do {
                    ret = read(linuxvars.step_timer_fd, &count, 8);
                } while (ret != -1 || errno != EAGAIN);
                do_step = true;
            } break;
            
            case EPOLL_CLI_PIPE: {
                linux_schedule_step();
            } break;
            
            case EPOLL_USER_TIMER: {
                Linux_Object* obj = CastFromMember(Linux_Object, timer.epoll_tag, tag);
                close(obj->timer.fd);
                obj->timer.fd = -1;
                linux_schedule_step();
            } break;
        }
    }
    
    return do_step;
}

int
main(int argc, char **argv){
    
    pthread_mutexattr_t attr;
    pthread_mutexattr_init(&attr);
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE);
    pthread_mutex_init(&linuxvars.memory_tracker_mutex, &attr);
    
    {
        Base_Allocator* alloc = get_base_allocator_system();
        thread_ctx_init(&linuxvars.tctx, ThreadKind_Main, alloc);
    }
    
    linuxvars.frame_arena = make_arena_system();
    linuxvars.clipboard_arena = make_arena_system();
    render_target.arena = make_arena_system(KB(256));
    
    linuxvars.cursor_show = MouseCursorShow_Always;
    linuxvars.prev_cursor_show = MouseCursorShow_Always;
    
    dll_init_sentinel(&linuxvars.free_linux_objects);
    dll_init_sentinel(&linuxvars.timer_objects);
    
    linuxvars.clipboard_catch_all = false;
    
    Plat_Settings plat_settings = {};
    void *base_ptr = 0;
    {
        Scratch_Block scratch(&linuxvars.tctx);
        String_Const_u8 curdir = system_get_path(scratch, SystemPath_CurrentDirectory);
        
        char **files = 0;
        i32 *file_count = 0;
        base_ptr = app_read_command_line(&linuxvars.tctx, curdir, &plat_settings, &files, &file_count, argc, argv);
    }
    
    // -U replaces the config directory only.
    if (plat_settings.user_directory != 0){
        lnx_override_user_directory = plat_settings.user_directory;
    }
    
    window_init(argc, argv, &plat_settings);
    linux_epoll_init();
    
    {
        Scratch_Block scratch(&linuxvars.tctx);
        String_Const_u8 curdir = system_get_path(scratch, SystemPath_CurrentDirectory);
        app_init(&linuxvars.tctx, &render_target, base_ptr, curdir);
    }
    
    linuxvars.global_frame_mutex = system_mutex_make();
    system_mutex_acquire(linuxvars.global_frame_mutex);
    
    linux_schedule_step();
    b32 first_step = true;
    
    for (;;) {
        
        if (window_has_pending_events()){
            window_handle_events();
        }
        
        system_mutex_release(linuxvars.global_frame_mutex);
        
        struct epoll_event events[16];
        int num_events = epoll_wait(linuxvars.epoll, events, ArrayCount(events), -1);
        
        system_mutex_acquire(linuxvars.global_frame_mutex);
        
        if (num_events == -1){
            if (errno != EINTR){
                perror("epoll_wait");
            }
            continue;
        }
        
        if(!linux_epoll_process(events, num_events)) {
            continue;
        }
        
        linuxvars.last_step_time = system_now_time();
        
        // Ask the window system for the clipboard on the first step, or each step without XFixes.
        if (first_step || (window_clipboard_needs_poll() && linuxvars.clipboard_catch_all)){
            window_request_clipboard();
        }
        
        Application_Step_Input input = {};
        
        if (linuxvars.received_new_clipboard && linuxvars.clipboard_catch_all){
            input.clipboard = linuxvars.clipboard_contents;
        }
        linuxvars.received_new_clipboard = false;
        
        input.first_step = first_step;
        input.dt = frame_useconds/1000000.f; // variable?
        input.events = linuxvars.input.trans.event_list;
        input.trying_to_kill = linuxvars.input.trans.trying_to_kill;
        
        input.mouse.out_of_window = linuxvars.input.pers.mouse_out_of_window;
        input.mouse.p = linuxvars.input.pers.mouse;
        input.mouse.l = linuxvars.input.pers.mouse_l;
        input.mouse.r = linuxvars.input.pers.mouse_r;
        input.mouse.m = linuxvars.input.pers.mouse_m;
        input.mouse.press_l = linuxvars.input.trans.mouse_l_press;
        input.mouse.release_l = linuxvars.input.trans.mouse_l_release;
        input.mouse.press_r = linuxvars.input.trans.mouse_r_press;
        input.mouse.release_r = linuxvars.input.trans.mouse_r_release;
        input.mouse.press_m = linuxvars.input.trans.mouse_m_press;
        input.mouse.release_m = linuxvars.input.trans.mouse_m_release;
        input.mouse.wheel = linuxvars.input.trans.mouse_wheel;
        
        Application_Step_Result result = app_step(&linuxvars.tctx, &render_target, base_ptr, &input);
        
        if (result.perform_kill){
            break;
        }
        
        if (result.has_new_title){
            window_set_title(result.title_string);
        }
        
        if (result.mouse_cursor_type != linuxvars.cursor && !linuxvars.input.pers.mouse_l){
            window_set_cursor(result.mouse_cursor_type);
            linuxvars.cursor = result.mouse_cursor_type;
        }
        
        gl_render(&render_target);
        window_swap_buffers();
        
        // TODO(allen): don't let the screen size change until HERE after the render
        
        if (result.animating){
            linux_schedule_step();
        }
        
        first_step = false;
        
        linalloc_clear(&linuxvars.frame_arena);
        block_zero_struct(&linuxvars.input.trans);
    }
    
    return 0;
}

// Keep this indent style.
// vim: et:ts=4:sts=4:sw=4
