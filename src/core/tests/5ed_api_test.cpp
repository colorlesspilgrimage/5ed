/*
5ed_api_test.cpp - Characterization test of the core API (test_api).
*/

// TOP

// Usage: test_api <golden-file>
// The test includes the core translation unit. It makes a Models value with a
// working set, the four start buffers, a buffer of its own and two views in a
// split layout. The views have no coroutine and no face, so the test calls
// only API functions that need neither. It calls every such API function with
// invalid buffer, view, panel, scope, object and text layout IDs, and many of
// them with valid IDs. Each result is one line of text. The lines must equal
// the golden file. FIVEED_GOLDEN_UPDATE=1 writes the golden file instead.

// The custom layer calls some core functions. This test does not include it.
#pragma GCC diagnostic ignored "-Wunused-function"
#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"
#include "core/5ed_app_target.cpp"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <algorithm>

// The core layer calls this function of the custom layer.
// The test does not start the custom layer.
void
custom_layer_init(Application_Links */*app*/){}

global std::string out;

function void
emit(const char *fmt, ...){
    char line[1024];
    va_list args;
    va_start(args, fmt);
    vsnprintf(line, sizeof(line), fmt, args);
    va_end(args);
    out += line;
    out += "\n";
}

// Quoted, with newlines written as \n.
function std::string
str(String_Const_u8 s){
    std::string r = "\"";
    for (u64 i = 0; i < s.size; i += 1){
        if (s.str[i] == '\n'){
            r += "\\n";
        }
        else{
            r += (char)s.str[i];
        }
    }
    return(r + "\"");
}

function std::string
rect(Rect_f32 r){
    char b[128];
    snprintf(b, sizeof(b), "rect(%g %g %g %g)", r.x0, r.y0, r.x1, r.y1);
    return(b);
}

function std::string
match(String_Match m){
    char b[128];
    snprintf(b, sizeof(b), "match(next=%d buffer=%d id=%d flags=%u range=%lld..%lld)",
             m.next != 0, m.buffer, m.string_id, (u32)m.flags,
             (long long)m.range.min, (long long)m.range.max);
    return(b);
}

function std::string
cursor(Buffer_Cursor c){
    char b[128];
    snprintf(b, sizeof(b), "cursor(%lld %lld %lld)", (long long)c.pos, (long long)c.line, (long long)c.col);
    return(b);
}

function std::string
point(Buffer_Point p){
    char b[128];
    snprintf(b, sizeof(b), "point(%lld %g %g)", (long long)p.line_number, p.pixel_shift.x, p.pixel_shift.y);
    return(b);
}

function std::string
context(View_Context c){
    char b[128];
    snprintf(b, sizeof(b), "ctx(render=%d delta=%d size=%llu hides=%d mapping=%d map=%lld)",
             c.render_caller != 0, c.delta_rule != 0, (unsigned long long)c.delta_rule_memory_size,
             c.hides_buffer, c.mapping != 0, (long long)c.map_id);
    return(b);
}

function std::string
record(Record_Info r){
    char b[512];
    if (r.error == 0 && r.kind == RecordKind_Single){
        snprintf(b, sizeof(b), "record(error=%d kind=%d pos=%lld edit=%d fwd=%s bwd=%s first=%lld)",
                 r.error, r.kind, (long long)r.pos_before_edit, r.edit_number,
                 str(r.single_string_forward).c_str(), str(r.single_string_backward).c_str(),
                 (long long)r.single_first);
    }
    else if (r.error == 0 && r.kind == RecordKind_Group){
        snprintf(b, sizeof(b), "record(error=%d kind=%d pos=%lld edit=%d count=%d)",
                 r.error, r.kind, (long long)r.pos_before_edit, r.edit_number, r.group_count);
    }
    else{
        snprintf(b, sizeof(b), "record(error=%d kind=%d pos=%lld edit=%d)",
                 r.error, r.kind, (long long)r.pos_before_edit, r.edit_number);
    }
    return(b);
}

function std::string
match_list(String_Match_List list){
    std::string r = "list(count=" + std::to_string(list.count);
    for (String_Match *m = list.first; m != 0; m = m->next){
        r += " " + std::to_string(m->range.min) + ".." + std::to_string(m->range.max);
    }
    return(r + ")");
}

global Thread_Context tctx = {};
global Thread_Context_Extra_Info tctx_info = {};

function View*
make_view(Models *models, Panel *panel, Editing_File *file){
    View *view = live_set_alloc_view(&models->lifetime_allocator, &models->view_set, panel);
    view->file = file;
    view->node_arena = make_arena_system();
    View_Context ctx = {};
    view_push_context(view, &ctx);
    view->cursor_margin = V2f32(0.f, 0.f);
    view->cursor_push_in_multiplier = V2f32(1.5f, 1.5f);
    return(view);
}

