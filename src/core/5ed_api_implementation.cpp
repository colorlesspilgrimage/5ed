/*
 * Mr. 4th Dimention - Allen Webster
 *
 * ??.??.????
 *
 * Implementation of the API functions.
 *
 */

// TOP

function void
output_file_append(Thread_Context *tctx, Models *models, Editing_File *file, String_Const_u8 value){
    i64 end = buffer_size(&file->state.buffer);
    Edit_Behaviors behaviors = {};
    behaviors.pos_before_edit = end;
    edit_single(tctx, models, file, Ii64(end), value, behaviors);
}

function void
file_cursor_to_end(Thread_Context *tctx, Models *models, Editing_File *file){
    Assert(file != 0);
    i64 pos = buffer_size(&file->state.buffer);
    Layout *layout = &models->layout;
    for (Panel *panel = layout_get_first_open_panel(layout);
         panel != 0;
         panel = layout_get_next_open_panel(layout, panel)){
        View *view = panel->view;
        if (view->file != file){
            continue;
        }
        view_set_cursor(tctx, models, view, pos);
        view->mark = pos;
    }
}

////////////////////////////////

function b32
access_test(Access_Flag object_flags, Access_Flag access_flags){
    return((object_flags & access_flags) == access_flags);
}

function Models*
api_models(Application_Links *app){
    return((Models*)app->cmd_context);
}

// The objects behind the ids that custom passes in, or 0 for an invalid id.
function Editing_File*
api_file(Application_Links *app, Buffer_ID buffer_id){
    return(imp_get_file(api_models(app), buffer_id));
}

function View*
api_view(Application_Links *app, View_ID view_id){
    return(imp_get_view(api_models(app), view_id));
}

function Panel*
api_panel(Application_Links *app, Panel_ID panel_id){
    Panel *panel = imp_get_panel(api_models(app), panel_id);
    if (panel != 0 && panel->kind == PanelKind_Unused){
        panel = 0;
    }
    return(panel);
}

function b32
api_check_buffer(Editing_File *file, Access_Flag access){
    return(file != 0 && access_test(file_get_access_flags(file), access));
}

function b32
api_check_view(View *view, Access_Flag access){
    return(view != 0 && view->in_use && access_test(view_get_access_flags(view), access));
}

// view_layout_args for an API call.
#define api_view_layout(app, view) view_layout_args((app)->tctx, api_models(app), (view))

b32
global_set_setting(Application_Links *app, Global_Setting_ID setting, i64 value){
    b32 result = (setting == GlobalSetting_LAltLCtrlIsAltGr);
    if (result){
        api_models(app)->settings.lctrl_lalt_is_altgr = (b32)(value != 0);
    }
    return(result);
}

Thread_Context*
get_thread_context(Application_Links *app){
    return(app->tctx);
}

Child_Process_ID
create_child_process(Application_Links *app, String_Const_u8 path, String_Const_u8 command){
    Child_Process_ID result = 0;
    if (!child_process_call(app->tctx, api_models(app), path, command, &result)){
        result = 0;
    }
    return(result);
}

b32
child_process_set_target_buffer(Application_Links *app, Child_Process_ID child_process_id, Buffer_ID buffer_id, Child_Process_Set_Target_Flags flags){
    Models *models = api_models(app);
    Child_Process *child_process = child_process_from_id(&models->child_processes, child_process_id);
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0 && child_process != 0){
        result = child_process_set_target_buffer(models, child_process, file, flags);
    }
    return(result);
}

b32
enqueue_virtual_event(Application_Links *app, Input_Event *event){
    if (InputEventKind_None < event->kind && event->kind < InputEventKind_COUNT){
        models_push_virtual_event(api_models(app), event);
    }
    return(false);
}

Buffer_ID
get_buffer_next(Application_Links *app, Buffer_ID buffer_id, Access_Flag access)
{
    Working_Set *working_set = &api_models(app)->working_set;
    Editing_File *file = working_set_get_file(working_set, buffer_id);
    file = file_get_next(working_set, file);
    for (;file != 0 && !access_test(file_get_access_flags(file), access);){
        file = file_get_next(working_set, file);
    }
    return((file != 0)?(file->id):(0));
}

Buffer_ID
get_buffer_by_name(Application_Links *app, String_Const_u8 name, Access_Flag access)
{
    Editing_File *file = working_set_contains_name(&api_models(app)->working_set, name);
    return(api_check_buffer(file, access)?(file->id):(0));
}

Buffer_ID
get_buffer_by_file_name(Application_Links *app, String_Const_u8 file_name, Access_Flag access)
{
    Editing_File_Name canon = {};
    Buffer_ID result = false;
    Scratch_Block scratch(app);
    if (get_canon_name(scratch, file_name, &canon)){
        Editing_File *file = working_set_contains_canon(&api_models(app)->working_set, string_from_file_name(&canon));
        if (api_check_buffer(file, access)){
            result = file->id;
        }
    }
    return(result);
}

b32
buffer_read_range(Application_Links *app, Buffer_ID buffer_id, Range_i64 range, u8 *out)
{
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0){
        i64 size = buffer_size(&file->state.buffer);
        if (0 <= range.min && range.min <= range.max && range.max <= size){
            Scratch_Block scratch(app);
            String_Const_u8 string = buffer_stringify(scratch, &file->state.buffer, range);
            block_copy(out, string.str, string.size);
            result = true;
        }
    }
    return(result);
}

function Edit_Behaviors
get_active_edit_behaviors(Models *models, Editing_File *file){
    Panel *panel = layout_get_active_panel(&models->layout);
    Assert(panel != 0);
    View *view = panel->view;
    Assert(view != 0);
    Edit_Behaviors behaviors = {};
    if (view->file == file){
        behaviors.pos_before_edit = view->edit_pos_.cursor_pos;
    }
    else{
        behaviors.pos_before_edit = -1;
    }
    return(behaviors);
}

b32
buffer_replace_range(Application_Links *app, Buffer_ID buffer_id, Range_i64 range, String_Const_u8 string)
{
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0){
        i64 size = buffer_size(&file->state.buffer);
        if (0 <= range.first && range.first <= range.one_past_last && range.one_past_last <= size){
            Edit_Behaviors behaviors = get_active_edit_behaviors(models, file);
            edit_single(app->tctx, models, file, range, string, behaviors);
            result = true;
        }
    }
    return(result);
}

b32
buffer_batch_edit(Application_Links *app, Buffer_ID buffer_id, Batch_Edit *batch)
{
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0){
        result = edit_batch(app->tctx, models, file, batch, get_active_edit_behaviors(models, file));
    }
    return(result);
}

String_Match
buffer_seek_string(Application_Links *app, Buffer_ID buffer, String_Const_u8 needle, Scan_Direction direction, i64 start_pos){
    Editing_File *file = api_file(app, buffer);
    String_Match result = {};
    if (file != 0){
        if (needle.size == 0){
            result.flags = StringMatch_CaseSensitive;
            result.range = Ii64(start_pos);
        }
        else{
            Scratch_Block scratch(app);
            Gap_Buffer *gap_buffer = &file->state.buffer;
            i64 size = buffer_size(gap_buffer);
            List_String_Const_u8 chunks = buffer_get_chunks(scratch, gap_buffer);
            Range_i64 range = {};
            if (direction == Scan_Forward){
                i64 adjusted_pos = start_pos + 1;
                start_pos = clamp_top(adjusted_pos, size);
                range = Ii64(adjusted_pos, size);
            }
            else{
                i64 adjusted_pos = start_pos - 1 + needle.size;
                start_pos = clamp_bot(0, adjusted_pos);
                range = Ii64(0, adjusted_pos);
            }
            buffer_chunks_clamp(&chunks, range);
            if (chunks.first != 0){
                u64_Array jump_table = string_compute_needle_jump_table(scratch, needle, direction);
                Character_Predicate dummy = {};
                String_Match_List list = find_all_matches(scratch, 1,
                                                          chunks, needle, jump_table, &dummy, direction,
                                                          range.min, buffer, 0);
                if (list.count == 1){
                    result = *list.first;
                }
            }
            else{
                result.range = Ii64(start_pos);
            }
        }
    }
    return(result);
}

String_Match
buffer_seek_character_class(Application_Links *app, Buffer_ID buffer, Character_Predicate *predicate, Scan_Direction direction, i64 start_pos){
    Editing_File *file = api_file(app, buffer);
    String_Match result = {};
    if (file != 0){
        Scratch_Block scratch(app);
        Gap_Buffer *gap_buffer = &file->state.buffer;
        List_String_Const_u8 chunks_list = buffer_get_chunks(scratch, gap_buffer);
        
        if (chunks_list.node_count > 0){
            // TODO(allen): If you are reading this comment, then I haven't revisited this to tighten it up yet.
            // buffer_seek_character_class was originally implemented using the chunk indexer helper
            // Buffer_Chunk_Position, and it was written when buffer chunks were in an array instead
            // of the new method of listing strings in a linked list.
            //   This should probably be implemented as a direct iteration-in-an-iteration that avoids the
            // extra function calls and branches to achieve the iteration.  However, this is a very easy API to
            // get wrong.  There are _a lot_ of opportunities for off by one errors and necessary code duplication,
            // really tedious stuff.  Anyway, this is all just to say, cleaning this up would be really nice, but
            // there are almost certainly lower hanging fruit with higher payoffs elsewhere... unless need to change
            // this anyway or whatever.
            String_Const_u8 chunk_mem[3] = {};
            String_Const_u8_Array chunks = {chunk_mem};
            for (Node_String_Const_u8 *node = chunks_list.first;
                 node != 0;
                 node = node->next){
                chunks.vals[chunks.count] = node->string;
                chunks.count += 1;
            }
            
            i64 size = buffer_size(gap_buffer);
            start_pos = clamp(-1, start_pos, size);
            Buffer_Chunk_Position pos = buffer_get_chunk_position(chunks, size, start_pos);
            for (;;){
                i32 past_end = buffer_chunk_position_iterate(chunks, &pos, direction);
                if (past_end == -1){
                    break;
                }
                else if (past_end == 1){
                    result.range = Ii64(size);
                    break;
                }
                u8 v = chunks.vals[pos.chunk_index].str[pos.chunk_pos];
                if (character_predicate_check_character(*predicate, v)){
                    result.buffer = buffer;
                    result.range = Ii64(pos.real_pos, pos.real_pos + 1);
                    break;
                }
            }
        }
    }
    return(result);
}

