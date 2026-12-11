#if !defined(FRED_H)
#define FRED_H

#define MAX_VIEWS 16

struct Plat_Settings{
    b8 fullscreen_window;

    i32 window_w;
    i32 window_h;
    i32 window_x;
    i32 window_y;
    b8 set_window_pos;
    b8 set_window_size;
    b8 maximize_window;

    b8 use_hinting;

    char *user_directory;
};

#include "core/5ed_cursor_codes.h"

struct Application_Step_Result{
    Application_Mouse_Cursor mouse_cursor_type;
    b32 lctrl_lalt_is_altgr;
    b32 perform_kill;
    b32 animating;
    b32 has_new_title;
    char *title_string;
    b32 has_new_window_chrome;
    Window_Chrome_Style window_chrome;
};

struct Application_Step_Input{
    b32 first_step;
    f32 dt;
    Mouse_State mouse;
    Input_List events;
    String_Const_u8 clipboard;
    b32 trying_to_kill;
    b32 window_focused;
};

void *app_read_command_line(Thread_Context *tctx, String_Const_u8 current_directory, Plat_Settings *plat_settings, char ***files, i32 **file_count, i32 argc, char **argv);
void app_init(Thread_Context *tctx, Render_Target *target, void *base_ptr, String_Const_u8 current_directory);
Application_Step_Result app_step(Thread_Context *tctx, Render_Target *target, void *base_ptr, Application_Step_Input *input);

#endif