// The parts of app_init that need no fonts, no threads and no custom layer.
function Models*
setup(void){
    Base_Allocator *allocator = get_base_allocator_system();
    thread_ctx_init(&tctx, ThreadKind_Main, allocator);
    tctx.user_data = &tctx_info;
    Models *models = models_init();
    models->keep_playing = true;
    models->virtual_event_arena = make_arena_system();
    managed_ids_init(allocator, &models->managed_id_set);
    font_set_init(&models->font_set);
    Arena *arena = models->arena;
    models->view_set.max = MAX_VIEWS;
    models->view_set.views = push_array_zero(arena, View, models->view_set.max);
    dll_init_sentinel(&models->view_set.free_sentinel);
    for (i32 i = models->view_set.max - 1; i >= 0; i -= 1){
        dll_insert(&models->view_set.free_sentinel, models->view_set.views + i);
    }
    lifetime_allocator_init(allocator, &models->lifetime_allocator);
    dynamic_workspace_init(&models->lifetime_allocator, DynamicWorkspace_Global, 0, &models->dynamic_workspace);
    working_set_init(models, &models->working_set);
    global_history_init(&models->global_history);
    text_layout_init(&tctx, &models->text_layouts);
    log_init();
    models->title_capacity = KB(4);
    models->title_space = push_array_zero(arena, char, models->title_capacity);
    hot_directory_init(arena, &models->hot_directory, string_u8_litexpr("/api/test/"));
    child_process_container_init(allocator, &models->child_processes);

    struct{ String_Const_u8 name; Editing_File **ptr; b32 read_only; } init_files[] = {
        { string_u8_litexpr("*messages*"), &models->message_buffer , true , },
        { string_u8_litexpr("*scratch*") , &models->scratch_buffer , false, },
        { string_u8_litexpr("*log*")     , &models->log_buffer     , true , },
        { string_u8_litexpr("*keyboard*"), &models->keyboard_buffer, true , },
    };
    for (i32 i = 0; i < ArrayCount(init_files); i += 1){
        Editing_File *file = working_set_allocate_file(&models->working_set, &models->lifetime_allocator);
        buffer_bind_name(&tctx, models, arena, &models->working_set, file, init_files[i].name);
        *init_files[i].ptr = file;
        File_Attributes attributes = {};
        file_create_from_string(&tctx, models, file, SCu8(), attributes);
        if (init_files[i].read_only){
            file->settings.read_only = true;
            history_free(&tctx, &file->state.history);
        }
        file->settings.never_kill = true;
        file_set_unimportant(file, true);
    }
    return(models);
}

// Matches the letter 'w' only.
global Character_Predicate predicate_w = {};

global Buffer_ID bad_buffers[] = { 0, 99, -1 };
global View_ID bad_views[] = { 0, 5, 99, -1 };
global Panel_ID bad_panels[] = { 0, 99 };
global u64 bad_scopes[] = { 0, 12345, ((u64)99 << 32) | 1 };

#define FOR_BAD(T, list) for (i32 _i = 0; _i < ArrayCount(list); _i += 1) for (T id = list[_i], _once = 1; _once; _once = 0)

// The buffer functions with a given buffer id.
function void
buffer_calls(Application_Links *app, Buffer_ID id){
    Scratch_Block scratch(app);
    emit("buffer %d", id);
    emit("  buffer_exists %d", api_file(app, id) != 0);
    emit("  buffer_get_size %lld", (long long)buffer_get_size(app, id));
    emit("  buffer_get_line_count %lld", (long long)buffer_get_line_count(app, id));
    emit("  push_buffer_base_name %s", str(push_buffer_base_name(app, scratch, id)).c_str());
    emit("  push_buffer_unique_name %s", str(push_buffer_unique_name(app, scratch, id)).c_str());
    emit("  push_buffer_file_name %s", str(push_buffer_file_name(app, scratch, id)).c_str());
    emit("  buffer_get_dirty_state %u", (u32)buffer_get_dirty_state(app, id));
    emit("  buffer_get_managed_scope %d", buffer_get_managed_scope(app, id) != 0);
    emit("  get_buffer_next(any) %d", get_buffer_next(app, id, Access_Always));
    emit("  get_buffer_next(write) %d", get_buffer_next(app, id, Access_Write));
    u8 mem[16] = {};
    emit("  buffer_read_range(0..0) %d", buffer_read_range(app, id, Ii64(0, 0), mem));
    b32 read = buffer_read_range(app, id, Ii64(0, 3), mem);
    emit("  buffer_read_range(0..3) %d %.3s", read, (char*)mem);
    emit("  buffer_read_range(5..2) %d", buffer_read_range(app, id, Ii64(5, 2), mem));
    emit("  buffer_seek_string(fwd) %s", match(buffer_seek_string(app, id, string_u8_litexpr("lo"), Scan_Forward, 0)).c_str());
    emit("  buffer_seek_string(back) %s", match(buffer_seek_string(app, id, string_u8_litexpr("lo"), Scan_Backward, 100)).c_str());
    emit("  buffer_seek_string(empty) %s", match(buffer_seek_string(app, id, string_u8_litexpr(""), Scan_Forward, 7)).c_str());
    emit("  buffer_seek_character_class(fwd) %s", match(buffer_seek_character_class(app, id, &predicate_w, Scan_Forward, 0)).c_str());
    emit("  buffer_seek_character_class(back) %s", match(buffer_seek_character_class(app, id, &predicate_w, Scan_Backward, 100)).c_str());
    emit("  buffer_pos_at_relative_xy(face 7) %lld", (long long)buffer_pos_at_relative_xy(app, id, 100.f, 7, 1, V2f32(1.f, 1.f)));
    emit("  buffer_relative_box_of_pos(face 7) %s", rect(buffer_relative_box_of_pos(app, id, 100.f, 7, 1, 2)).c_str());
    emit("  buffer_compute_cursor(pos 3) %s", cursor(buffer_compute_cursor(app, id, seek_pos(3))).c_str());
    emit("  buffer_compute_cursor(line 2) %s", cursor(buffer_compute_cursor(app, id, seek_line_col(2, 2))).c_str());
    emit("  buffer_history_get_max_record_index %d", buffer_history_get_max_record_index(app, id));
    emit("  buffer_history_get_current_state_index %d", buffer_history_get_current_state_index(app, id));
    for (i32 i = -1; i <= 3; i += 1){
        emit("  buffer_history_get_record_info(%d) %s", i, record(buffer_history_get_record_info(app, id, i)).c_str());
        emit("  buffer_history_get_group_sub_record(%d, 0) %s", i, record(buffer_history_get_group_sub_record(app, id, i, 0)).c_str());
    }
    emit("  get_face_id %d", get_face_id(app, id));
    emit("  buffer_set_face(7) %d", buffer_set_face(app, id, 7));
    emit("  buffer_find_all_matches %s", match_list(buffer_find_all_matches(app, scratch, id, 3, Ii64(0, 100), string_u8_litexpr("l"), 0, Scan_Forward)).c_str());
    emit("  buffer_find_all_matches(empty) %s", match_list(buffer_find_all_matches(app, scratch, id, 3, Ii64(0, 100), string_u8_litexpr(""), 0, Scan_Forward)).c_str());
}