i64
buffer_pos_at_relative_xy(Application_Links *app, Buffer_ID buffer_id,
                          f32 width, Face_ID face_id,
                          i64 base_line, Vec2_f32 relative_xy){
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    Face *face = font_set_face_from_id(&models->font_set, face_id);
    i64 result = -1;
    if (file != 0 && face != 0){
        result = file_pos_at_relative_xy(app->tctx, models, file, file_get_layout_func(file), width, face, base_line, relative_xy);
    }
    return(result);
}

Rect_f32
buffer_relative_box_of_pos(Application_Links *app, Buffer_ID buffer_id, f32 width, Face_ID face_id, i64 base_line, i64 pos){
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    Face *face = font_set_face_from_id(&models->font_set, face_id);
    Rect_f32 result = {};
    if (file != 0 && face != 0){
        result = file_relative_box_of_pos(app->tctx, models, file, file_get_layout_func(file), width, face, base_line, pos);
    }
    return(result);
}


f32
view_line_y_difference(Application_Links *app, View_ID view_id, i64 line_a, i64 line_b){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_line_y_difference(api_view_layout(app, view), line_a, line_b)):(0.f));
}

Line_Shift_Vertical
view_line_shift_y(Application_Links *app, View_ID view_id, i64 line, f32 y_shift){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_line_shift_y(api_view_layout(app, view), line, y_shift)):(Line_Shift_Vertical{}));
}

i64
view_pos_at_relative_xy(Application_Links *app, View_ID view_id, i64 base_line, Vec2_f32 relative_xy){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_pos_at_relative_xy(api_view_layout(app, view), base_line, relative_xy)):(-1));
}

Rect_f32
view_relative_box_of_pos(Application_Links *app, View_ID view_id, i64 base_line, i64 pos){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_relative_box_of_pos(api_view_layout(app, view), base_line, pos)):(Rect_f32{}));
}

Rect_f32
view_padded_box_of_pos(Application_Links *app, View_ID view_id, i64 base_line, i64 pos){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_padded_box_of_pos(api_view_layout(app, view), base_line, pos)):(Rect_f32{}));
}

i64
view_relative_character_from_pos(Application_Links *app, View_ID view_id, i64 base_line, i64 pos){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_relative_character_from_pos(api_view_layout(app, view), base_line, pos)):(0));
}

i64
view_pos_from_relative_character(Application_Links *app, View_ID view_id, i64 base_line, i64 character){
    View *view = api_view(app, view_id);
    return((view != 0)?(file_pos_from_relative_character(api_view_layout(app, view), base_line, character)):(0));
}

b32
buffer_exists(Application_Links *app, Buffer_ID buffer_id){
    return(api_file(app, buffer_id) != 0);
}

i64
buffer_get_size(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(buffer_size(&file->state.buffer)):(0));
}

i64
buffer_get_line_count(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(buffer_line_count(&file->state.buffer)):(0));
}

String_Const_u8
push_buffer_base_name(Application_Links *app, Arena *arena, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(push_string_copy(arena, string_from_file_name(&file->base_name))):(String_Const_u8{}));
}

String_Const_u8
push_buffer_unique_name(Application_Links *app, Arena *out, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(push_string_copy(out, string_from_file_name(&file->unique_name))):(String_Const_u8{}));
}

String_Const_u8
push_buffer_file_name(Application_Links *app, Arena *arena, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(push_string_copy(arena, string_from_file_name(&file->canon))):(String_Const_u8{}));
}

Dirty_State
buffer_get_dirty_state(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(file->state.dirty):(0));
}

b32
buffer_set_layout(Application_Links *app, Buffer_ID buffer_id, Layout_Function *layout_func){
    Editing_File *file = api_file(app, buffer_id);
    if (file != 0){
        file->settings.layout_func = layout_func;
        file_clear_layout_cache(file);
    }
    return(file != 0);
}

b32
buffer_clear_layout_cache(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    if (file != 0){
        file_clear_layout_cache(file);
    }
    return(file != 0);
}

b32
buffer_set_setting(Application_Links *app, Buffer_ID buffer_id, Buffer_Setting_ID setting, i64 value)
{
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0){
        result = true;
        switch (setting){
            case BufferSetting_Unimportant:
            {
                file_set_unimportant(file, (value != 0));
            }break;
            
            case BufferSetting_Unkillable:
            {
                file->settings.unkillable = (value != 0);
            }break;
            
            case BufferSetting_ReadOnly:
            {
                file->settings.read_only = (value != 0);
            }break;
            
            case BufferSetting_RecordsHistory:
            {
                if (value){
                    if (!history_is_activated(&file->state.history)){
                        history_init(app->tctx, models, &file->state.history);
                    }
                }
                else{
                    if (history_is_activated(&file->state.history)){
                        history_free(app->tctx, &file->state.history);
                    }
                }
            }break;
            
            default:
            {
                result = 0;
            }break;
        }
    }
    
    return(result);
}

Managed_Scope
buffer_get_managed_scope(Application_Links *app, Buffer_ID buffer_id)
{
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(file_get_managed_scope(file)):(0));
}

b32
buffer_send_end_signal(Application_Links *app, Buffer_ID buffer_id)
{
    Editing_File *file = api_file(app, buffer_id);
    if (file != 0){
        file_end_file(app->tctx, api_models(app), file);
    }
    return(file != 0);
}

Buffer_ID
create_buffer(Application_Links *app, String_Const_u8 file_name, Buffer_Create_Flag flags)
{
    Editing_File *new_file = create_file(app->tctx, api_models(app), file_name, flags);
    return((new_file != 0)?(new_file->id):(0));
}

b32
buffer_save(Application_Links *app, Buffer_ID buffer_id, String_Const_u8 file_name, Buffer_Save_Flag flags)
{
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    
    b32 result = false;
    if (file != 0){
        b32 skip_save = false;
        if (!HasFlag(flags, BufferSave_IgnoreDirtyFlag)){
            if (file->state.dirty == DirtyState_UpToDate){
                skip_save = true;
            }
        }
        
        if (!skip_save){
            Thread_Context *tctx = app->tctx;
            Scratch_Block scratch(tctx);
            String_Const_u8 name = push_string_copy(scratch, file_name);
            save_file_to_name(tctx, models, file, name.str);
            result = true;
        }
    }
    
    return(result);
}

Buffer_Kill_Result
buffer_kill(Application_Links *app, Buffer_ID buffer_id, Buffer_Kill_Flag flags)
{
    Models *models = api_models(app);
    Working_Set *working_set = &models->working_set;
    Editing_File *file = api_file(app, buffer_id);
    Buffer_Kill_Result result = BufferKillResult_DoesNotExist;
    if (file != 0){
        if (!file->settings.never_kill && !file->settings.unkillable){
            b32 needs_to_save = HasFlag(file->state.dirty, DirtyState_UnsavedChanges);
            if (!needs_to_save || (flags & BufferKill_AlwaysKill) != 0){
                Thread_Context *tctx = app->tctx;
                if (models->end_buffer != 0){
                    models->end_buffer(app, file->id);
                }
                
                buffer_unbind_name_low_level(working_set, file);
                if (file->canon.name_size != 0){
                    buffer_unbind_file(working_set, file);
                }
                file_free(tctx, models, file);
                working_set_free_file(&models->heap, working_set, file);
                
                Layout *layout = &models->layout;
                
                Node *order = &working_set->touch_order_sentinel;
                Node *file_node = order->next;
                for (Panel *panel = layout_get_first_open_panel(layout);
                     panel != 0;
                     panel = layout_get_next_open_panel(layout, panel)){
                    View *view = panel->view;
                    if (view->file == file){
                        Assert(file_node != order);
                        view->file = 0;
                        Editing_File *new_file = CastFromMember(Editing_File, touch_node, file_node);
                        view_set_file(tctx, models, view, new_file);
                        file_node = file_node->next;
                        if (file_node == order){
                            file_node = file_node->next;
                        }
                        Assert(file_node != order);
                    }
                }
                
                Child_Process_Container *child_processes = &models->child_processes;
                for (Node *node = child_processes->child_process_active_list.next;
                     node != &child_processes->child_process_active_list;
                     node = node->next){
                    Child_Process *child_process = CastFromMember(Child_Process, node, node);
                    if (child_process->out_file == file){
                        child_process->out_file = 0;
                    }
                }
                
                result = BufferKillResult_Killed;
            }
            else{
                result = BufferKillResult_Dirty;
            }
        }
        else{
            result = BufferKillResult_Unkillable;
        }
    }
    return(result);
}

