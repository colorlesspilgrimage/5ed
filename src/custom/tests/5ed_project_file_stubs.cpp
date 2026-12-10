#include <stdlib.h>

void system_fatal_error(const char* )
{}

#if !defined(FIVEED_TEST_FILE_SYSTEM)
String_Const_u8 system_get_path(Arena* , System_Path_Code )
{ return {}; }
#endif

String_Const_u8 system_get_canonical(Arena* , String_Const_u8 )
{ return {}; }

File_List system_get_file_list(Arena* , String_Const_u8 )
{ return {}; }

#if !defined(FIVEED_TEST_FILE_SYSTEM)
File_Attributes system_quick_file_attributes(Arena* , String_Const_u8 )
{ return {}; }
#endif

#if !defined(FIVEED_TEST_LOAD_FILES)
b32 system_load_handle(Arena* , char* , Plat_Handle* )
{ return {}; }

File_Attributes system_load_attributes(Plat_Handle )
{ return {}; }

b32 system_load_file(Plat_Handle , char* , u32 )
{ return {}; }

b32 system_load_close(Plat_Handle )
{ return {}; }
#endif

File_Attributes system_save_file(Arena* , char* , String_Const_u8 )
{ return {}; }

u64 system_now_time(void)
{ return {}; }

Date_Time system_now_date_time_universal(void)
{ return {}; }

Date_Time system_local_date_time_from_universal(Date_Time* )
{ return {}; }

Plat_Handle system_wake_up_timer_create(void)
{ return {}; }

void system_wake_up_timer_set(Plat_Handle , u32 )
{}

void system_signal_step(u32 )
{}

void system_sleep(u64 )
{}

String_Const_u8 system_get_clipboard(Arena* , i32 )
{ return {}; }

void system_post_clipboard(String_Const_u8 , i32 )
{}

void system_set_clipboard_catch_all(b32 )
{}

b32 system_cli_call(Arena* , char* , char** , CLI_Handles* )
{ return {}; }

void system_cli_begin_update(CLI_Handles* )
{}

b32 system_cli_update_step(CLI_Handles* , char* , u32 , u32* )
{ return {}; }

b32 system_cli_end_update(CLI_Handles* )
{ return {}; }

b32 system_pty_open(char *, char **, char **, i32 , i32 , Pty_Handles *)
{ return {}; }

#if !defined(FIVEED_TEST_REAL_RUN)
i32 system_run_capture(char *, char **, char **, u8 *, u64 ,
                       u8 *, u64 , u64 *out_size, u8 *, u64 , u64 *err_size,
                       i32 *exit_code, i32 )
{ *out_size = 0; if (err_size != 0){ *err_size = 0; } *exit_code = 127; return 1; }

b32 system_run_start(Run_Job *)
{ return {}; }

b32 system_run_done(Run_Job *)
{ return {}; }

void system_run_free(Run_Job *)
{}
#endif

b32 system_dirwatch_open_depth(char *, i32 , Dir_Watch *)
{ return {}; }
b32 system_dirwatch_open(char *, Dir_Watch *)
{ return {}; }

b32 system_dirwatch_next(Dir_Watch *, char *, u32 )
{ return {}; }

void system_dirwatch_close(Dir_Watch *)
{}

u32 system_pty_read(Pty_Handles *, u8 *, u32 )
{ return {}; }

u32 system_pty_write(Pty_Handles *, u8 *, u32 )
{ return {}; }

void system_pty_resize(Pty_Handles *, i32 , i32 )
{}

b32 system_pty_poll_exit(Pty_Handles *)
{ return {}; }

void system_pty_close(Pty_Handles *)
{}

f32 system_get_screen_scale_factor(void)
{ return {}; }

System_Thread system_thread_launch(Thread_Function* , void* )
{ return {}; }

i32 system_thread_get_id(void)
{ return {}; }

void system_acquire_global_frame_mutex(Thread_Context* )
{}

void system_release_global_frame_mutex(Thread_Context* )
{}

System_Mutex system_mutex_make(void)
{ return {}; }

void system_mutex_acquire(System_Mutex )
{}

void system_mutex_release(System_Mutex )
{}

System_Condition_Variable system_condition_variable_make(void)
{ return {}; }

void system_condition_variable_wait(System_Condition_Variable , System_Mutex )
{}

void system_condition_variable_signal(System_Condition_Variable )
{}

void* system_memory_allocate(u64 size, String_Const_u8 )
{ return(calloc(1, size)); }

void system_memory_free(void* ptr, u64 )
{ free(ptr); }

Memory_Annotation system_memory_annotation(Arena* )
{ return {}; }

void system_show_mouse_cursor(i32 )
{}

b32 system_set_fullscreen(b32 )
{ return {}; }

b32 system_is_fullscreen(void)
{ return {}; }

Input_Modifier_Set system_get_keyboard_modifiers(Arena* )
{ return {}; }

void system_set_key_mode(Key_Mode )
{}

struct Face;
typedef i32 Texture_Kind;

Face* font_make_face(Arena* , Face_Description* , f32 )
{ return 0; }

u32 graphics_get_texture(Vec3_i32 , Texture_Kind )
{ return 0; }

b32 graphics_fill_texture(Texture_Kind , u32 , Vec3_i32 , Vec3_i32 , void* )
{ return 0; }