// The buffer functions that change state, with an invalid buffer id.
function void
bad_buffer_writes(Application_Links *app, Buffer_ID id){
    emit("bad buffer writes %d", id);
    emit("  buffer_replace_range %d", buffer_replace_range(app, id, Ii64(0, 0), string_u8_litexpr("x")));
    Batch_Edit batch = {};
    batch.edit.text = string_u8_litexpr("x");
    emit("  buffer_batch_edit %d", buffer_batch_edit(app, id, &batch));
    emit("  buffer_set_layout %d", buffer_set_layout(app, id, 0));
    emit("  buffer_clear_layout_cache %d", buffer_clear_layout_cache(app, id));
    emit("  buffer_set_setting %d", buffer_set_setting(app, id, BufferSetting_ReadOnly, 1));
    emit("  buffer_send_end_signal %d", buffer_send_end_signal(app, id));
    emit("  buffer_save %d", buffer_save(app, id, string_u8_litexpr("/nonexistent/x"), 0));
    emit("  buffer_kill %d", buffer_kill(app, id, 0));
    emit("  buffer_reopen %d", buffer_reopen(app, id, 0));
    emit("  buffer_history_set_current_state_index %d", buffer_history_set_current_state_index(app, id, 0));
    emit("  buffer_history_merge_record_range %d", buffer_history_merge_record_range(app, id, 1, 2, 0));
    emit("  child_process_set_target_buffer %d", child_process_set_target_buffer(app, 1, id, 0));
    emit("  text_layout_create %llu", (unsigned long long)text_layout_create(app, id, Rf32(0, 0, 100, 100), Buffer_Point{1, {}}));
}

// The view functions with a given view id. Only those that need no layout
// when the view is valid.
function void
view_calls(Application_Links *app, View_ID id){
    emit("view %d", id);
    emit("  view_exists %d", api_view(app, id) != 0);
    emit("  view_get_buffer(any) %d", view_get_buffer(app, id, Access_Always));
    emit("  view_get_buffer(write) %d", view_get_buffer(app, id, Access_Write));
    emit("  view_get_cursor_pos %lld", (long long)view_get_cursor_pos(app, id));
    emit("  view_get_mark_pos %lld", (long long)view_get_mark_pos(app, id));
    emit("  view_get_preferred_x %g", view_get_preferred_x(app, id));
    emit("  view_get_screen_rect %s", rect(view_get_screen_rect(app, id)).c_str());
    emit("  view_get_panel %d", view_get_panel(app, id));
    emit("  get_view_next(any) %d", get_view_next(app, id, Access_Always));
    emit("  get_view_next(write) %d", get_view_next(app, id, Access_Write));
    emit("  get_view_prev(any) %d", get_view_next_or_prev(app, id, Access_Always, true));
    emit("  get_view_prev(write) %d", get_view_next_or_prev(app, id, Access_Write, true));
    Buffer_Scroll scroll = view_get_buffer_scroll(app, id);
    emit("  view_get_buffer_scroll %s %s", point(scroll.position).c_str(), point(scroll.target).c_str());
    for (i32 s = 0; s <= 4; s += 1){
        i64 value = -7;
        b32 r = view_get_setting(app, id, (View_Setting_ID)s, &value);
        emit("  view_get_setting(%d) %d %lld", s, r, (long long)value);
    }
    emit("  view_get_managed_scope %d", view_get_managed_scope(app, id) != 0);
    emit("  view_compute_cursor(pos 3) %s", cursor(view_compute_cursor(app, id, seek_pos(3))).c_str());
    Vec2_f32 margin = V2f32(-1.f, -1.f);
    Vec2_f32 push = V2f32(-1.f, -1.f);
    b32 r = view_get_camera_bounds(app, id, &margin, &push);
    emit("  view_get_camera_bounds %d %g %g %g %g", r, margin.x, margin.y, push.x, push.y);
    emit("  view_current_context %s", context(view_current_context(app, id)).c_str());
    emit("  view_current_context_hook_memory(delta) %llu", (unsigned long long)view_current_context_hook_memory(app, id, HookID_DeltaRule).size);
    emit("  view_current_context_hook_memory(tick) %llu", (unsigned long long)view_current_context_hook_memory(app, id, HookID_Tick).size);
    Query_Bar *ptrs[4] = {};
    Query_Bar_Ptr_Array array = {ptrs, -3};
    r = get_active_query_bars(app, id, 4, &array);
    emit("  get_active_query_bars %d %d", r, array.count);
}