Buffer_Reopen_Result
buffer_reopen(Application_Links *app, Buffer_ID buffer_id, Buffer_Reopen_Flag flags)
{
    Models *models = api_models(app);
    Thread_Context *tctx = app->tctx;
    Scratch_Block scratch(tctx);
    Editing_File *file = api_file(app, buffer_id);
    Buffer_Reopen_Result result = BufferReopenResult_Failed;
    if (file != 0){
        if (file->canon.name_size > 0){
            Plat_Handle handle = {};
            if (system_load_handle(scratch, (char*)file->canon.name_space, &handle)){
                File_Attributes attributes = system_load_attributes(handle);
                
                char *file_memory = push_array(scratch, char, (i32)attributes.size);
                
                if (file_memory != 0){
                    if (system_load_file(handle, file_memory, (i32)attributes.size)){
                        system_load_close(handle);
                        
                        // TODO(allen): try(perform a diff maybe apply edits in reopen)
                        
                        i32 line_numbers[16];
                        i32 column_numbers[16];
                        View *vptrs[16];
                        i32 vptr_count = 0;
                        
                        Layout *layout = &models->layout;
                        for (Panel *panel = layout_get_first_open_panel(layout);
                             panel != 0;
                             panel = layout_get_next_open_panel(layout, panel)){
                            View *view_it = panel->view;
                            if (view_it->file == file){
                                vptrs[vptr_count] = view_it;
                                File_Edit_Positions edit_pos = view_get_edit_pos(view_it);
                                Buffer_Cursor cursor = file_compute_cursor(view_it->file, seek_pos(edit_pos.cursor_pos));
                                line_numbers[vptr_count]   = (i32)cursor.line;
                                column_numbers[vptr_count] = (i32)cursor.col;
                                view_it->file = models->scratch_buffer;
                                ++vptr_count;
                            }
                        }
                        
                        Working_Set *working_set = &models->working_set;
                        file_free(tctx, models, file);
                        working_set_file_default_settings(working_set, file);
                        file_create_from_string(tctx, models, file, SCu8(file_memory, attributes.size), attributes);
                        
                        for (i32 i = 0; i < vptr_count; ++i){
                            view_set_file(tctx, models, vptrs[i], file);
                            
                            vptrs[i]->file = file;
                            i64 line = line_numbers[i];
                            i64 col = column_numbers[i];
                            Buffer_Cursor cursor = file_compute_cursor(file, seek_line_col(line, col));
                            view_set_cursor(tctx, models, vptrs[i], cursor.pos);
                        }
                        result = BufferReopenResult_Reopened;
                    }
                    else{
                        system_load_close(handle);
                    }
                }
                else{
                    system_load_close(handle);
                }
            }
        }
    }
    return(result);
}

// The view after (or before) view_id in panel order whose access flags
// include access. An invalid view_id starts at the first (or last) panel.
function View_ID
get_view_next_or_prev(Application_Links *app, View_ID view_id, Access_Flag access, b32 backward){
    Models *models = api_models(app);
    Node *sentinel = &models->layout.open_panels;
    View *view = api_view(app, view_id);
    Node *node = (view != 0)?(&view->panel->node):(sentinel);
    View_ID result = 0;
    for (;;){
        node = (backward)?(node->prev):(node->next);
        if (node == sentinel){
            break;
        }
        Panel *panel = CastFromMember(Panel, node, node);
        view = panel->view;
        if (access_test(view_get_access_flags(view), access)){
            result = view_get_id(&models->view_set, view);
            break;
        }
    }
    return(result);
}

View_ID
get_view_next(Application_Links *app, View_ID view_id, Access_Flag access){
    return(get_view_next_or_prev(app, view_id, access, false));
}

View_ID
get_view_prev(Application_Links *app, View_ID view_id, Access_Flag access){
    return(get_view_next_or_prev(app, view_id, access, true));
}

View_ID
get_this_ctx_view(Application_Links *app, Access_Flag access)
{
    Thread_Context_Extra_Info *tctx_info = (Thread_Context_Extra_Info*)app->tctx->user_data;
    View_ID result = 0;
    if (tctx_info->coroutine != 0){
        Coroutine *coroutine = (Coroutine*)tctx_info->coroutine;
        View *view = (View*)coroutine->user_data;
        if (view != 0){
            result = view_get_id(&api_models(app)->view_set, view);
        }
    }
    return(result);
}

View_ID
get_active_view(Application_Links *app, Access_Flag access)
{
    Models *models = api_models(app);
    Panel *panel = layout_get_active_panel(&models->layout);
    Assert(panel != 0);
    View *view = panel->view;
    Assert(view != 0);
    return(api_check_view(view, access)?(view_get_id(&models->view_set, view)):(0));
}

b32
view_exists(Application_Links *app, View_ID view_id){
    return(api_view(app, view_id) != 0);
}

Buffer_ID
view_get_buffer(Application_Links *app, View_ID view_id, Access_Flag access){
    View *view = api_view(app, view_id);
    return((view != 0 && api_check_buffer(view->file, access))?(view->file->id):(0));
}

i64
view_get_cursor_pos(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view_get_edit_pos(view).cursor_pos):(0));
}

i64
view_get_mark_pos(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view->mark):(0));
}

f32
view_get_preferred_x(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view->preferred_x):(0.f));
}

b32
view_set_preferred_x(Application_Links *app, View_ID view_id, f32 x){
    View *view = api_view(app, view_id);
    if (view != 0){
        view->preferred_x = x;
    }
    return(view != 0);
}

Rect_f32
view_get_screen_rect(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(Rf32(view->panel->rect_full)):(Rect_f32{}));
}

Panel_ID
view_get_panel(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(panel_get_id(&api_models(app)->layout, view->panel)):(0));
}

View_ID
panel_get_view(Application_Links *app, Panel_ID panel_id, Access_Flag access){
    Panel *panel = api_panel(app, panel_id);
    View_ID result = 0;
    if (panel != 0 && panel->kind == PanelKind_Final && api_check_view(panel->view, access)){
        result = view_get_id(&api_models(app)->view_set, panel->view);
    }
    return(result);
}

b32
panel_split(Application_Links *app, Panel_ID panel_id, Dimension split_dim){
    Models *models = api_models(app);
    Layout *layout = &models->layout;
    b32 result = false;
    Panel *panel = api_panel(app, panel_id);
    if (panel != 0){
        Panel *new_panel = 0;
        if (layout_split_panel(layout, panel, (split_dim == Dimension_X), &new_panel)){
            Live_Views *view_set = &models->view_set;
            View *new_view = live_set_alloc_view(&models->lifetime_allocator, view_set, new_panel);
            view_init(app->tctx, models, new_view, models->scratch_buffer,
                      models->view_event_handler);
            result = true;
        }
    }
    return(result);
}

b32
panel_set_split(Application_Links *app, Panel_ID panel_id, Panel_Split_Kind kind,
                f32 t){
    Models *models = api_models(app);
    Layout *layout = &models->layout;
    b32 result = false;
    Panel *panel = api_panel(app, panel_id);
    if (panel != 0){
        if (panel->kind == PanelKind_Intermediate){
            panel->split.kind = kind;
            switch (kind){
                case PanelSplitKind_Ratio_Max:
                case PanelSplitKind_Ratio_Min:
                {
                    panel->split.v_f32 = clamp(0.f, t, 1.f);
                }break;
                
                case PanelSplitKind_FixedPixels_Max:
                case PanelSplitKind_FixedPixels_Min:
                {
                    panel->split.v_i32 = i32_round32(t);
                }break;
                
                default:
                {
                    print_message(app, string_u8_litexpr("Invalid split kind passed to panel_set_split, no change made to view layout"));
                }break;
            }
            layout_propogate_sizes_down_from_node(layout, panel);
            result = true;
        }
    }
    return(result);
}

b32
panel_swap_children(Application_Links *app, Panel_ID panel_id){
    Models *models = api_models(app);
    Layout *layout = &models->layout;
    b32 result = false;
    Panel *panel = api_panel(app, panel_id);
    if (panel != 0){
        if (panel->kind == PanelKind_Intermediate){
            Swap(Panel*, panel->tl_panel, panel->br_panel);
            layout_propogate_sizes_down_from_node(layout, panel);
        }
    }
    return(result);
}

Panel_ID
panel_get_parent(Application_Links *app, Panel_ID panel_id){
    Panel *panel = api_panel(app, panel_id);
    return((panel != 0)?(panel_get_id(&api_models(app)->layout, panel->parent)):(0));
}

Panel_ID
panel_get_child(Application_Links *app, Panel_ID panel_id, Side which_child){
    Models *models = api_models(app);
    Layout *layout = &models->layout;
    Panel *panel = api_panel(app, panel_id);
    Panel_ID result = 0;
    if (panel != 0){
        if (panel->kind == PanelKind_Intermediate){
            Panel *child = 0;
            switch (which_child){
                case Side_Min:
                {
                    child = panel->tl_panel;
                }break;
                case Side_Max:
                {
                    child = panel->br_panel;
                }break;
            }
            if (child != 0){
                result = panel_get_id(layout, child);
            }
        }
    }
    return(result);
}

b32
view_close(Application_Links *app, View_ID view_id)
{
    View *view = api_view(app, view_id);
    return((view != 0)?(view_close(api_models(app), view)):(false));
}

