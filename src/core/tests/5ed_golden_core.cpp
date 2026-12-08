/*
5ed_golden_core.cpp - The base, platform and core half of the golden and code index tests.
*/

// TOP

// This file includes base, a stub platform layer and core. It makes a Models value with
// the parts that the custom layer's loaders need: managed ids, profiles, a
// *messages* buffer and an empty layout. The tests include this file, then
// the custom layer, and call the loaders through the real core API.
// It also gives the two file system functions that the config search needs.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <sys/stat.h>

// The config search list holds this folder (SystemPath_Binary).
// It ends with a slash, like the real platform layer path.
char golden_search_dir[4096] = {};

String_Const_u8
system_get_path(Arena *arena, System_Path_Code path_code){
    String_Const_u8 result = {};
    if (path_code == SystemPath_Binary){
        result = push_string_copy(arena, SCu8(golden_search_dir));
    }
    return(result);
}

File_Attributes
system_quick_file_attributes(Arena *scratch, String_Const_u8 file_name){
    File_Attributes result = {};
    Temp_Memory temp = begin_temp(scratch);
    String_Const_u8 z = push_string_copy(scratch, file_name);
    struct stat st = {};
    if (stat((char*)z.str, &st) == 0){
        result.size = (u64)st.st_size;
        // Only "found" matters to the search. Keep it constant.
        result.last_write_time = 1;
        if (S_ISDIR(st.st_mode)){
            result.flags |= FileAttribute_IsDirectory;
        }
    }
    end_temp(temp);
    return(result);
}

#include "core/5ed_app_target.cpp"

global Thread_Context golden_tctx = {};
global Thread_Context_Extra_Info golden_tctx_info = {};
global Models *golden_models = 0;
global i64 golden_messages_read_pos = 0;

// Makes the core state. try_modify_face sees a thread context with extra info
// and no coroutine, so a font change does nothing (there is no font system).
Application_Links
golden_app_make(void){
    Base_Allocator *allocator = get_base_allocator_system();
    thread_ctx_init(&golden_tctx, ThreadKind_Main, allocator, allocator);
    golden_tctx.user_data = &golden_tctx_info;
    Models *models = models_init();
    golden_models = models;
    models->keep_playing = true;
    profile_init(&models->profile_list);
    managed_ids_init(allocator, &models->managed_id_set);
    Panel *root = layout_initialize(models->arena, &models->layout);
    dll_remove(&root->node);
    lifetime_allocator_init(allocator, &models->lifetime_allocator);
    dynamic_workspace_init(&models->lifetime_allocator, DynamicWorkspace_Global, 0, &models->dynamic_workspace);
    global_history_init(&models->global_history);
    log_init();

    Editing_File *file = push_array_zero(models->arena, Editing_File, 1);
    file->id = 1;
    File_Attributes attributes = {};
    file_create_from_string(&golden_tctx, models, file, SCu8(), attributes);
    models->message_buffer = file;

    Application_Links app = {};
    app.tctx = &golden_tctx;
    app.cmd_context = models;
    return(app);
}

// Returns the *messages* text written since the last call.
String_Const_u8
golden_messages_take(Arena *arena){
    Gap_Buffer *buffer = &golden_models->message_buffer->state.buffer;
    i64 size = buffer_size(buffer);
    String_Const_u8 result = buffer_stringify(arena, buffer, Ii64(golden_messages_read_pos, size));
    golden_messages_read_pos = size;
    return(result);
}

// The core setting that load_config_and_apply writes.
b32
golden_lalt_lctrl_is_altgr(void){
    return(golden_models->settings.lctrl_lalt_is_altgr);
}

// The hook fields that the core calls, in Hook_ID order, and the delta rule
// memory size.
void
golden_core_hooks(Void_Func **out, u64 *delta_rule_memory_size){
    Models *m = golden_models;
    Void_Func *hooks[] = {
        (Void_Func*)m->tick,
        (Void_Func*)m->render_caller,
        (Void_Func*)m->whole_screen_render_caller,
        (Void_Func*)m->delta_rule,
        (Void_Func*)m->buffer_viewer_update,
        (Void_Func*)m->view_event_handler,
        (Void_Func*)m->buffer_name_resolver,
        (Void_Func*)m->begin_buffer,
        (Void_Func*)m->end_buffer,
        (Void_Func*)m->new_file,
        (Void_Func*)m->save_file,
        (Void_Func*)m->buffer_edit_range,
        (Void_Func*)m->buffer_region,
        (Void_Func*)m->layout_func,
        (Void_Func*)m->view_change_buffer,
    };
    for (i32 i = 0; i < ArrayCount(hooks); i += 1){
        out[i] = hooks[i];
    }
    *delta_rule_memory_size = m->delta_rule_memory_size;
}

// BOTTOM