// The view functions that change state, with an invalid view id.
function void
bad_view_writes(Application_Links *app, View_ID id){
    emit("bad view writes %d", id);
    emit("  view_set_preferred_x %d", view_set_preferred_x(app, id, 3.f));
    emit("  view_set_active %d", view_set_active(app, id));
    emit("  view_enqueue_command_function %d", view_enqueue_command_function(app, id, 0));
    emit("  view_set_setting %d", view_set_setting(app, id, ViewSetting_ShowWhitespace, 1));
    emit("  view_set_camera_bounds %d", view_set_camera_bounds(app, id, V2f32(1, 1), V2f32(2, 2)));
    emit("  view_set_cursor %d", view_set_cursor(app, id, seek_pos(1)));
    Buffer_Scroll scroll = {};
    emit("  view_set_buffer_scroll %d", view_set_buffer_scroll(app, id, scroll, SetBufferScroll_NoCursorChange));
    emit("  view_set_mark %d", view_set_mark(app, id, seek_pos(1)));
    emit("  view_set_buffer %d", view_set_buffer(app, id, 1, 0));
    View_Context ctx = {};
    emit("  view_push_context %d", view_push_context(app, id, &ctx));
    emit("  view_pop_context %d", view_pop_context(app, id));
    emit("  view_alter_context %d", view_alter_context(app, id, &ctx));
    emit("  view_close %d", view_close(app, id));
    emit("  view_line_y_difference %g", view_line_y_difference(app, id, 1, 2));
    Line_Shift_Vertical shift = view_line_shift_y(app, id, 3, 4.f);
    emit("  view_line_shift_y %lld %g", (long long)shift.line, shift.y_delta);
    emit("  view_pos_at_relative_xy %lld", (long long)view_pos_at_relative_xy(app, id, 1, V2f32(1, 1)));
    emit("  view_relative_box_of_pos %s", rect(view_relative_box_of_pos(app, id, 1, 2)).c_str());
    emit("  view_padded_box_of_pos %s", rect(view_padded_box_of_pos(app, id, 1, 2)).c_str());
    emit("  view_relative_character_from_pos %lld", (long long)view_relative_character_from_pos(app, id, 1, 2));
    emit("  view_pos_from_relative_character %lld", (long long)view_pos_from_relative_character(app, id, 1, 2));
    emit("  view_get_buffer_region %s", rect(view_get_buffer_region(app, id)).c_str());
    clear_all_query_bars(app, id);
    emit("  clear_all_query_bars done");
}

function void
panel_calls(Application_Links *app, Panel_ID id){
    emit("panel %d", id);
    emit("  panel_get_view(any) %d", panel_get_view(app, id, Access_Always));
    emit("  panel_get_view(write) %d", panel_get_view(app, id, Access_Write));
    emit("  panel_get_parent %d", panel_get_parent(app, id));
    emit("  panel_get_child(min) %d", panel_get_child(app, id, Side_Min));
    emit("  panel_get_child(max) %d", panel_get_child(app, id, Side_Max));
}

function void
bad_panel_writes(Application_Links *app, Panel_ID id){
    emit("bad panel writes %d", id);
    emit("  panel_split %d", panel_split(app, id, Dimension_X));
    emit("  panel_set_split %d", panel_set_split(app, id, PanelSplitKind_Ratio_Min, 0.25f));
    emit("  panel_swap_children %d", panel_swap_children(app, id));
}

function void
scope_calls(Application_Links *app, Managed_Scope scope, Managed_ID id){
    emit("scope %d", scope != 0);
    emit("  managed_scope_allocator %d", managed_scope_allocator(app, scope) != 0);
    void *p = managed_scope_get_attachment(app, scope, id, 8);
    emit("  managed_scope_get_attachment %d", p != 0);
    emit("  managed_scope_get_attachment again same %d", managed_scope_get_attachment(app, scope, id, 8) == p);
    emit("  managed_scope_attachment_erase %d", managed_scope_attachment_erase(app, scope, id));
    Managed_Object object = alloc_managed_memory_in_scope(app, scope, 4, 3);
    emit("  alloc_managed_memory_in_scope %d", object != 0);
    emit("  managed_object_get_item_size %u", managed_object_get_item_size(app, object));
    emit("  managed_object_get_item_count %u", managed_object_get_item_count(app, object));
    emit("  managed_object_get_pointer %d", managed_object_get_pointer(app, object) != 0);
    emit("  managed_object_get_type %d", managed_object_get_type(app, object));
    u32 data[3] = {11, 22, 33};
    u32 back[3] = {};
    emit("  managed_object_store_data %d", managed_object_store_data(app, object, 0, 3, data));
    emit("  managed_object_store_data(past end) %d", managed_object_store_data(app, object, 2, 2, data));
    b32 loaded = managed_object_load_data(app, object, 0, 3, back);
    emit("  managed_object_load_data %d %u %u %u", loaded, back[0], back[1], back[2]);
    emit("  managed_object_load_data(past end) %d", managed_object_load_data(app, object, 1, 3, back));
    emit("  managed_object_free %d", managed_object_free(app, object));
    emit("  managed_object_free again %d", managed_object_free(app, object));
    emit("  managed_object_get_type after free %d", managed_object_get_type(app, object));
}