Rect_f32
view_get_buffer_region(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view_get_buffer_rect(app->tctx, api_models(app), view)):(Rect_f32{}));
}

Buffer_Scroll
view_get_buffer_scroll(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view_get_edit_pos(view).scroll):(Buffer_Scroll{}));
}

b32
view_set_active(Application_Links *app, View_ID view_id)
{
    View *view = api_view(app, view_id);
    if (view != 0){
        api_models(app)->layout.active_panel = view->panel;
    }
    return(view != 0);
}

b32
view_enqueue_command_function(Application_Links *app, View_ID view_id, Custom_Command_Function *custom_func)
{
    View *view = api_view(app, view_id);
    if (view != 0){
        models_push_view_command_function(api_models(app), view_id, custom_func);
    }
    return(view != 0);
}

b32
view_get_setting(Application_Links *app, View_ID view_id, View_Setting_ID setting, i64 *value_out)
{
    View *view = api_view(app, view_id);
    
    b32 result = false;
    if (view != 0){
        result = true;
        switch (setting){
            case ViewSetting_ShowWhitespace:
            {
                *value_out = view->show_whitespace;
            }break;
            
            case ViewSetting_ShowScrollbar:
            {
                *value_out = !view->hide_scrollbar;
            }break;
            
            case ViewSetting_ShowFileBar:
            {
                *value_out = !view->hide_file_bar;
            }break;
            
            default:
            {
                result = false;
            }break;
        }
    }
    return(result);
}

b32
view_set_setting(Application_Links *app, View_ID view_id, View_Setting_ID setting, i64 value)
{
    View *view = api_view(app, view_id);
    
    b32 result = false;
    if (view != 0){
        result = true;
        switch (setting){
            case ViewSetting_ShowWhitespace:
            {
                view->show_whitespace = (b8)value;
            }break;
            
            case ViewSetting_ShowScrollbar:
            {
                view->hide_scrollbar = (b8)!value;
            }break;
            
            case ViewSetting_ShowFileBar:
            {
                view->hide_file_bar = (b8)!value;
            }break;
            
            default:
            {
                result = false;
            }break;
        }
    }
    return(result);
}

Managed_Scope
view_get_managed_scope(Application_Links *app, View_ID view_id)
{
    View *view = api_view(app, view_id);
    Managed_Scope result = 0;
    if (view != 0){
        Assert(view->lifetime_object != 0);
        result = (Managed_Scope)(view->lifetime_object->workspace.scope_id);
    }
    return(result);
}

Buffer_Cursor
buffer_compute_cursor(Application_Links *app, Buffer_ID buffer, Buffer_Seek seek)
{
    Editing_File *file = api_file(app, buffer);
    return((file != 0)?(file_compute_cursor(file, seek)):(Buffer_Cursor{}));
}

Buffer_Cursor
view_compute_cursor(Application_Links *app, View_ID view_id, Buffer_Seek seek){
    View *view = api_view(app, view_id);
    return((view != 0)?(view_compute_cursor(view, seek)):(Buffer_Cursor{}));
}

b32
view_set_camera_bounds(Application_Links *app, View_ID view_id, Vec2_f32 margin, Vec2_f32 push_in_multiplier)
{
    View *view = api_view(app, view_id);
    if (view != 0){
        margin.x = clamp_bot(0.f, margin.x);
        margin.y = clamp_bot(0.f, margin.y);
        push_in_multiplier.x = clamp_bot(1.5f, push_in_multiplier.x);
        push_in_multiplier.y = clamp_bot(1.5f, push_in_multiplier.y);
        view->cursor_margin = margin;
        view->cursor_push_in_multiplier = push_in_multiplier;
    }
    return(view != 0);
}

b32
view_get_camera_bounds(Application_Links *app, View_ID view_id, Vec2_f32 *margin, Vec2_f32 *push_in_multiplier)
{
    View *view = api_view(app, view_id);
    if (view != 0){
        *margin = view->cursor_margin;
        *push_in_multiplier = view->cursor_push_in_multiplier;
    }
    return(view != 0);
}

b32
view_set_cursor(Application_Links *app, View_ID view_id, Buffer_Seek seek)
{
    Models *models = api_models(app);
    View *view = api_view(app, view_id);
    b32 result = false;
    if (view != 0){
        Editing_File *file = view->file;
        Assert(file != 0);
        if (file != 0){
            Buffer_Cursor cursor = file_compute_cursor(file, seek);
            view_set_cursor(app->tctx, models, view, cursor.pos);
            result = true;
        }
    }
    return(result);
}

b32
view_set_buffer_scroll(Application_Links *app, View_ID view_id, Buffer_Scroll scroll,
                       Set_Buffer_Scroll_Rule rule)
{
    Models *models = api_models(app);
    b32 result = false;
    View *view = api_view(app, view_id);
    if (view != 0){
        Thread_Context *tctx = app->tctx;
        scroll.position = file_normalize_buffer_point(view_layout_args(tctx, models, view), scroll.position);
        scroll.target = file_normalize_buffer_point(view_layout_args(tctx, models, view), scroll.target);
        scroll.target.pixel_shift.x = f32_round32(scroll.target.pixel_shift.x);
        scroll.target.pixel_shift.y = f32_round32(scroll.target.pixel_shift.y);
        scroll.target.pixel_shift.x = clamp_bot(0.f, scroll.target.pixel_shift.x);
        Layout_Item_List line = file_get_line_layout(view_layout_args(tctx, models, view), scroll.target.line_number);
        scroll.target.pixel_shift.y =
            clamp(0.f, scroll.target.pixel_shift.y, line.height);
        if (rule == SetBufferScroll_SnapCursorIntoView){
            view_set_scroll(tctx, models, view, scroll);
        }
        else{
            File_Edit_Positions edit_pos = view_get_edit_pos(view);
            edit_pos.scroll = scroll;
            view_set_edit_pos(view, edit_pos);
        }
        view->new_scroll_target = true;
        result = true;
    }
    return(result);
}

b32
view_set_mark(Application_Links *app, View_ID view_id, Buffer_Seek seek)
{
    View *view = api_view(app, view_id);
    
    b32 result = false;
    if (view != 0){
        Editing_File *file = view->file;
        Assert(file != 0);
        if (file != 0){
            if (seek.type != buffer_seek_pos){
                Buffer_Cursor cursor = file_compute_cursor(file, seek);
                view->mark = cursor.pos;
            }
            else{
                view->mark = seek.pos;
            }
            result = true;
        }
    }
    return(result);
}

b32
view_set_buffer(Application_Links *app, View_ID view_id, Buffer_ID buffer_id, Set_Buffer_Flag flags)
{
    Models *models = api_models(app);
    View *view = api_view(app, view_id);
    b32 result = false;
    if (view != 0){
        Editing_File *file = working_set_get_file(&models->working_set, buffer_id);
        if (file != 0){
            if (file != view->file){
                view_set_file(app->tctx, models, view, file);
                if (!(flags & SetBuffer_KeepOriginalGUI)){
                    view_quit_ui(app->tctx, models, view);
                }
            }
            result = true;
        }
    }
    return(result);
}

b32
view_push_context(Application_Links *app, View_ID view_id, View_Context *ctx){
    View *view = api_view(app, view_id);
    if (view != 0){
        view_push_context(view, ctx);
    }
    return(view != 0);
}

b32
view_pop_context(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    if (view != 0){
        view_pop_context(view);
    }
    return(view != 0);
}

b32
view_alter_context(Application_Links *app, View_ID view_id, View_Context *ctx){
    View *view = api_view(app, view_id);
    if (view != 0){
        view_alter_context(view, ctx);
    }
    return(view != 0);
}

View_Context
view_current_context(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    return((view != 0)?(view_current_context(view)):(View_Context{}));
}

String_Const_u8
view_current_context_hook_memory(Application_Links *app, View_ID view_id,
                                 Hook_ID hook_id){
    View *view = api_view(app, view_id);
    String_Const_u8 result = {};
    if (view != 0){
        View_Context_Node *ctx = view->ctx;
        if (ctx != 0){
            switch (hook_id){
                case HookID_DeltaRule:
                {
                    result = make_data(ctx->delta_rule_memory,
                                       ctx->ctx.delta_rule_memory_size);
                }break;
            }
        }
    }
    return(result);
}

function Dynamic_Workspace*
get_dynamic_workspace(Models *models, Managed_Scope handle){
    Dynamic_Workspace *result = 0;
    Table_Lookup lookup = table_lookup(&models->lifetime_allocator.scope_id_to_scope_ptr_table, handle);
    if (lookup.found_match){
        u64 val = 0;
        table_read(&models->lifetime_allocator.scope_id_to_scope_ptr_table, lookup, &val);
        result = (Dynamic_Workspace*)IntAsPtr(val);
    }
    return(result);
}

function Lifetime_Object*
get_lifetime_object_from_workspace(Dynamic_Workspace *workspace){
    Lifetime_Object *result = 0;
    switch (workspace->user_type){
        case DynamicWorkspace_Unassociated:
        {
            result = (Lifetime_Object*)workspace->user_back_ptr;
        }break;
        case DynamicWorkspace_Buffer:
        {
            Editing_File *file = (Editing_File*)workspace->user_back_ptr;
            result = file->lifetime_object;
        }break;
        case DynamicWorkspace_View:
        {
            View *vptr = (View*)workspace->user_back_ptr;
            result = vptr->lifetime_object;
        }break;
        default:
        {
            InvalidPath;
        }break;
    }
    return(result);
}

