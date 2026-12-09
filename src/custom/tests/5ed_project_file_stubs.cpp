/*
 * Stubs for the platform layer, for the tests. They have no platform layer.
 * A test includes base/5ed_base.cpp, then this file, then core and custom.
 */
// TOP
#include <stdlib.h>

void system_fatal_error(const char* /*msg*/)
{}

// The golden test defines FIVEED_TEST_FILE_SYSTEM and gives its own
// system_get_path and system_quick_file_attributes, so that the config search
// finds real files.
#if !defined(FIVEED_TEST_FILE_SYSTEM)
String_Const_u8 system_get_path(Arena* /*arena*/, System_Path_Code /*path_code*/)
{ return {}; }
#endif

String_Const_u8 system_get_canonical(Arena* /*arena*/, String_Const_u8 /*name*/)
{ return {}; }

File_List system_get_file_list(Arena* /*arena*/, String_Const_u8 /*directory*/)
{ return {}; }

#if !defined(FIVEED_TEST_FILE_SYSTEM)
File_Attributes system_quick_file_attributes(Arena* /*scratch*/, String_Const_u8 /*file_name*/)
{ return {}; }
#endif

// The reload test reads real files and gives its own versions of these four.
#if !defined(FIVEED_TEST_LOAD_FILES)
b32 system_load_handle(Arena* /*scratch*/, char* /*file_name*/, Plat_Handle* /*out*/)
{ return {}; }

File_Attributes system_load_attributes(Plat_Handle /*handle*/)
{ return {}; }

b32 system_load_file(Plat_Handle /*handle*/, char* /*buffer*/, u32 /*size*/)
{ return {}; }

b32 system_load_close(Plat_Handle /*handle*/)
{ return {}; }
#endif

File_Attributes system_save_file(Arena* /*scratch*/, char* /*file_name*/, String_Const_u8 /*data*/)
{ return {}; }


u64 system_now_time(void)
{ return {}; }

Date_Time system_now_date_time_universal(void)
{ return {}; }

Date_Time system_local_date_time_from_universal(Date_Time* /*date_time*/)
{ return {}; }

Plat_Handle system_wake_up_timer_create(void)
{ return {}; }

void system_wake_up_timer_set(Plat_Handle /*handle*/, u32 /*time_milliseconds*/)
{}

void system_signal_step(u32 /*code*/)
{}

void system_sleep(u64 /*microseconds*/)
{}

String_Const_u8 system_get_clipboard(Arena* /*arena*/, i32 /*index*/)
{ return {}; }

void system_post_clipboard(String_Const_u8 /*str*/, i32 /*index*/)
{}

void system_set_clipboard_catch_all(b32 /*enabled*/)
{}

b32 system_cli_call(Arena* /*scratch*/, char* /*path*/, char* /*script*/, CLI_Handles* /*cli_out*/)
{ return {}; }

void system_cli_begin_update(CLI_Handles* /*cli*/)
{}

b32 system_cli_update_step(CLI_Handles* /*cli*/, char* /*dest*/, u32 /*max*/, u32* /*amount*/)
{ return {}; }

b32 system_cli_end_update(CLI_Handles* /*cli*/)
{ return {}; }

b32 system_pty_open(char */*cwd*/, char **/*argv*/, char **/*extra_env*/, i32 /*cols*/, i32 /*rows*/, Pty_Handles */*out*/)
{ return {}; }

#if !defined(FIVEED_TEST_REAL_RUN)
i32 system_run_capture(char */*cwd*/, char **/*argv*/, char **/*extra_env*/, u8 */*input*/, u64 /*input_size*/,
                       u8 */*out*/, u64 /*out_max*/, u64 *out_size, u8 */*err*/, u64 /*err_max*/, u64 *err_size,
                       i32 *exit_code, i32 /*timeout_ms*/)
{ *out_size = 0; if (err_size != 0){ *err_size = 0; } *exit_code = 127; return 1; }

b32 system_run_start(Run_Job */*job*/)
{ return {}; }

b32 system_run_done(Run_Job */*job*/)
{ return {}; }

void system_run_free(Run_Job */*job*/)
{}
#endif

b32 system_dirwatch_open_depth(char */*root*/, i32 /*max_depth*/, Dir_Watch */*watch*/)
{ return {}; }
b32 system_dirwatch_open(char */*root*/, Dir_Watch */*watch*/)
{ return {}; }

b32 system_dirwatch_next(Dir_Watch */*watch*/, char */*path*/, u32 /*max*/)
{ return {}; }

void system_dirwatch_close(Dir_Watch */*watch*/)
{}

u32 system_pty_read(Pty_Handles */*pty*/, u8 */*dest*/, u32 /*max*/)
{ return {}; }

u32 system_pty_write(Pty_Handles */*pty*/, u8 */*data*/, u32 /*n*/)
{ return {}; }

void system_pty_resize(Pty_Handles */*pty*/, i32 /*cols*/, i32 /*rows*/)
{}

b32 system_pty_poll_exit(Pty_Handles */*pty*/)
{ return {}; }

void system_pty_close(Pty_Handles */*pty*/)
{}

f32 system_get_screen_scale_factor(void)
{ return {}; }

System_Thread system_thread_launch(Thread_Function* /*proc*/, void* /*ptr*/)
{ return {}; }

i32 system_thread_get_id(void)
{ return {}; }

void system_acquire_global_frame_mutex(Thread_Context* /*tctx*/)
{}

void system_release_global_frame_mutex(Thread_Context* /*tctx*/)
{}

System_Mutex system_mutex_make(void)
{ return {}; }

void system_mutex_acquire(System_Mutex /*mutex*/)
{}

void system_mutex_release(System_Mutex /*mutex*/)
{}

System_Condition_Variable system_condition_variable_make(void)
{ return {}; }

void system_condition_variable_wait(System_Condition_Variable /*cv*/, System_Mutex /*mutex*/)
{}

void system_condition_variable_signal(System_Condition_Variable /*cv*/)
{}

// The command line test makes arenas. These two stubs must give real memory.
void* system_memory_allocate(u64 size, String_Const_u8 /*location*/)
{ return(calloc(1, size)); }

void system_memory_free(void* ptr, u64 /*size*/)
{ free(ptr); }

Memory_Annotation system_memory_annotation(Arena* /*arena*/)
{ return {}; }

void system_show_mouse_cursor(i32 /*show*/)
{}

b32 system_set_fullscreen(b32 /*full_screen*/)
{ return {}; }

b32 system_is_fullscreen(void)
{ return {}; }

Input_Modifier_Set system_get_keyboard_modifiers(Arena* /*arena*/)
{ return {}; }

void system_set_key_mode(Key_Mode /*mode*/)
{}

struct Face;
typedef i32 Texture_Kind;

Face* font_make_face(Arena* /*arena*/, Face_Description* /*description*/, f32 /*scale_factor*/)
{ return 0; }

u32 graphics_get_texture(Vec3_i32 /*dim*/, Texture_Kind /*texture_kind*/)
{ return 0; }

b32 graphics_fill_texture(Texture_Kind /*texture_kind*/, u32 /*texture*/, Vec3_i32 /*p*/, Vec3_i32 /*dim*/, void* /*data*/)
{ return 0; }

// BOTTOM