function void
object_calls(Application_Links *app, Managed_Object object){
    emit("object %llx", (unsigned long long)object);
    emit("  managed_object_get_item_size %u", managed_object_get_item_size(app, object));
    emit("  managed_object_get_item_count %u", managed_object_get_item_count(app, object));
    emit("  managed_object_get_pointer %d", managed_object_get_pointer(app, object) != 0);
    emit("  managed_object_get_type %d", managed_object_get_type(app, object));
    u8 data[64] = {};
    emit("  managed_object_store_data %d", managed_object_store_data(app, object, 0, 1, data));
    emit("  managed_object_load_data %d", managed_object_load_data(app, object, 0, 1, data));
    emit("  managed_object_free %d", managed_object_free(app, object));
}

function void
text_layout_calls(Application_Links *app, Text_Layout_ID id){
    emit("text layout %llu", (unsigned long long)id);
    emit("  text_layout_region %s", rect(text_layout_region(app, id)).c_str());
    Range_i64 range = text_layout_get_visible_range(app, id);
    emit("  text_layout_get_visible_range %lld..%lld", (long long)range.min, (long long)range.max);
    Range_f32 line = text_layout_line_on_screen(app, id, 1);
    emit("  text_layout_line_on_screen %g..%g", line.min, line.max);
    emit("  text_layout_character_on_screen %s", rect(text_layout_character_on_screen(app, id, 1)).c_str());
    paint_text_color(app, id, Ii64(0, 5), 0xFF00FF00);
    paint_text_color_blend(app, id, Ii64(0, 5), 0xFF00FF00, 0.5f);
    emit("  text_layout_free %d", text_layout_erase(&tctx, api_models(app), &api_models(app)->text_layouts, id));
    draw_text_layout(app, id, 0, 0);
}