Managed_Scope
get_managed_scope_with_multiple_dependencies(Application_Links *app, Managed_Scope *scopes, i32 count)
{
    Models *models = api_models(app);
    Lifetime_Allocator *lifetime_allocator = &models->lifetime_allocator;
    
    Scratch_Block scratch(app);
    
    // TODO(allen): revisit this
    struct Node_Ptr{
        Node_Ptr *next;
        Lifetime_Object *object_ptr;
    };
    
    Node_Ptr *first = 0;
    Node_Ptr *last = 0;
    i32 member_count = 0;
    
    b32 filled_array = true;
    for (i32 i = 0; i < count; i += 1){
        Dynamic_Workspace *workspace = get_dynamic_workspace(models, scopes[i]);
        if (workspace == 0){
            filled_array = false;
            break;
        }
        
        switch (workspace->user_type){
            case DynamicWorkspace_Global:
            {
                // NOTE(allen): (global_scope INTERSECT X) == X for all X, therefore we emit nothing when a global group is in the key list.
            }break;
            
            case DynamicWorkspace_Unassociated:
            case DynamicWorkspace_Buffer:
            case DynamicWorkspace_View:
            {
                Lifetime_Object *object = get_lifetime_object_from_workspace(workspace);
                Assert(object != 0);
                Node_Ptr *new_node = push_array(scratch, Node_Ptr, 1);
                sll_queue_push(first, last, new_node);
                new_node->object_ptr = object;
                member_count += 1;
            }break;
            
            case DynamicWorkspace_Intersected:
            {
                Lifetime_Key *key = (Lifetime_Key*)workspace->user_back_ptr;
                if (table_lookup(&lifetime_allocator->key_check_table, (u64)PtrAsInt(key)).found_match){
                    i32 key_member_count = key->count;
                    Lifetime_Object **key_member_ptr = key->members;
                    for (i32 j = 0; j < key_member_count; j += 1, key_member_ptr += 1){
                        Node_Ptr *new_node = push_array(scratch, Node_Ptr, 1);
                        sll_queue_push(first, last, new_node);
                        new_node->object_ptr = *key_member_ptr;
                        member_count += 1;
                    }
                }
            }break;
            
            default:
            {
                InvalidPath;
            }break;
        }
    }
    
    Managed_Scope result = 0;
    if (filled_array){
        Lifetime_Object **object_ptr_array = push_array(scratch, Lifetime_Object*, member_count);
        i32 index = 0;
        for (Node_Ptr *node = first;
             node != 0;
             node = node->next){
            object_ptr_array[index] = node->object_ptr;
            index += 1;
        }
        member_count = lifetime_sort_and_dedup_object_set(object_ptr_array, member_count);
        Lifetime_Key *key = lifetime_get_or_create_intersection_key(lifetime_allocator, object_ptr_array, member_count);
        result = (Managed_Scope)key->dynamic_workspace.scope_id;
    }
    
    return(result);
}

Base_Allocator*
managed_scope_allocator(Application_Links *app, Managed_Scope scope)
{
    Dynamic_Workspace *workspace = get_dynamic_workspace(api_models(app), scope);
    return((workspace != 0)?(&workspace->heap_wrapper):(0));
}

u64
managed_id_group_highest_id(Application_Links *app, String_Const_u8 group){
    return(managed_ids_group_highest_id(&api_models(app)->managed_id_set, group));
}

Managed_ID
managed_id_declare(Application_Links *app, String_Const_u8 group, String_Const_u8 name){
    return(managed_ids_declare(&api_models(app)->managed_id_set, group, name));
}

Managed_ID
managed_id_get(Application_Links *app, String_Const_u8 group, String_Const_u8 name){
    return(managed_ids_get(&api_models(app)->managed_id_set, group, name));
}

void*
managed_scope_get_attachment(Application_Links *app, Managed_Scope scope, Managed_ID id, u64 size){
    Models *models = api_models(app);
    Dynamic_Workspace *workspace = get_dynamic_workspace(models, scope);
    void *result = 0;
    if (workspace != 0){
        Dynamic_Variable_Block *var_block = &workspace->var_block;
        String_Const_u8 data = dynamic_variable_get(var_block, id, size);
        if (data.size >= size){
            result = data.str;
        }
        else{
#define M \
"ERROR: scope attachment already exists with a size smaller than the requested size; no attachment pointer can be returned."
            print_message(app, string_u8_litexpr(M));
#undef M
        }
    }
    return(result);
}

b32
managed_scope_attachment_erase(Application_Links *app, Managed_Scope scope, Managed_ID id){
    Dynamic_Workspace *workspace = get_dynamic_workspace(api_models(app), scope);
    if (workspace != 0){
        table_erase(&workspace->var_block.id_to_data_table, id);
    }
    return(workspace != 0);
}

Managed_Object
alloc_managed_memory_in_scope(Application_Links *app, Managed_Scope scope, i32 item_size, i32 count)
{
    Dynamic_Workspace *workspace = get_dynamic_workspace(api_models(app), scope);
    return((workspace != 0)?(managed_object_alloc_managed_memory(workspace, item_size, count, 0)):(0));
}

Managed_Object
alloc_buffer_markers_on_buffer(Application_Links *app, Buffer_ID buffer_id, i32 count, Managed_Scope *optional_extra_scope)
{
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    Managed_Scope markers_scope = file_get_managed_scope(file);
    if (optional_extra_scope != 0){
        Managed_Object scope_array[2];
        scope_array[0] = markers_scope;
        scope_array[1] = *optional_extra_scope;
        markers_scope = get_managed_scope_with_multiple_dependencies(app, scope_array, 2);
    }
    Dynamic_Workspace *workspace = get_dynamic_workspace(models, markers_scope);
    Managed_Object result = 0;
    if (workspace != 0){
        result = managed_object_alloc_buffer_markers(workspace, buffer_id, count, 0);
    }
    return(result);
}

function Managed_Object_Ptr_And_Workspace
get_dynamic_object_ptrs(Models *models, Managed_Object object){
    Managed_Object_Ptr_And_Workspace result = {};
    u32 hi_id = (object >> 32)&max_u32;
    Dynamic_Workspace *workspace = get_dynamic_workspace(models, hi_id);
    if (workspace != 0){
        u32 lo_id = object&max_u32;
        Managed_Object_Standard_Header *header = (Managed_Object_Standard_Header*)dynamic_workspace_get_pointer(workspace, lo_id);
        if (header != 0){
            result.workspace = workspace;
            result.header = header;
        }
    }
    return(result);
}

u32
managed_object_get_item_size(Application_Links *app, Managed_Object object)
{
    Managed_Object_Ptr_And_Workspace object_ptrs = get_dynamic_object_ptrs(api_models(app), object);
    return((object_ptrs.header != 0)?(object_ptrs.header->item_size):(0));
}

u32
managed_object_get_item_count(Application_Links *app, Managed_Object object)
{
    Managed_Object_Ptr_And_Workspace object_ptrs = get_dynamic_object_ptrs(api_models(app), object);
    return((object_ptrs.header != 0)?(object_ptrs.header->count):(0));
}

void*
managed_object_get_pointer(Application_Links *app, Managed_Object object)
{
    return(get_dynamic_object_memory_ptr(get_dynamic_object_ptrs(api_models(app), object).header));
}

Managed_Object_Type
managed_object_get_type(Application_Links *app, Managed_Object object)
{
    Managed_Object_Ptr_And_Workspace object_ptrs = get_dynamic_object_ptrs(api_models(app), object);
    Managed_Object_Type type = ManagedObjectType_Error;
    if (object_ptrs.header != 0){
        type = object_ptrs.header->type;
        if (type < 0 || ManagedObjectType_COUNT <= type){
            type = ManagedObjectType_Error;
        }
    }
    return(type);
}

b32
managed_object_free(Application_Links *app, Managed_Object object)
{
    u32 hi_id = (object >> 32)&max_u32;
    Dynamic_Workspace *workspace = get_dynamic_workspace(api_models(app), hi_id);
    return((workspace != 0)?(managed_object_free(workspace, object)):(false));
}

// TODO(allen): ELIMINATE STORE & LOAD
b32
managed_object_store_data(Application_Links *app, Managed_Object object, u32 first_index, u32 count, void *mem)
{
    Models *models = api_models(app);
    Managed_Object_Ptr_And_Workspace object_ptrs = get_dynamic_object_ptrs(models, object);
    u8 *ptr = get_dynamic_object_memory_ptr(object_ptrs.header);
    b32 result = false;
    if (ptr != 0){
        u32 item_count = object_ptrs.header->count;
        if (first_index + count <= item_count){
            u32 item_size = object_ptrs.header->item_size;
            block_copy(ptr + first_index*item_size, mem, count*item_size);
            heap_assert_good(&object_ptrs.workspace->heap);
            result = true;
        }
    }
    return(result);
}

b32
managed_object_load_data(Application_Links *app, Managed_Object object, u32 first_index, u32 count, void *mem_out)
{
    Models *models = api_models(app);
    Managed_Object_Ptr_And_Workspace object_ptrs = get_dynamic_object_ptrs(models, object);
    u8 *ptr = get_dynamic_object_memory_ptr(object_ptrs.header);
    b32 result = false;
    if (ptr != 0){
        u32 item_count = object_ptrs.header->count;
        if (first_index + count <= item_count){
            u32 item_size = object_ptrs.header->item_size;
            block_copy(mem_out, ptr + first_index*item_size, count*item_size);
            heap_assert_good(&object_ptrs.workspace->heap);
            result = true;
        }
    }
    return(result);
}

User_Input
get_next_input_raw(Application_Links *app)
{
    Thread_Context *tctx = app->tctx;
    Thread_Context_Extra_Info *tctx_info = (Thread_Context_Extra_Info*)tctx->user_data;
    User_Input result = {};
    if (tctx_info->coroutine != 0){
        Coroutine *coroutine = (Coroutine*)tctx_info->coroutine;
        Co_Out *out = (Co_Out*)coroutine->out;
        out->request = CoRequest_None;
        coroutine_yield(coroutine);
        Co_In *in = (Co_In*)coroutine->in;
        result = in->user_input;
    }
    else{
#define M "ERROR: get_next_input called in a hook that may not make calls to blocking APIs"
        print_message(app, string_u8_litexpr(M));
#undef M
    }
    return(result);
}

User_Input
get_current_input(Application_Links *app)
{
    return(api_models(app)->current_input);
}

void
leave_current_input_unhandled(Application_Links *app){
    api_models(app)->current_input_unhandled = true;
}

void
set_custom_hook(Application_Links *app, Hook_ID hook_id, Void_Func *func_ptr){
    Models *models = (Models*)app->cmd_context;
    switch (hook_id){
        case HookID_BufferViewerUpdate:
        {
            models->buffer_viewer_update = (Hook_Function*)func_ptr;
        }break;
        case HookID_DeltaRule:
        {
            models->delta_rule = (Delta_Rule_Function*)func_ptr;
        }break;
        case HookID_ViewEventHandler:
        {
            models->view_event_handler = (Custom_Command_Function*)func_ptr;
        }break;
        case HookID_Tick:
        {
            models->tick = (Tick_Function*)func_ptr;
        }break;
        case HookID_RenderCaller:
        {
            models->render_caller = (Render_Caller_Function*)func_ptr;
        }break;
        case HookID_WholeScreenRenderCaller:
        {
            models->whole_screen_render_caller = (Whole_Screen_Render_Caller_Function*)func_ptr;
        }break;
        case HookID_BufferNameResolver:
        {
            models->buffer_name_resolver = (Buffer_Name_Resolver_Function*)func_ptr;
        }break;
        case HookID_BeginBuffer:
        {
            models->begin_buffer = (Buffer_Hook_Function*)func_ptr;
        }break;
        case HookID_EndBuffer:
        {
            models->end_buffer = (Buffer_Hook_Function*)func_ptr;
        }break;
        case HookID_NewFile:
        {
            models->new_file = (Buffer_Hook_Function*)func_ptr;
        }break;
        case HookID_SaveFile:
        {
            models->save_file = (Buffer_Hook_Function*)func_ptr;
        }break;
        case HookID_BufferEditRange:
        {
            models->buffer_edit_range = (Buffer_Edit_Range_Function*)func_ptr;
        }break;
        case HookID_BufferRegion:
        {
            models->buffer_region = (Buffer_Region_Function*)func_ptr;
        }break;
        case HookID_Layout:
        {
            models->layout_func = (Layout_Function*)func_ptr;
        }break;
        case HookID_ViewChangeBuffer:
        {
            models->view_change_buffer = (View_Change_Buffer_Function*)func_ptr;
        }break;
    }
}

Void_Func*
get_custom_hook(Application_Links *app, Hook_ID hook_id){
    Void_Func *result = 0;
    Models *models = (Models*)app->cmd_context;
    switch (hook_id){
        case HookID_BufferViewerUpdate:
        {
            result = (Void_Func*)models->buffer_viewer_update;
        }break;
        case HookID_DeltaRule:
        {
            result = (Void_Func*)models->delta_rule;
        }break;
        case HookID_ViewEventHandler:
        {
            result = (Void_Func*)models->view_event_handler;
        }break;
        case HookID_Tick:
        {
            result = (Void_Func*)models->tick;
        }break;
        case HookID_RenderCaller:
        {
            result = (Void_Func*)models->render_caller;
        }break;
        case HookID_WholeScreenRenderCaller:
        {
            result = (Void_Func*)models->whole_screen_render_caller;
        }break;
        case HookID_BufferNameResolver:
        {
            result = (Void_Func*)models->buffer_name_resolver;
        }break;
        case HookID_BeginBuffer:
        {
            result = (Void_Func*)models->begin_buffer;
        }break;
        case HookID_EndBuffer:
        {
            result = (Void_Func*)models->end_buffer;
        }break;
        case HookID_NewFile:
        {
            result = (Void_Func*)models->new_file;
        }break;
        case HookID_SaveFile:
        {
            result = (Void_Func*)models->save_file;
        }break;
        case HookID_BufferEditRange:
        {
            result = (Void_Func*)models->buffer_edit_range;
        }break;
        case HookID_BufferRegion:
        {
            result = (Void_Func*)models->buffer_region;
        }break;
        case HookID_Layout:
        {
            result = (Void_Func*)models->layout_func;
        }break;
        case HookID_ViewChangeBuffer:
        {
            result = (Void_Func*)models->view_change_buffer;
        }break;
    }
    return(result);
}

b32
set_custom_hook_memory_size(Application_Links *app, Hook_ID hook_id, u64 size){
    Models *models = api_models(app);
    b32 result = true;
    switch (hook_id){
        case HookID_DeltaRule:
        {
            models->delta_rule_memory_size = size;
        }break;
        default:
        {
            result = false;
        }break;
    }
    return(result);
}

Mouse_State
get_mouse_state(Application_Links *app)
{
    return(api_models(app)->input->mouse);
}

b32
get_active_query_bars(Application_Links *app, View_ID view_id, i32 max_result_count, Query_Bar_Ptr_Array *array_out)
{
    View *view = api_view(app, view_id);
    b32 result = false;
    if (view != 0){
        i32 count = 0;
        Query_Bar **ptrs = array_out->ptrs;
        for (Query_Slot *slot = view->query_set.used_slot;
             slot != 0 && (count < max_result_count);
             slot = slot->next){
            if (slot->query_bar != 0){
                ptrs[count++] = slot->query_bar;
            }
        }
        array_out->count = count;
        result = true;
    }
    return(result);
}

b32
start_query_bar(Application_Links *app, Query_Bar *bar, u32 flags)
{
    View *active_view = layout_get_active_panel(&api_models(app)->layout)->view;
    Query_Slot *slot = alloc_query_slot(&active_view->query_set);
    if (slot != 0){
        slot->query_bar = bar;
    }
    return(slot != 0);
}

void
end_query_bar(Application_Links *app, Query_Bar *bar, u32 flags)
{
    View *active_view = layout_get_active_panel(&api_models(app)->layout)->view;
    free_query_slot(&active_view->query_set, bar);
}

void
clear_all_query_bars(Application_Links *app, View_ID view_id){
    View *view = api_view(app, view_id);
    if (view != 0){
        free_all_queries(&view->query_set);
    }
}

void
print_message(Application_Links *app, String_Const_u8 message)
{
    Models *models = api_models(app);
    Editing_File *file = models->message_buffer;
    if (file != 0){
        output_file_append(app->tctx, models, file, message);
        file_cursor_to_end(app->tctx, models, file);
    }
}

b32
log_string(Application_Links *app, String_Const_u8 str){
    return(log_string(str));
}

Face_ID
get_largest_face_id(Application_Links *app)
{
    return(api_models(app)->font_set.next_id_counter - 1);
}

History_Record_Index
buffer_history_get_max_record_index(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    History_Record_Index result = 0;
    if (file != 0 && history_is_activated(&file->state.history)){
        result = history_get_record_count(&file->state.history);
    }
    return(result);
}

function void
buffer_history__fill_record_info(Record *record, Record_Info *out){
    out->kind = record->kind;
    out->pos_before_edit = record->pos_before_edit;
    out->edit_number = record->edit_number;
    switch (out->kind){
        case RecordKind_Single:
        {
            out->single_string_forward  = record->single.forward_text ;
            out->single_string_backward = record->single.backward_text;
            out->single_first = record->single.first;
        }break;
        case RecordKind_Group:
        {
            out->group_count = record->group.count;
        }break;
        default:
        {
            InvalidPath;
        }break;
    }
}

// The record at index or, with is_sub_record, the sub record of the group
// record at index.
function Record_Info
api_history_record_info(Application_Links *app, Buffer_ID buffer_id, History_Record_Index index, b32 is_sub_record, i32 sub_index){
    Editing_File *file = api_file(app, buffer_id);
    Record_Info result = {};
    if (file == 0){
        result.error = RecordError_InvalidBuffer;
    }
    else if (!history_is_activated(&file->state.history)){
        result.error = RecordError_NoHistoryAttached;
    }
    else if (index < 0 || history_get_record_count(&file->state.history) < index){
        result.error = RecordError_IndexOutOfBounds;
    }
    else if (index == 0){
        result.error = RecordError_InitialStateDummyRecord;
    }
    else{
        Record *record = history_get_record(&file->state.history, index);
        if (is_sub_record && record->kind != RecordKind_Group){
            result.error = RecordError_WrongRecordTypeAtIndex;
        }
        else{
            if (is_sub_record){
                record = history_get_sub_record(record, sub_index + 1);
            }
            if (record != 0){
                buffer_history__fill_record_info(record, &result);
            }
            else{
                result.error = RecordError_SubIndexOutOfBounds;
            }
        }
    }
    return(result);
}