function void
run(Models *models){
    Application_Links app_ = {};
    Application_Links *app = &app_;
    app->tctx = &tctx;
    app->cmd_context = models;

    // Layout: the root panel split in two, a view in each half.
    Panel *root = layout_initialize(models->arena, &models->layout);
    View *view1 = make_view(models, root, models->scratch_buffer);
    Panel *new_panel = 0;
    b32 split = layout_split_panel(&models->layout, root, true, &new_panel);
    View *view2 = make_view(models, new_panel, models->message_buffer);
    emit("setup split %d views %d %d", split,
         view_get_id(&models->view_set, view1), view_get_id(&models->view_set, view2));

    // Calls without ids.
    emit("get_active_view(any) %d", get_active_view(app, Access_Always));
    emit("get_active_view(write) %d", get_active_view(app, Access_Write));
    emit("get_this_ctx_view %d", get_this_ctx_view(app, Access_Always));
    emit("get_buffer_by_name(*scratch*) %d", get_buffer_by_name(app, string_u8_litexpr("*scratch*"), Access_Always));
    emit("get_buffer_by_name(*messages*, write) %d", get_buffer_by_name(app, string_u8_litexpr("*messages*"), Access_Write));
    emit("get_buffer_by_name(none) %d", get_buffer_by_name(app, string_u8_litexpr("none"), Access_Always));
    emit("get_buffer_by_file_name(none) %d", get_buffer_by_file_name(app, string_u8_litexpr("/none/x"), Access_Always));
    emit("get_thread_context same %d", get_thread_context(app) == &tctx);
    emit("get_largest_face_id %d", models->font_set.next_id_counter - 1);
    Face_Description desc = get_face_description(app, 0);
    emit("get_face_description(0) %d %u %d", (i32)desc.parameters.aa_mode, desc.parameters.pt_size, desc.parameters.hinting);
    desc = get_face_description(app, 5);
    emit("get_face_description(5) %d %u %d", (i32)desc.parameters.aa_mode, desc.parameters.pt_size, desc.parameters.hinting);
    emit("get_face_metrics(5) %g", get_face_metrics(app, 5).line_height);
    emit("get_face_advance_map(5) %d", get_face_advance_map(app, 5).index_count);
    emit("get_face_id(0) %d", get_face_id(app, 0));
    emit("managed_id_declare %llu", (unsigned long long)managed_ids_declare(&models->managed_id_set, string_u8_litexpr("g"), string_u8_litexpr("a")));
    emit("managed_id_declare %llu", (unsigned long long)managed_ids_declare(&models->managed_id_set, string_u8_litexpr("g"), string_u8_litexpr("b")));
    emit("managed_id_declare again %llu", (unsigned long long)managed_ids_declare(&models->managed_id_set, string_u8_litexpr("g"), string_u8_litexpr("a")));
    emit("managed_id_get %llu", (unsigned long long)managed_ids_get(&models->managed_id_set, string_u8_litexpr("g"), string_u8_litexpr("b")));
    emit("managed_id_get(none) %llu", (unsigned long long)managed_ids_get(&models->managed_id_set, string_u8_litexpr("g"), string_u8_litexpr("c")));
    emit("managed_id_group_highest_id %llu", (unsigned long long)managed_ids_group_highest_id(&models->managed_id_set, string_u8_litexpr("g")));
    emit("managed_id_group_highest_id(none) %llu", (unsigned long long)managed_ids_group_highest_id(&models->managed_id_set, string_u8_litexpr("h")));
    {
        Scratch_Block scratch(app);
        emit("push_hot_directory %s", str(push_hot_directory(app, scratch)).c_str());
        hot_directory_set(&models->hot_directory, string_u8_litexpr("/api/other/"));
        emit("push_hot_directory after set %s", str(push_hot_directory(app, scratch)).c_str());
    }
    set_window_title(app, string_u8_litexpr("api test title"));
    emit("set_window_title %d %s", models->has_new_title, models->title_space);
    global_history_adjust_edit_grouping_counter(&models->global_history, 1);
    emit("global_history_edit_group_begin %d", models->global_history.edit_grouping_counter);
    global_history_adjust_edit_grouping_counter(&models->global_history, -1);
    emit("global_history_edit_group_end %d", models->global_history.edit_grouping_counter);
    animate_in_n_milliseconds(app, 0);
    animate_in_n_milliseconds(app, 40);
    emit("animate_in_n_milliseconds %d %u", models->animate_next_frame, models->next_animate_delay);
    leave_current_input_unhandled(app);
    emit("leave_current_input_unhandled %d", models->current_input_unhandled);
    emit("get_current_input %d", (i32)models->current_input.event.kind);
    draw_rectangle(app, Rf32(0, 0, 1, 1), 0.f, 0);
    draw_rectangle_outline(app, Rf32(0, 0, 1, 1), 0.f, 1.f, 0);
    Managed_Scope scopes[2] = {12345, 0};
    emit("get_managed_scope_with_multiple_dependencies(bad) %llu", (unsigned long long)get_managed_scope_with_multiple_dependencies(app, scopes, 1));

    // Invalid ids.
    FOR_BAD(Buffer_ID, bad_buffers){
        buffer_calls(app, id);
        bad_buffer_writes(app, id);
    }
    FOR_BAD(View_ID, bad_views){
        view_calls(app, id);
        bad_view_writes(app, id);
    }
    FOR_BAD(Panel_ID, bad_panels){
        panel_calls(app, id);
        bad_panel_writes(app, id);
    }
    FOR_BAD(u64, bad_scopes){
        scope_calls(app, id, 1);
        object_calls(app, id);
        text_layout_calls(app, id);
    }

    // Valid ids. A buffer of the test's own, with history.
    Buffer_ID buffer = create_buffer(app, string_u8_litexpr("*api*"), BufferCreate_NeverAttachToFile|BufferCreate_AlwaysNew);
    emit("create_buffer %d", buffer);
    emit("create_buffer(empty name) %d", create_buffer(app, SCu8(), 0));
    emit("create_buffer(same name) %d", create_buffer(app, string_u8_litexpr("*api*"), BufferCreate_NeverAttachToFile));
    emit("buffer_replace_range %d", buffer_replace_range(app, buffer, Ii64(0, 0), string_u8_litexpr("hello\nworld lo\n")));
    emit("buffer_replace_range(past end) %d", buffer_replace_range(app, buffer, Ii64(0, 999), string_u8_litexpr("x")));
    emit("buffer_replace_range %d", buffer_replace_range(app, buffer, Ii64(5, 5), string_u8_litexpr(", you")));
    Batch_Edit edits[2] = {};
    edits[0].next = &edits[1];
    edits[0].edit.text = string_u8_litexpr("[");
    edits[0].edit.range = Ii64(0, 0);
    edits[1].edit.text = string_u8_litexpr("]");
    edits[1].edit.range = Ii64(1, 2);
    emit("buffer_batch_edit %d", buffer_batch_edit(app, buffer, edits));
    for (Buffer_ID id = 1; id <= buffer; id += 1){
        buffer_calls(app, id);
    }
    emit("buffer_history_merge_record_range %d", buffer_history_merge_record_range(app, buffer, 1, 2, 0));
    emit("buffer_history_get_max_record_index %d", buffer_history_get_max_record_index(app, buffer));
    emit("buffer_history_set_current_state_index(9) %d", buffer_history_set_current_state_index(app, buffer, 9));
    emit("buffer_history_set_current_state_index(1) %d", buffer_history_set_current_state_index(app, buffer, 1));
    emit("buffer_history_get_current_state_index %d", buffer_history_get_current_state_index(app, buffer));
    buffer_calls(app, buffer);
    emit("buffer_set_setting(unimportant) %d", buffer_set_setting(app, buffer, BufferSetting_Unimportant, 1));
    emit("buffer_get_dirty_state %u", (u32)buffer_get_dirty_state(app, buffer));
    emit("buffer_set_setting(read only) %d", buffer_set_setting(app, buffer, BufferSetting_ReadOnly, 1));
    emit("get_buffer_by_name(*api*, write) %d", get_buffer_by_name(app, string_u8_litexpr("*api*"), Access_Write));
    emit("buffer_set_setting(read only off) %d", buffer_set_setting(app, buffer, BufferSetting_ReadOnly, 0));
    emit("buffer_set_setting(unkillable) %d", buffer_set_setting(app, buffer, BufferSetting_Unkillable, 1));
    emit("buffer_kill(unkillable) %d", buffer_kill(app, buffer, 0));
    emit("buffer_set_setting(unkillable off) %d", buffer_set_setting(app, buffer, BufferSetting_Unkillable, 0));
    emit("buffer_set_setting(history off) %d", buffer_set_setting(app, buffer, BufferSetting_RecordsHistory, 0));
    emit("buffer_history_get_max_record_index %d", buffer_history_get_max_record_index(app, buffer));
    emit("buffer_set_setting(history on) %d", buffer_set_setting(app, buffer, BufferSetting_RecordsHistory, 1));
    emit("buffer_set_setting(99) %d", buffer_set_setting(app, buffer, (Buffer_Setting_ID)99, 1));
    emit("buffer_set_layout %d", buffer_set_layout(app, buffer, 0));
    emit("buffer_clear_layout_cache %d", buffer_clear_layout_cache(app, buffer));
    emit("buffer_reopen(no file) %d", buffer_reopen(app, buffer, 0));
    emit("buffer_save(up to date) %d", buffer_save(app, buffer, string_u8_litexpr("/nonexistent/x"), 0));
    emit("child_process_set_target_buffer(no process) %d", child_process_set_target_buffer(app, 1, buffer, 0));
    Managed_Scope buffer_scope = buffer_get_managed_scope(app, buffer);
    Managed_ID attachment = managed_ids_declare(&models->managed_id_set, string_u8_litexpr("attachment"), string_u8_litexpr("x"));
    scope_calls(app, buffer_scope, attachment);
    Managed_Object markers = alloc_buffer_markers_on_buffer(app, buffer, 2, 0);
    emit("alloc_buffer_markers_on_buffer %d", markers != 0);
    emit("  managed_object_get_type %d", managed_object_get_type(app, markers));
    emit("  managed_object_get_item_count %u", managed_object_get_item_count(app, markers));
    emit("  managed_object_get_item_size %u", managed_object_get_item_size(app, markers));
    Managed_Scope view_scope = view_get_managed_scope(app, 1);
    Managed_Scope pair[2] = {buffer_scope, view_scope};
    Managed_Scope both = get_managed_scope_with_multiple_dependencies(app, pair, 2);
    emit("get_managed_scope_with_multiple_dependencies %d", both != 0 && both != buffer_scope && both != view_scope);
    Managed_Scope global_scope = (Managed_Scope)models->dynamic_workspace.scope_id;
    Managed_Scope with_global[2] = {buffer_scope, global_scope};
    emit("get_managed_scope_with_multiple_dependencies(global) %d", get_managed_scope_with_multiple_dependencies(app, with_global, 2) == buffer_scope);
    // No scopes, or only the global scope, give the global scope.
    Managed_Scope only_global[1] = {global_scope};
    emit("get_managed_scope_with_multiple_dependencies(none) %d", get_managed_scope_with_multiple_dependencies(app, with_global, 0) == global_scope);
    emit("get_managed_scope_with_multiple_dependencies(only global) %d", get_managed_scope_with_multiple_dependencies(app, only_global, 1) == global_scope);
    Managed_Object markers2 = alloc_buffer_markers_on_buffer(app, buffer, 1, &view_scope);
    emit("alloc_buffer_markers_on_buffer(extra scope) %d", markers2 != 0);
    scope_calls(app, both, attachment);
    object_calls(app, markers);

    // Valid views and panels.
    for (View_ID id = 1; id <= 2; id += 1){
        view_calls(app, id);
    }
    for (Panel_ID id = 1; id <= 3; id += 1){
        panel_calls(app, id);
    }
    emit("view_set_preferred_x %d", view_set_preferred_x(app, 1, 3.5f));
    emit("view_get_preferred_x %g", view_get_preferred_x(app, 1));
    emit("view_set_setting(whitespace) %d", view_set_setting(app, 1, ViewSetting_ShowWhitespace, 1));
    emit("view_set_setting(scrollbar) %d", view_set_setting(app, 1, ViewSetting_ShowScrollbar, 0));
    emit("view_set_setting(file bar) %d", view_set_setting(app, 1, ViewSetting_ShowFileBar, 0));
    emit("view_set_setting(99) %d", view_set_setting(app, 1, (View_Setting_ID)99, 0));
    emit("view_set_camera_bounds %d", view_set_camera_bounds(app, 1, V2f32(-3, 4), V2f32(1, 9)));
    emit("view_set_mark(pos) %d", view_set_mark(app, 1, seek_pos(4)));
    emit("view_get_mark_pos %lld", (long long)view_get_mark_pos(app, 1));
    emit("view_set_mark(line) %d", view_set_mark(app, 1, seek_line_col(1, 1)));
    emit("view_get_mark_pos %lld", (long long)view_get_mark_pos(app, 1));
    emit("view_set_buffer(same) %d", view_set_buffer(app, 1, models->scratch_buffer->id, 0));
    emit("view_set_buffer(bad) %d", view_set_buffer(app, 1, 99, 0));
    View_Context ctx = {};
    ctx.hides_buffer = true;
    ctx.map_id = 77;
    ctx.delta_rule_memory_size = 16;
    emit("view_push_context %d", view_push_context(app, 2, &ctx));
    emit("view_current_context %s", context(view_current_context(app, 2)).c_str());
    emit("view_current_context_hook_memory(delta) %llu", (unsigned long long)view_current_context_hook_memory(app, 2, HookID_DeltaRule).size);
    emit("get_view_next(1, visible) %d", get_view_next(app, 1, Access_Visible));
    emit("get_view_prev(0, visible) %d", get_view_next_or_prev(app, 0, Access_Visible, true));
    emit("panel_get_view(3, visible) %d", panel_get_view(app, 3, Access_Visible));
    ctx.map_id = 78;
    emit("view_alter_context %d", view_alter_context(app, 2, &ctx));
    emit("view_current_context %s", context(view_current_context(app, 2)).c_str());
    emit("view_pop_context %d", view_pop_context(app, 2));
    emit("view_current_context %s", context(view_current_context(app, 2)).c_str());
    emit("view_set_active(2) %d", view_set_active(app, 2));
    emit("get_active_view %d", get_active_view(app, Access_Always));
    emit("view_enqueue_command_function %d", view_enqueue_command_function(app, 2, 0));
    emit("panel_set_split(root, ratio) %d", panel_set_split(app, 1, PanelSplitKind_Ratio_Min, 1.5f));
    emit("panel_set_split(root, pixels) %d", panel_set_split(app, 1, PanelSplitKind_FixedPixels_Max, 40.4f));
    emit("panel_set_split(leaf) %d", panel_set_split(app, 2, PanelSplitKind_Ratio_Min, 0.5f));
    emit("panel_swap_children(root) %d", panel_swap_children(app, 1));
    emit("panel_get_child(min) %d", panel_get_child(app, 1, Side_Min));
    emit("panel_swap_children(leaf) %d", panel_swap_children(app, 2));
    Query_Bar bar = {};
    emit("start_query_bar %d", start_query_bar(app, &bar, 0));
    Query_Bar *ptrs[4] = {};
    Query_Bar_Ptr_Array array = {ptrs, 0};
    b32 got = get_active_query_bars(app, 2, 4, &array);
    emit("get_active_query_bars %d %d", got, array.count);
    end_query_bar(app, &bar, 0);
    got = get_active_query_bars(app, 2, 4, &array);
    emit("get_active_query_bars after end %d %d", got, array.count);
    start_query_bar(app, &bar, 0);
    clear_all_query_bars(app, 2);
    got = get_active_query_bars(app, 2, 4, &array);
    emit("get_active_query_bars after clear %d %d", got, array.count);
    emit("view_close(2) %d", view_close(app, 2));
    emit("view_exists(2) %d", api_view(app, 2) != 0);
    emit("view_close(1) last %d", view_close(app, 1));
    emit("get_active_view %d", get_active_view(app, Access_Always));
    emit("get_view_next(0) %d get_view_prev(0) %d", get_view_next(app, 0, Access_Always), get_view_next_or_prev(app, 0, Access_Always, true));

    // Kill the test buffer last.
    emit("buffer_send_end_signal %d", buffer_send_end_signal(app, buffer));
    emit("buffer_kill %d", buffer_kill(app, buffer, 0));
    emit("buffer_exists after kill %d", api_file(app, buffer) != 0);
    emit("buffer_kill(messages) %d", buffer_kill(app, 1, BufferKill_AlwaysKill));
    print_message(app, string_u8_litexpr("api test message\n"));
    {
        Scratch_Block scratch(app);
        Gap_Buffer *gap = &models->message_buffer->state.buffer;
        emit("print_message %s", str(buffer_stringify(scratch, gap, Ii64(0, buffer_size(gap)))).c_str());
    }
    emit("log_string %d", log_string(string_u8_litexpr("x")));
    models->keep_playing = false;
    models->hard_exit = true;
    emit("send_exit_signal hard_exit %d %d", models->keep_playing, models->hard_exit);
}