Record_Info
buffer_history_get_record_info(Application_Links *app, Buffer_ID buffer_id, History_Record_Index index){
    return(api_history_record_info(app, buffer_id, index, false, 0));
}

Record_Info
buffer_history_get_group_sub_record(Application_Links *app, Buffer_ID buffer_id, History_Record_Index index, i32 sub_index){
    return(api_history_record_info(app, buffer_id, index, true, sub_index));
}

History_Record_Index
buffer_history_get_current_state_index(Application_Links *app, Buffer_ID buffer_id){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0 && history_is_activated(&file->state.history))?(file->state.current_record_index):(0));
}

b32
buffer_history_set_current_state_index(Application_Links *app, Buffer_ID buffer_id, History_Record_Index index){
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    b32 result = false;
    if (file != 0 && history_is_activated(&file->state.history)){
        i32 max_index = history_get_record_count(&file->state.history);
        if (0 <= index && index <= max_index){
            edit_change_current_history_state(app->tctx, models, file, index);
            result = true;
        }
    }
    return(result);
}

b32
buffer_history_merge_record_range(Application_Links *app, Buffer_ID buffer_id, History_Record_Index first_index, History_Record_Index last_index, Record_Merge_Flag flags){
    Editing_File *file = api_file(app, buffer_id);
    return((file != 0)?(edit_merge_history_range(app->tctx, api_models(app), file, first_index, last_index, flags)):(false));
}

void
global_history_edit_group_begin(Application_Links *app){
    global_history_adjust_edit_grouping_counter(&api_models(app)->global_history, 1);
}

void
global_history_edit_group_end(Application_Links *app){
    global_history_adjust_edit_grouping_counter(&api_models(app)->global_history, -1);
}

b32
buffer_set_face(Application_Links *app, Buffer_ID buffer_id, Face_ID id)
{
    Editing_File *file = api_file(app, buffer_id);
    Face *face = font_set_face_from_id(&api_models(app)->font_set, id);
    b32 did_change = (file != 0 && face != 0);
    if (did_change){
        file->settings.face_id = face->id;
    }
    return(did_change);
}

Face_Description
get_face_description(Application_Links *app, Face_ID face_id)
{
    Models *models = api_models(app);
    Face_Description description = {};
    if (face_id != 0){
        Face *face = font_set_face_from_id(&models->font_set, face_id);
        if (face != 0){
            description = face->description;
        }
    }
    else{
        description.parameters.aa_mode = FaceAntialiasingMode_8BitMono;
        description.parameters.pt_size = models->settings.font_size;
        description.parameters.hinting = models->settings.use_hinting;
    }
    return(description);
}

Face_Metrics
get_face_metrics(Application_Links *app, Face_ID face_id){
    Face *face = (face_id != 0)?(font_set_face_from_id(&api_models(app)->font_set, face_id)):(0);
    return((face != 0)?(face->metrics):(Face_Metrics{}));
}

Face_Advance_Map
get_face_advance_map(Application_Links *app, Face_ID face_id){
    Face *face = (face_id != 0)?(font_set_face_from_id(&api_models(app)->font_set, face_id)):(0);
    return((face != 0)?(face->advance_map):(Face_Advance_Map{}));
}

Face_ID
get_face_id(Application_Links *app, Buffer_ID buffer_id)
{
    Models *models = api_models(app);
    Face_ID result = 0;
    if (buffer_id != 0){
        Editing_File *file = api_file(app, buffer_id);
        if (file != 0){
            result = file->settings.face_id;
        }
    }
    else{
        result = models->global_face_id;
    }
    return(result);
}

Face_ID
try_create_new_face(Application_Links *app, Face_Description *description)
{
    Models *models = api_models(app);
    Thread_Context *tctx = app->tctx;
    Thread_Context_Extra_Info *tctx_info = (Thread_Context_Extra_Info*)tctx->user_data;
    Face_ID result = 0;
    if (tctx_info != 0 && tctx_info->coroutine != 0){
        Coroutine *coroutine = (Coroutine*)tctx_info->coroutine;
        Assert(coroutine != 0);
        Co_Out *out = (Co_Out*)coroutine->out;
        out->request = CoRequest_NewFontFace;
        out->face_description = description;
        coroutine_yield(coroutine);
        Co_In *in = (Co_In*)coroutine->in;
        result = in->face_id;
    }
    else if (tctx_info != 0){
        // This API does nothing when called from an async thread.
    }
    else{
        Face *new_face = font_set_new_face(&models->font_set, description);
        if (new_face != 0){
            result = new_face->id;
        }
    }
    return(result);
}

b32
try_modify_face(Application_Links *app, Face_ID id, Face_Description *description)
{
    Models *models = api_models(app);
    Thread_Context *tctx = app->tctx;
    Thread_Context_Extra_Info *tctx_info = (Thread_Context_Extra_Info*)tctx->user_data;
    b32 result = false;
    if (tctx_info != 0 && tctx_info->coroutine != 0){
        Coroutine *coroutine = (Coroutine*)tctx_info->coroutine;
        Assert(coroutine != 0);
        Co_Out *out = (Co_Out*)coroutine->out;
        out->request = CoRequest_ModifyFace;
        out->face_description = description;
        out->face_id = id;
        coroutine_yield(coroutine);
        Co_In *in = (Co_In*)coroutine->in;
        result = in->success;
    }
    else if (tctx_info != 0){
        // This API does nothing when called from an async thread.
    }
    else{
        result = font_set_modify_face(&models->font_set, id, description);
    }
    return(result);
}

String_Const_u8
push_hot_directory(Application_Links *app, Arena *arena)
{
    Hot_Directory *hot = &api_models(app)->hot_directory;
    hot_directory_clean_end(hot);
    return(push_string_copy(arena, hot->string));
}

void
set_hot_directory(Application_Links *app, String_Const_u8 string)
{
    hot_directory_set(&api_models(app)->hot_directory, string);
}

void
send_exit_signal(Application_Links *app)
{
    api_models(app)->keep_playing = false;
}

void
hard_exit(Application_Links *app)
{
    api_models(app)->hard_exit = true;
}

void
set_window_title(Application_Links *app, String_Const_u8 title)
{
    Models *models = api_models(app);
    models->has_new_title = true;
    u64 cap_before_null = (u64)(models->title_capacity - 1);
    u64 copy_size = clamp_top(title.size, cap_before_null);
    block_copy(models->title_space, title.str, copy_size);
    models->title_space[copy_size] = 0;
}

// From a view's coroutine the request goes to the main loop. Elsewhere the
// mutex is taken or released here.
function void
api_global_frame_mutex(Application_Links *app, b32 acquire){
    Thread_Context *tctx = app->tctx;
    Thread_Context_Extra_Info *tctx_info = (Thread_Context_Extra_Info*)tctx->user_data;
    if (tctx_info != 0 && tctx_info->coroutine != 0){
        Coroutine *coroutine = (Coroutine*)tctx_info->coroutine;
        Co_Out *out = (Co_Out*)coroutine->out;
        out->request = (acquire)?(CoRequest_AcquireGlobalFrameMutex):(CoRequest_ReleaseGlobalFrameMutex);
        coroutine_yield(coroutine);
    }
    else if (acquire){
        system_acquire_global_frame_mutex(tctx);
    }
    else{
        system_release_global_frame_mutex(tctx);
    }
}

void
acquire_global_frame_mutex(Application_Links *app){
    api_global_frame_mutex(app, true);
}

void
release_global_frame_mutex(Application_Links *app){
    api_global_frame_mutex(app, false);
}

////////////////////////////////

Vec2_f32
draw_string_oriented(Application_Links *app, Face_ID font_id, ARGB_Color color,
                     String_Const_u8 str, Vec2_f32 point, u32 flags, Vec2_f32 delta)
{
    Models *models = api_models(app);
    Face *face = font_set_face_from_id(&models->font_set, font_id);
    f32 width = 0.f;
    if (models->target == 0){
        width = font_string_width(models->target, face, str);
    }
    else{
        width = draw_string(models->target, face, str, point, color, flags, delta);
    }
    return(point + delta*width);
}

f32
get_string_advance(Application_Links *app, Face_ID font_id, String_Const_u8 str)
{
    Models *models = api_models(app);
    return(font_string_width(models->target, font_set_face_from_id(&models->font_set, font_id), str));
}

void
draw_rectangle(Application_Links *app, Rect_f32 rect, f32 roundness, ARGB_Color color){
    Models *models = api_models(app);
    if (models->in_render_mode){
        draw_rectangle(models->target, rect, roundness, color);
    }
}

void
draw_rectangle_outline(Application_Links *app, Rect_f32 rect, f32 roundness, f32 thickness, ARGB_Color color){
    Models *models = api_models(app);
    if (models->in_render_mode){
        draw_rectangle_outline(models->target, rect, roundness, thickness, color);
    }
}

Rect_f32
draw_set_clip(Application_Links *app, Rect_f32 new_clip){
    return(draw_set_clip(api_models(app)->target, new_clip));
}