int
main(int argc, char **argv){
    if (argc != 2){
        printf("FAIL: usage test_api <golden-file>\n");
        return(1);
    }
    predicate_w.b['w'/8] = (u8)(1 << ('w'%8));
    Models *models = setup();
    run(models);

    char *update = getenv("FIVEED_GOLDEN_UPDATE");
    if (update != 0 && strcmp(update, "1") == 0){
        FILE *file = fopen(argv[1], "wb");
        if (file == 0){
            printf("FAIL: cannot write %s\n", argv[1]);
            return(1);
        }
        fwrite(out.data(), 1, out.size(), file);
        fclose(file);
        printf("wrote %s\n", argv[1]);
        return(0);
    }

    std::string golden;
    FILE *file = fopen(argv[1], "rb");
    if (file == 0){
        printf("FAIL: cannot read %s\n", argv[1]);
        return(1);
    }
    char chunk[4096];
    for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), file)) > 0;){
        golden.append(chunk, n);
    }
    fclose(file);
    if (golden == out){
        printf("PASS: %zu lines equal the golden file\n", (size_t)std::count(out.begin(), out.end(), '\n'));
        return(0);
    }
    // Print the first differing line.
    size_t line = 1;
    size_t i = 0;
    size_t start = 0;
    for (; i < golden.size() && i < out.size() && golden[i] == out[i]; i += 1){
        if (out[i] == '\n'){
            line += 1;
            start = i + 1;
        }
    }
    size_t g_end = golden.find('\n', start);
    size_t o_end = out.find('\n', start);
    printf("FAIL: line %zu differs\n  golden: %s\n  got:    %s\n", line,
           golden.substr(start, g_end - start).c_str(), out.substr(start, o_end - start).c_str());
    return(1);
}

// BOTTOM