Text_Layout_ID
text_layout_create(Application_Links *app, Buffer_ID buffer_id, Rect_f32 rect, Buffer_Point buffer_point){
    Models *models = api_models(app);
    Editing_File *file = api_file(app, buffer_id);
    Text_Layout_ID result = 0;
    if (file != 0){
        Thread_Context *tctx = app->tctx;
        Face *face = file_get_face(models, file);
        
        Gap_Buffer *buffer = &file->state.buffer;
        
        Layout_Function *layout_func = file_get_layout_func(file);
        
        Vec2_f32 dim = rect_dim(rect);
        
        i64 line_count = buffer_line_count(buffer);
        i64 line_number = buffer_point.line_number;
        f32 y = -buffer_point.pixel_shift.y;
        for (;line_number <= line_count;
             line_number += 1){
            Layout_Item_List line = file_get_line_layout(tctx, models, file,
                                                         layout_func, dim.x, face,
                                                         line_number);
            f32 next_y = y + line.height;
            if (next_y >= dim.y){
                break;
            }
            y = next_y;
        }
        
        Range_i64 visible_line_number_range = Ii64(buffer_point.line_number, line_number);
        Range_i64 visible_range = Ii64(buffer_get_first_pos_from_line_number(buffer, visible_line_number_range.min),
                                       buffer_get_last_pos_from_line_number(buffer, visible_line_number_range.max));
        
        i64 item_count = range_size_inclusive(visible_range);
        
        Arena arena = make_arena_system();
        Arena *arena_ptr = push_array_zero(&arena, Arena, 1);
        *arena_ptr = arena;
        ARGB_Color *colors_array = push_array_zero(arena_ptr, ARGB_Color, item_count);
        result = text_layout_new(&models->text_layouts, arena_ptr, buffer_id, buffer_point,
                                 visible_range, visible_line_number_range, rect, colors_array,
                                 layout_func);
    }
    return(result);
}

Rect_f32
text_layout_region(Application_Links *app, Text_Layout_ID text_layout_id){
    Text_Layout *layout = text_layout_get(&api_models(app)->text_layouts, text_layout_id);
    return((layout != 0)?(layout->rect):(Rect_f32{}));
}

Range_i64
text_layout_get_visible_range(Application_Links *app, Text_Layout_ID text_layout_id){
    Text_Layout *layout = text_layout_get(&api_models(app)->text_layouts, text_layout_id);
    return((layout != 0)?(layout->visible_range):(Range_i64{}));
}

Range_f32
text_layout_line_on_screen(Application_Links *app, Text_Layout_ID layout_id, i64 line_number){
    Models *models = api_models(app);
    Range_f32 result = {};
    Text_Layout *layout = text_layout_get(&models->text_layouts, layout_id);
    if (layout == 0){
        return(result);
    }
    
    Layout_Function *layout_func = layout->layout_func;
    
    Rect_f32 rect = layout->rect;
    if (range_contains_inclusive(layout->visible_line_number_range, line_number)){
        Editing_File *file = api_file(app, layout->buffer_id);
        if (file != 0){
            f32 width = rect_width(rect);
            Face *face = file_get_face(models, file);
            
            for (i64 line_number_it = layout->visible_line_number_range.first;;
                 line_number_it += 1){
                Layout_Item_List line = file_get_line_layout(app->tctx, models, file,
                                                             layout_func, width, face,
                                                             line_number_it);
                result.max += line.height;
                if (line_number_it == line_number){
                    break;
                }
                result.min = result.max;
            }
            
            result += rect.y0 - layout->point.pixel_shift.y;
        }
    }
    else if (line_number < layout->visible_line_number_range.min){
        result = If32(rect.y0, rect.y0);
    }
    else if (line_number > layout->visible_line_number_range.max){
        result = If32(rect.y1, rect.y1);
    }
    
    return(result);
}

Rect_f32
text_layout_character_on_screen(Application_Links *app, Text_Layout_ID layout_id, i64 pos){
    Models *models = api_models(app);
    Rect_f32 result = {};
    Text_Layout *layout = text_layout_get(&models->text_layouts, layout_id);
    if (layout != 0 && range_contains_inclusive(layout->visible_range, pos)){
        Editing_File *file = api_file(app, layout->buffer_id);
        if (file != 0){
            Gap_Buffer *buffer = &file->state.buffer;
            i64 line_number = buffer_get_line_index(buffer, pos) + 1;
            
            if (range_contains_inclusive(layout->visible_line_number_range, line_number)){
                Rect_f32 rect = layout->rect;
                f32 width = rect_width(rect);
                Face *face = file_get_face(models, file);
                
                Layout_Function *layout_func = layout->layout_func;
                
                f32 y = 0.f;
                Layout_Item_List line = {};
                for (i64 line_number_it = layout->visible_line_number_range.first;;
                     line_number_it += 1){
                    line = file_get_line_layout(app->tctx, models, file,
                                                layout_func, width, face,
                                                line_number_it);
                    if (line_number_it == line_number){
                        break;
                    }
                    y += line.height;
                }
                
                // TODO(allen): optimization: This is some fairly heavy computation.  We really
                // need to accelerate the (pos -> item) lookup within a single
                // Buffer_Layout_Item_List.
                result = Rf32_negative_infinity;
                for (Layout_Item_Block *block = line.first;
                     block != 0;
                     block = block->next){
                    i64 count = block->item_count;
                    Layout_Item *item_ptr = block->items;
                    for (i32 i = 0; i < count; i += 1, item_ptr += 1){
                        if (HasFlag(item_ptr->flags, LayoutItemFlag_Ghost_Character)){
                            continue;
                        }
                        i64 index = item_ptr->index;
                        if (index == pos){
                            result = rect_union(result, item_ptr->rect);
                        }
                        else if (index > pos){
                            break;
                        }
                    }
                }
                
                Vec2_f32 shift = V2f32(rect.x0, rect.y0 + y) - layout->point.pixel_shift;
                result.p0 += shift;
                result.p1 += shift;
            }
        }
    }
    return(result);
}

void
paint_text_color(Application_Links *app, Text_Layout_ID layout_id, Range_i64 range, ARGB_Color color){
    Models *models = api_models(app);
    Text_Layout *layout = text_layout_get(&models->text_layouts, layout_id);
    if (layout != 0){
        range.min = clamp_bot(layout->visible_range.min, range.min);
        range.max = clamp_top(range.max, layout->visible_range.max);
        range.min -= layout->visible_range.min;
        range.max -= layout->visible_range.min;
        ARGB_Color *color_ptr = layout->item_colors + range.min;
        for (i64 i = range.min; i < range.max; i += 1, color_ptr += 1){
            *color_ptr = color;
        }
    }
}

void
paint_text_color_blend(Application_Links *app, Text_Layout_ID layout_id, Range_i64 range, ARGB_Color color, f32 blend){
    Models *models = api_models(app);
    Text_Layout *layout = text_layout_get(&models->text_layouts, layout_id);
    if (layout != 0){
        range.min = clamp_bot(layout->visible_range.min, range.min);
        range.max = clamp_top(range.max, layout->visible_range.max);
        range.min -= layout->visible_range.min;
        range.max -= layout->visible_range.min;
        Vec4_f32 color_v4f32 = unpack_color(color);
        Vec4_f32 color_pm_v4f32 = color_v4f32*blend;
        f32 neg_blend = 1.f - blend;
        ARGB_Color *color_ptr = layout->item_colors + range.min;
        for (i64 i = range.min; i < range.max; i += 1, color_ptr += 1){
            Vec4_f32 color_ptr_v4f32 = unpack_color(*color_ptr);
            Vec4_f32 blended_v4f32 = color_ptr_v4f32*neg_blend + color_pm_v4f32;
            *color_ptr = pack_color(blended_v4f32);
        }
    }
}

b32
text_layout_free(Application_Links *app, Text_Layout_ID text_layout_id){
    Models *models = api_models(app);
    return(text_layout_erase(app->tctx, models, &models->text_layouts, text_layout_id));
}

void
draw_text_layout(Application_Links *app, Text_Layout_ID layout_id, ARGB_Color special_color, ARGB_Color ghost_color){
    Models *models = api_models(app);
    Text_Layout *layout = text_layout_get(&models->text_layouts, layout_id);
    if (layout != 0 && models->target != 0){
        text_layout_render(app->tctx, models, layout, special_color, ghost_color);
    }
}

void
animate_in_n_milliseconds(Application_Links *app, u32 n)
{
    Models *models = api_models(app);
    if (n == 0){
        models->animate_next_frame = true;
    }
    else{
        models->next_animate_delay = Min(models->next_animate_delay, n);
    }
}

String_Match_List
buffer_find_all_matches(Application_Links *app, Arena *arena, Buffer_ID buffer,
                        i32 string_id, Range_i64 range, String_Const_u8 needle,
                        Character_Predicate *predicate, Scan_Direction direction){
    Editing_File *file = api_file(app, buffer);
    String_Match_List list = {};
    if (file != 0){
        if (needle.size > 0){
            Scratch_Block scratch(app, arena);
            List_String_Const_u8 chunks = buffer_get_chunks(scratch, &file->state.buffer);
            buffer_chunks_clamp(&chunks, range);
            if (chunks.node_count > 0){
                u64_Array jump_table = string_compute_needle_jump_table(arena, needle, direction);
                Character_Predicate dummy = {};
                if (predicate == 0){
                    predicate = &dummy;
                }
                list = find_all_matches(arena, max_i32,
                                        chunks, needle, jump_table, predicate,
                                        direction, range.min, buffer, string_id);
            }
        }
    }
    return(list);
}

////////////////////////////////

Profile_Global_List*
get_core_profile_list(Application_Links *app){
    return(&api_models(app)->profile_list);
}


// BOTTOM
