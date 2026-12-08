/*
5ed_buffer_undo_test.cpp - Headless checks of the gap buffer, the edit path and undo.
*/

// TOP

// Usage: test_buffer_undo
// The test includes the whole core translation unit so that it can call the
// internal functions. It makes a Models value with the parts that file
// creation, edit_single and history need. It needs no display and no files.
// A random sequence of edits is applied to a file and to a std::string.
// The file must match the string after every edit, after undo to each state
// and after redo to each state. A second environment has one view with a fake
// face and layout: the cursor, the mark and the scroll lines must follow single
// edits and batches as the reference says, and every pair of ordered edits on
// a small text must leave the right line starts.

// The custom layer calls some core functions. This test does not include it.
#pragma GCC diagnostic ignored "-Wunused-function"
#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"
#include "core/5ed_app_target.cpp"

#include <stdio.h>
#include <string.h>
#include <string>
#include <vector>

// The core layer calls this function of the custom layer.
// The test does not start the custom layer.
void
custom_layer_init(Application_Links */*app*/){}

global i32 fail_count = 0;
global i32 check_count = 0;

#define CHECK(cond, ...) do{ \
check_count += 1; \
if (!(cond)){ \
fail_count += 1; \
printf("FAIL: %s:%d: %s: ", __FILE__, __LINE__, #cond); \
printf(__VA_ARGS__); \
printf("\n"); \
} } while(0)

struct Test_Env{
    Thread_Context tctx;
    Models *models;
    Editing_File *file;
    View *view;
};

function std::string
file_text(Test_Env *env){
    Gap_Buffer *buffer = &env->file->state.buffer;
    Scratch_Block scratch(&env->tctx);
    String_Const_u8 s = buffer_stringify(scratch, buffer, Ii64(0, buffer_size(buffer)));
    return(std::string((char*)s.str, (size_t)s.size));
}

function i64
ref_line_count(std::string &text){
    i64 count = 1;
    for (size_t i = 0; i < text.size(); i += 1){
        if (text[i] == '\n'){
            count += 1;
        }
    }
    return(count);
}

// Compares the buffer with the reference: text, size, lines and cursors.
function void
check_matches(Test_Env *env, std::string &ref, const char *what){
    Gap_Buffer *buffer = &env->file->state.buffer;
    std::string got = file_text(env);
    CHECK(got == ref, "%s: text differs (got %zu bytes, want %zu)", what, got.size(), ref.size());
    CHECK(buffer_size(buffer) == (i64)ref.size(), "%s: size", what);
    if (got != ref){
        return;
    }
    // Every position must map to the same line and column as the reference.
    i64 line = 1;
    i64 col = 1;
    i64 bad = 0;
    for (i64 pos = 0; pos <= (i64)ref.size(); pos += 1){
        Buffer_Cursor cursor = buffer_cursor_from_pos(buffer, pos);
        if (cursor.pos != pos || cursor.line != line || cursor.col != col){
            bad += 1;
            if (bad <= 3){
                printf("  %s: pos %lld: got line %lld col %lld, want line %lld col %lld\n",
                       what, (long long)pos, (long long)cursor.line, (long long)cursor.col,
                       (long long)line, (long long)col);
            }
        }
        if (pos < (i64)ref.size()){
            if (ref[(size_t)pos] == '\n'){
                line += 1;
                col = 1;
            }
            else{
                col += 1;
            }
        }
    }
    CHECK(bad == 0, "%s: %lld positions map to the wrong line or column", what, (long long)bad);
    CHECK(buffer_line_count(buffer) == ref_line_count(ref), "%s: line count got %lld want %lld",
          what, (long long)buffer_line_count(buffer), (long long)ref_line_count(ref));
    // Line number to position.
    i64 lines = ref_line_count(ref);
    i64 start = 0;
    for (i64 ln = 1; ln <= lines; ln += 1){
        Buffer_Cursor cursor = buffer_cursor_from_line_col(buffer, ln, 1);
        if (cursor.pos != start || cursor.line != ln){
            CHECK(false, "%s: line %lld starts at %lld, want %lld", what, (long long)ln,
                  (long long)cursor.pos, (long long)start);
            break;
        }
        size_t nl = ref.find('\n', (size_t)start);
        if (nl == std::string::npos){
            break;
        }
        start = (i64)nl + 1;
    }
}

// A fixed-width layout with no wrapping: every character is 10 by 16 pixels, one
// item per character, a blank item for an empty line. It stands in for the
// layout of the custom layer, which this test does not include.
#define TEST_CHAR_W 10.f
#define TEST_LINE_H 16.f

function Layout_Item_List
test_layout(Application_Links */*app*/, Arena *arena, Buffer_ID /*buffer*/, Range_i64 range, Face_ID face, f32 /*width*/){
    Layout_Item_List list = {};
    list.input_index_range = range;
    list.manifested_index_range = Ii64_neg_inf;
    i64 count = Max(range.max - range.min, 1);
    Layout_Item_Block *block = push_array_zero(arena, Layout_Item_Block, 1);
    block->items = push_array_zero(arena, Layout_Item, count);
    block->item_count = count;
    block->character_count = count;
    block->face = face;
    sll_queue_push(list.first, list.last, block);
    list.node_count = 1;
    list.item_count = count;
    list.character_count = count;
    for (i64 i = 0; i < count; i += 1){
        Layout_Item *item = &block->items[i];
        item->index = range.min + i;
        item->codepoint = 'x';
        item->rect = Rf32(V2f32((f32)i*TEST_CHAR_W, 0.f), V2f32((f32)(i + 1)*TEST_CHAR_W, TEST_LINE_H));
        item->padded_y1 = TEST_LINE_H;
        list.manifested_index_range.min = Min(list.manifested_index_range.min, item->index);
        list.manifested_index_range.max = Max(list.manifested_index_range.max, item->index);
    }
    list.height = TEST_LINE_H;
    return(list);
}

// Adds a face with ASCII advances and no glyph images to the font set.
function Face_ID
env_make_face(Models *models){
    Font_Set *set = &models->font_set;
    Arena face_arena = make_arena_system();
    Face *face = push_array_zero(&face_arena, Face, 1);
    face->metrics.text_height = 14.f;
    face->metrics.line_height = TEST_LINE_H;
    face->metrics.ascent = 12.f;
    face->metrics.descent = -4.f;
    face->metrics.line_skip = 2.f;
    face->metrics.max_advance = TEST_CHAR_W;
    face->metrics.space_advance = TEST_CHAR_W;
    face->metrics.decimal_digit_advance = TEST_CHAR_W;
    face->metrics.hex_digit_advance = TEST_CHAR_W;
    face->metrics.byte_advance = TEST_CHAR_W;
    face->advance_map.codepoint_to_index.table = make_table_u32_u16(get_base_allocator_system(), 128);
    face->advance_map.index_count = 128;
    face->advance_map.advance = push_array_zero(&face_arena, f32, 128);
    for (u32 c = 0; c < 128; c += 1){
        table_insert(&face->advance_map.codepoint_to_index.table, c, (u16)c);
        face->advance_map.advance[c] = TEST_CHAR_W;
    }
    face->advance_map.codepoint_to_index.max_index = 127;
    face->id = set->next_id_counter;
    set->next_id_counter += 1;
    Font_Face_Slot *slot = push_array_zero(&set->arena, Font_Face_Slot, 1);
    slot->arena = face_arena;
    slot->face = face;
    table_insert(&set->id_to_slot_table, face->id, (u64)slot);
    return(face->id);
}

function void
env_init(Test_Env *env, const char *initial, b32 with_view = false){
    Base_Allocator *allocator = get_base_allocator_system();
    thread_ctx_init(&env->tctx, ThreadKind_Main, allocator);
    Models *models = models_init();
    env->models = models;
    models->keep_playing = true;
    managed_ids_init(allocator, &models->managed_id_set);
    // Without a view the list of open panels is empty, so the edit path fixes no
    // cursors. The count stays 1 so that edit_fix_markers allocates its arrays.
    // With a view the one panel stays open and holds the view.
    Panel *root = layout_initialize(models->arena, &models->layout);
    if (!with_view){
        dll_remove(&root->node);
    }
    else{
        root->rect_full = Ri32(0, 0, 800, 160);
        root->rect_inner = root->rect_full;
        models->virtual_event_arena = make_arena_system();
        font_set_init(&models->font_set);
        models->global_face_id = env_make_face(models);
        models->layout_func = test_layout;
        models->view_set.max = MAX_VIEWS;
        models->view_set.views = push_array_zero(models->arena, View, models->view_set.max);
        dll_init_sentinel(&models->view_set.free_sentinel);
        for (i32 i = models->view_set.max - 1; i >= 0; i -= 1){
            dll_insert(&models->view_set.free_sentinel, models->view_set.views + i);
        }
    }
    lifetime_allocator_init(allocator, &models->lifetime_allocator);
    dynamic_workspace_init(&models->lifetime_allocator, DynamicWorkspace_Global, 0, &models->dynamic_workspace);
    global_history_init(&models->global_history);
    log_init();

    Editing_File *file = push_array_zero(models->arena, Editing_File, 1);
    file->id = 1;
    File_Attributes attributes = {};
    file_create_from_string(&env->tctx, models, file, SCu8((u8*)initial, strlen(initial)), attributes);
    env->file = file;

    if (with_view){
        View *view = live_set_alloc_view(&models->lifetime_allocator, &models->view_set, root);
        view->node_arena = make_arena_system();
        View_Context ctx = {};
        view_push_context(view, &ctx);
        view->cursor_margin = V2f32(0.f, 0.f);
        view->cursor_push_in_multiplier = V2f32(1.5f, 1.5f);
        view_set_file(&env->tctx, models, view, file);
        env->view = view;
    }
}

function void
env_edit(Test_Env *env, i64 first, i64 one_past_last, const std::string &text){
    Edit_Behaviors behaviors = {};
    behaviors.pos_before_edit = first;
    edit_single(&env->tctx, env->models, env->file, Ii64(first, one_past_last),
                SCu8((u8*)text.data(), text.size()), behaviors);
}

////////////////////////////////

function void
test_gap_buffer_basics(void){
    Test_Env env = {};
    env_init(&env, "hello\nworld\n");
    std::string ref = "hello\nworld\n";
    check_matches(&env, ref, "initial");

    // Insert in the middle, at the start, at the end, in the gap.
    env_edit(&env, 5, 5, " there");
    ref.insert(5, " there");
    check_matches(&env, ref, "insert middle");
    env_edit(&env, 0, 0, ">> ");
    ref.insert(0, ">> ");
    check_matches(&env, ref, "insert start");
    env_edit(&env, (i64)ref.size(), (i64)ref.size(), "tail");
    ref.append("tail");
    check_matches(&env, ref, "insert end");
    env_edit(&env, 4, 4, "\n\n");
    ref.insert(4, "\n\n");
    check_matches(&env, ref, "insert newlines");
    // Delete across a line break, then everything.
    env_edit(&env, 2, 9, "");
    ref.erase(2, 7);
    check_matches(&env, ref, "delete across newline");
    env_edit(&env, 0, (i64)ref.size(), "");
    ref.clear();
    check_matches(&env, ref, "delete all");
    env_edit(&env, 0, 0, "x");
    ref = "x";
    check_matches(&env, ref, "insert into empty");
}

function void
test_empty_file(void){
    Test_Env env = {};
    env_init(&env, "");
    std::string ref = "";
    check_matches(&env, ref, "empty file");
    CHECK(history_get_record_count(&env.file->state.history) == 0, "empty file has no records");
}

function void
test_undo_redo_sequence(void){
    Test_Env env = {};
    env_init(&env, "one\ntwo\nthree\n");
    std::vector<std::string> states;
    states.push_back("one\ntwo\nthree\n");
    std::string ref = states[0];

    struct Step{ i64 first; i64 end; const char *text; };
    Step steps[] = {
        {3, 3, " and a half"},
        {0, 3, "ONE"},
        {14, 14, "\nfour"},
        {5, 6, ""},
        {0, 0, "// "},
    };
    for (i32 i = 0; i < ArrayCount(steps); i += 1){
        env_edit(&env, steps[i].first, steps[i].end, steps[i].text);
        ref.replace((size_t)steps[i].first, (size_t)(steps[i].end - steps[i].first), steps[i].text);
        states.push_back(ref);
        check_matches(&env, ref, "forward step");
    }
    History *history = &env.file->state.history;
    CHECK(history_get_record_count(history) == ArrayCount(steps), "record count %d", history_get_record_count(history));
    CHECK(env.file->state.current_record_index == ArrayCount(steps), "current index at end");

    // Undo to every earlier state, then redo to every later state.
    for (i32 target = ArrayCount(steps) - 1; target >= 0; target -= 1){
        edit_change_current_history_state(&env.tctx, env.models, env.file, target);
        check_matches(&env, states[(size_t)target], "undo");
        CHECK(env.file->state.current_record_index == target, "index after undo");
    }
    for (i32 target = 1; target <= ArrayCount(steps); target += 1){
        edit_change_current_history_state(&env.tctx, env.models, env.file, target);
        check_matches(&env, states[(size_t)target], "redo");
    }
    // Jump straight back to the start and to the end.
    edit_change_current_history_state(&env.tctx, env.models, env.file, 0);
    check_matches(&env, states[0], "jump to start");
    edit_change_current_history_state(&env.tctx, env.models, env.file, ArrayCount(steps));
    check_matches(&env, states.back(), "jump to end");

    // A new edit after an undo drops the redo records.
    edit_change_current_history_state(&env.tctx, env.models, env.file, 2);
    ref = states[2];
    env_edit(&env, 0, 0, "new ");
    ref.insert(0, "new ");
    check_matches(&env, ref, "edit after undo");
    CHECK(history_get_record_count(history) == 3, "redo records dropped, count %d", history_get_record_count(history));
    CHECK(env.file->state.current_record_index == 3, "index after edit after undo");
    edit_change_current_history_state(&env.tctx, env.models, env.file, 2);
    check_matches(&env, states[2], "undo the new edit");
}

function void
test_undo_random(u64 seed, i32 edit_count){
    Test_Env env = {};
    env_init(&env, "int main(){\n    return 0;\n}\n");
    std::vector<std::string> states;
    std::string ref = file_text(&env);
    states.push_back(ref);

    u64 state = seed;
    auto next = [&](u64 n) -> u64{
        state = state*6364136223846793005ull + 1442695040888963407ull;
        return((state >> 33) % n);
    };
    const char *pieces[] = {"a", "xyz", "\n", "  ", "foo(bar);\n", "\n\n", "{", "}", "", "long piece of text with several words"};

    for (i32 i = 0; i < edit_count; i += 1){
        i64 size = (i64)ref.size();
        i64 first = (i64)next((u64)size + 1);
        i64 len = (i64)next((u64)(size - first) + 1);
        if (len > 8 && next(2) == 0){
            len = 8;
        }
        std::string text = pieces[next(ArrayCount(pieces))];
        env_edit(&env, first, first + len, text);
        ref.replace((size_t)first, (size_t)len, text);
        states.push_back(ref);
        if (i % 10 == 0){
            check_matches(&env, ref, "random forward");
        }
    }
    check_matches(&env, ref, "random end");

    for (i32 target = edit_count - 1; target >= 0; target -= 1){
        edit_change_current_history_state(&env.tctx, env.models, env.file, target);
        if (target % 7 == 0){
            check_matches(&env, states[(size_t)target], "random undo");
        }
        else{
            CHECK(file_text(&env) == states[(size_t)target], "random undo text at %d", target);
        }
    }
    check_matches(&env, states[0], "random undo to start");

    // Random jumps in the history.
    for (i32 i = 0; i < 40; i += 1){
        i32 target = (i32)next((u64)edit_count + 1);
        edit_change_current_history_state(&env.tctx, env.models, env.file, target);
        CHECK(file_text(&env) == states[(size_t)target], "random jump text at %d", target);
    }
}

function void
test_history_merge(void){
    // Merging a range of records keeps the text at both ends of the range.
    Test_Env env = {};
    env_init(&env, "abc");
    std::vector<std::string> states;
    std::string ref = "abc";
    states.push_back(ref);
    for (i32 i = 0; i < 6; i += 1){
        std::string text(1, (char)('0' + i));
        env_edit(&env, (i64)ref.size(), (i64)ref.size(), text);
        ref.append(text);
        states.push_back(ref);
    }
    History *history = &env.file->state.history;
    CHECK(history_get_record_count(history) == 6, "six records");
    edit_merge_history_range(&env.tctx, env.models, env.file, 2, 5, RecordMergeFlag_StateInRange_MoveStateForward);
    CHECK(history_get_record_count(history) == 3, "records after merge: %d", history_get_record_count(history));
    check_matches(&env, ref, "merge keeps text");
    // The merged records undo as one step: 6 records became 3.
    edit_change_current_history_state(&env.tctx, env.models, env.file, 0);
    check_matches(&env, states[0], "merge undo to start");
    edit_change_current_history_state(&env.tctx, env.models, env.file, history_get_record_count(history));
    check_matches(&env, ref, "merge redo to end");
}

function void
test_history_merge_tail(void){
    // Merging the last records runs the group optimizer. Adjacent appends
    // fold into one single record.
    Test_Env env = {};
    env_init(&env, "abc");
    std::vector<std::string> states;
    std::string ref = "abc";
    states.push_back(ref);
    for (i32 i = 0; i < 6; i += 1){
        std::string text(1, (char)('0' + i));
        env_edit(&env, (i64)ref.size(), (i64)ref.size(), text);
        ref.append(text);
        states.push_back(ref);
    }
    History *history = &env.file->state.history;
    edit_merge_history_range(&env.tctx, env.models, env.file, 3, 6, RecordMergeFlag_StateInRange_MoveStateForward);
    CHECK(history_get_record_count(history) == 3, "records after tail merge: %d", history_get_record_count(history));
    check_matches(&env, ref, "tail merge keeps text");
    edit_change_current_history_state(&env.tctx, env.models, env.file, 2);
    check_matches(&env, states[2], "tail merge undo one record");
    edit_change_current_history_state(&env.tctx, env.models, env.file, 0);
    check_matches(&env, states[0], "tail merge undo to start");
    edit_change_current_history_state(&env.tctx, env.models, env.file, 3);
    check_matches(&env, ref, "tail merge redo to end");
}

// The cursor update rules as they were before they were merged into one
// function: the reference for test_cursor_lean.
function void
ref_update_cursors(Cursor_With_Index *pos, i32 count, Batch_Edit *batch, b32 lean_r){
    Cursor_With_Index *end_pos = pos + count;
    i64 shift_amount = 0;
    for (; batch != 0 && pos < end_pos; batch = batch->next){
        Range_i64 range = batch->edit.range;
        i64 len = batch->edit.text.size;
        for (;pos < end_pos && pos->pos < range.first; pos += 1){
            pos->pos += shift_amount;
        }
        if (lean_r){
            i64 new_pos = range.first + len + shift_amount;
            for (;pos < end_pos && pos->pos < range.one_past_last; pos += 1){
                pos->pos = new_pos;
            }
        }
        else{
            i64 new_pos = range.first + shift_amount;
            for (;pos < end_pos && pos->pos <= range.one_past_last; pos += 1){
                pos->pos = new_pos;
            }
        }
        shift_amount += len - (range.one_past_last - range.first);
    }
    for (;pos < end_pos; pos += 1){
        pos->pos += shift_amount;
    }
}

// Random sorted cursors through random batches of edits, both lean rules,
// against the reference.
function void
test_cursor_lean(u64 seed){
    u64 state = seed;
    auto next = [&](u64 n) -> u64{
        state = state*6364136223846793005ull + 1442695040888963407ull;
        return((state >> 33) % n);
    };
    const char *texts[] = {"", "a", "xyz", "0123456789"};
    for (i32 round = 0; round < 200; round += 1){
        Batch_Edit edits[8] = {};
        i32 edit_count = (i32)next(8) + 1;
        i64 at = (i64)next(4);
        for (i32 i = 0; i < edit_count; i += 1){
            edits[i].edit.range.first = at;
            edits[i].edit.range.one_past_last = at + (i64)next(5);
            edits[i].edit.text = SCu8((char*)texts[next(ArrayCount(texts))]);
            edits[i].next = (i + 1 < edit_count)?(&edits[i + 1]):(0);
            at = edits[i].edit.range.one_past_last + (i64)next(4);
        }
        Cursor_With_Index got[16] = {};
        Cursor_With_Index want[16] = {};
        i32 count = (i32)next(17);
        i64 p = 0;
        for (i32 i = 0; i < count; i += 1){
            p += (i64)next(3);
            got[i].pos = want[i].pos = p;
            got[i].index = want[i].index = i;
        }
        for (i32 lean_r = 0; lean_r <= 1; lean_r += 1){
            Cursor_With_Index g[16];
            Cursor_With_Index w[16];
            block_copy(g, got, sizeof(g));
            block_copy(w, want, sizeof(w));
            buffer_update_cursors(g, count, edits, lean_r);
            ref_update_cursors(w, count, edits, lean_r);
            b32 same = true;
            for (i32 i = 0; i < count; i += 1){
                same = same && (g[i].pos == w[i].pos);
            }
            CHECK(same, "cursor lean %d, seed %llu, round %d", lean_r, (unsigned long long)seed, round);
        }
    }
}


////////////////////////////////
// Cursor, mark and scroll tracking with a view

struct Edit_Ref{
    i64 first;
    i64 end;
    std::string text;
};

// Where a position goes through sorted, non-overlapping edits in old
// coordinates. A position inside or at the end of a replaced range moves to the
// start of it; a position after it shifts. This is the rule of the cursors that
// do not lean right.
function i64
ref_fix_pos(i64 pos, const std::vector<Edit_Ref> &edits){
    i64 shift = 0;
    for (size_t i = 0; i < edits.size(); i += 1){
        const Edit_Ref &e = edits[i];
        if (pos < e.first){
            break;
        }
        if (pos <= e.end){
            return(e.first + shift);
        }
        shift += (i64)e.text.size() - (e.end - e.first);
    }
    return(pos + shift);
}

function void
ref_apply(std::string &text, const std::vector<Edit_Ref> &edits){
    for (size_t i = edits.size(); i > 0; i -= 1){
        const Edit_Ref &e = edits[i - 1];
        text.replace((size_t)e.first, (size_t)(e.end - e.first), e.text);
    }
}

function i64
ref_line_of(const std::string &text, i64 pos){
    i64 line = 1;
    for (i64 i = 0; i < pos; i += 1){
        if (text[(size_t)i] == '\n'){
            line += 1;
        }
    }
    return(line);
}

function i64
ref_line_start(const std::string &text, i64 line){
    i64 pos = 0;
    for (i64 ln = 1; ln < line; ln += 1){
        size_t nl = text.find('\n', (size_t)pos);
        if (nl == std::string::npos){
            break;
        }
        pos = (i64)nl + 1;
    }
    return(pos);
}

struct View_Place{
    i64 cursor;
    i64 mark;
    i64 scroll_line;
    i64 target_line;
};

function void
env_place_view(Test_Env *env, View_Place place){
    if (env->view == 0){
        return;
    }
    Buffer_Scroll scroll = {};
    scroll.position.line_number = place.scroll_line;
    scroll.target.line_number = place.target_line;
    view_set_cursor_and_scroll(&env->tctx, env->models, env->view, place.cursor, scroll);
    env->view->mark = place.mark;
}

function View_Place
env_view_place(Test_Env *env){
    if (env->view == 0){
        return(View_Place{});
    }
    File_Edit_Positions edit_pos = view_get_edit_pos(env->view);
    View_Place place = {};
    place.cursor = edit_pos.cursor_pos;
    place.mark = env->view->mark;
    place.scroll_line = edit_pos.scroll.position.line_number;
    place.target_line = edit_pos.scroll.target.line_number;
    return(place);
}

// What the view must hold after the edits, from the old text and the old place.
function View_Place
ref_view_place(const std::string &old_text, View_Place old_place, const std::vector<Edit_Ref> &edits){
    std::string new_text = old_text;
    ref_apply(new_text, edits);
    View_Place place = {};
    place.cursor = ref_fix_pos(old_place.cursor, edits);
    place.mark = ref_fix_pos(old_place.mark, edits);
    place.scroll_line = ref_line_of(new_text, ref_fix_pos(ref_line_start(old_text, old_place.scroll_line), edits));
    place.target_line = ref_line_of(new_text, ref_fix_pos(ref_line_start(old_text, old_place.target_line), edits));
    return(place);
}

function void
check_view_place(Test_Env *env, View_Place want, const char *what){
    if (env->view == 0){
        return;
    }
    View_Place got = env_view_place(env);
    CHECK(got.cursor == want.cursor, "%s: cursor got %lld want %lld", what, (long long)got.cursor, (long long)want.cursor);
    CHECK(got.mark == want.mark, "%s: mark got %lld want %lld", what, (long long)got.mark, (long long)want.mark);
    CHECK(got.scroll_line == want.scroll_line, "%s: scroll line got %lld want %lld", what, (long long)got.scroll_line, (long long)want.scroll_line);
    CHECK(got.target_line == want.target_line, "%s: target line got %lld want %lld", what, (long long)got.target_line, (long long)want.target_line);
}

// Runs the edits through edit_single (one edit) or edit_batch (more), then checks
// the text, the line starts and the place of the view.
function void
env_apply_edits(Test_Env *env, std::string &ref, const std::vector<Edit_Ref> &edits, const char *what){
    View_Place old_place = env_view_place(env);
    std::string old_text = ref;
    View_Place want = ref_view_place(old_text, old_place, edits);
    Edit_Behaviors behaviors = {};
    if (edits.size() == 1){
        behaviors.pos_before_edit = edits[0].first;
        env_edit(env, edits[0].first, edits[0].end, edits[0].text);
    }
    else{
        std::vector<Batch_Edit> batch(edits.size());
        for (size_t i = 0; i < edits.size(); i += 1){
            batch[i].edit.range = Ii64(edits[i].first, edits[i].end);
            batch[i].edit.text = SCu8((u8*)edits[i].text.data(), edits[i].text.size());
            batch[i].next = (i + 1 < edits.size())?(&batch[i + 1]):(0);
        }
        b32 ok = edit_batch(&env->tctx, env->models, env->file, &batch[0], behaviors);
        CHECK(ok, "%s: edit_batch refused the batch", what);
    }
    ref_apply(ref, edits);
    i32 fails_before = fail_count;
    check_matches(env, ref, what);
    check_view_place(env, want, what);
    if (fail_count != fails_before){
        printf("  %s: old text '", what);
        for (size_t i = 0; i < old_text.size(); i += 1){ printf(old_text[i] == '\n'?"\\n":"%c", old_text[i]); }
        printf("'\n");
        for (size_t i = 0; i < edits.size(); i += 1){
            printf("  edit %lld..%lld '%s'\n", (long long)edits[i].first, (long long)edits[i].end, edits[i].text.c_str());
        }
    }
}

function void
test_view_tracking(void){
    Test_Env env = {};
    env_init(&env, "alpha\nbeta\ngamma\ndelta\n", true);
    std::string ref = file_text(&env);
    {
        // The view starts at the top.
        View_Place place = env_view_place(&env);
        CHECK(place.cursor == 0 && place.scroll_line == 1, "view starts at the top");
    }
    // Cursor in "gamma" (line 3), mark in "beta", scroll at line 2, target line 3.
    env_place_view(&env, View_Place{13, 8, 2, 3});
    check_view_place(&env, View_Place{13, 8, 2, 3}, "placed");

    std::vector<Edit_Ref> edits;
    // Insert before everything: positions shift by the length.
    edits = {{0, 0, "XX"}};
    env_apply_edits(&env, ref, edits, "insert at start");
    check_view_place(&env, View_Place{15, 10, 2, 3}, "insert at start, literal");
    // Insert a line before the scroll line: the scroll lines move down.
    edits = {{0, 0, "new\n"}};
    env_apply_edits(&env, ref, edits, "insert line at start");
    check_view_place(&env, View_Place{19, 14, 3, 4}, "insert line at start, literal");
    // Insert exactly at the cursor: the cursor stays before the new text.
    edits = {{19, 19, "ins"}};
    env_apply_edits(&env, ref, edits, "insert at cursor");
    check_view_place(&env, View_Place{19, 14, 3, 4}, "insert at cursor, literal");
    // Delete a range that holds the cursor: it moves to the start of the range.
    // It also holds the start of the target line, so the target moves up a line.
    edits = {{15, 25, ""}};
    env_apply_edits(&env, ref, edits, "delete over cursor");
    check_view_place(&env, View_Place{15, 14, 3, 3}, "delete over cursor, literal");
    // Delete the lines above the scroll: the scroll lines move up.
    edits = {{0, 4, ""}};
    env_apply_edits(&env, ref, edits, "delete first line");
    check_view_place(&env, View_Place{11, 10, 2, 2}, "delete first line, literal");
    // A batch of three: one before, one over the mark, one after the cursor.
    edits = {{0, 1, "AAA"}, {9, 11, "\n\n"}, {16, 16, "tail"}};
    env_apply_edits(&env, ref, edits, "batch of three");
}

function void
test_edit_random(u64 seed, b32 with_view){
    u64 state = seed;
    auto next = [&](u64 n) -> u64{
        state = state*6364136223846793005ull + 1442695040888963407ull;
        return((state >> 33) % n);
    };
    Test_Env env = {};
    env_init(&env, "one\ntwo two\n\nfour four four\nfive\nsix\n", with_view);
    std::string ref = file_text(&env);
    const char *pieces[] = {"", "a", "xyz", "\n", "ab\ncd\n", "\n\n", "long piece of text"};
    for (i32 round = 0; round < 300; round += 1){
        i64 size = (i64)ref.size();
        i64 lines = ref_line_of(ref, size);
        View_Place place = {};
        place.cursor = (i64)next((u64)size + 1);
        place.mark = (i64)next((u64)size + 1);
        place.scroll_line = (i64)next((u64)lines) + 1;
        place.target_line = (i64)next((u64)lines) + 1;
        env_place_view(&env, place);

        std::vector<Edit_Ref> edits;
        i32 count = (round % 3 == 0)?1:((i32)next(4) + 1);
        i64 at = (i64)next(4);
        for (i32 i = 0; i < count && at <= size; i += 1){
            Edit_Ref e;
            e.first = at;
            e.end = Min(size, at + (i64)next(6));
            e.text = pieces[next(ArrayCount(pieces))];
            edits.push_back(e);
            at = e.end + (i64)next(8);
            if (e.end == e.first && e.text.empty()){
                // An empty edit at one place must not touch the next one.
                at += 1;
            }
        }
        if (edits.empty()){
            continue;
        }
        // Keep the text from emptying: the next round needs at least one character.
        i64 new_size = size;
        for (size_t i = 0; i < edits.size(); i += 1){
            new_size += (i64)edits[i].text.size() - (edits[i].end - edits[i].first);
        }
        if (new_size < 1){
            edits[0].text = "z";
        }
        env_apply_edits(&env, ref, edits, "random edits");
    }
}


// Every pair of ordered, non-touching edits on a small text, applied as one
// batch: the text and the line starts must match the reference.
function void
test_batch_exhaustive(void){
    const char *initial = "ab\ncd\n\ne";
    const char *texts[] = {"", "x", "\n", "p\nq\n"};
    Test_Env env = {};
    env_init(&env, initial);
    std::string ref = initial;
    i64 size = (i64)strlen(initial);
    i32 cases = 0;
    i32 reported = 0;
    for (i64 f1 = 0; f1 <= size; f1 += 1){
    for (i64 e1 = f1; e1 <= size; e1 += 1){
    for (i64 f2 = e1 + 1; f2 <= size; f2 += 1){
    for (i64 e2 = f2; e2 <= size; e2 += 1){
    for (i32 t1 = 0; t1 < ArrayCount(texts); t1 += 1){
    for (i32 t2 = 0; t2 < ArrayCount(texts); t2 += 1){
        // Reset the text with one edit.
        std::string now = file_text(&env);
        env_edit(&env, 0, (i64)now.size(), initial);
        ref = initial;
        std::vector<Edit_Ref> edits;
        edits.push_back(Edit_Ref{f1, e1, texts[t1]});
        edits.push_back(Edit_Ref{f2, e2, texts[t2]});
        std::vector<Batch_Edit> batch(2);
        for (size_t i = 0; i < 2; i += 1){
            batch[i].edit.range = Ii64(edits[i].first, edits[i].end);
            batch[i].edit.text = SCu8((u8*)edits[i].text.data(), edits[i].text.size());
            batch[i].next = (i == 0)?(&batch[1]):(0);
        }
        Edit_Behaviors behaviors = {};
        edit_batch(&env.tctx, env.models, env.file, &batch[0], behaviors);
        ref_apply(ref, edits);
        i32 before = fail_count;
        check_matches(&env, ref, "exhaustive batch");
        cases += 1;
        if (fail_count != before && reported < 3){
            reported += 1;
            printf("  case %lld..%lld '%s' and %lld..%lld '%s'\n", (long long)f1, (long long)e1, texts[t1],
                   (long long)f2, (long long)e2, texts[t2]);
        }
    }}}}}}
    CHECK(cases > 1000, "exhaustive batch ran %d cases", cases);
}

int
main(void){
    test_gap_buffer_basics();
    test_empty_file();
    test_undo_redo_sequence();
    test_history_merge();
    test_history_merge_tail();
    test_view_tracking();
    test_batch_exhaustive();
    u64 seeds[] = {1, 2, 3, 42, 12345, 987654321};
    for (i32 i = 0; i < ArrayCount(seeds); i += 1){
        test_undo_random(seeds[i], 120);
        test_cursor_lean(seeds[i]);
        test_edit_random(seeds[i], false);
        test_edit_random(seeds[i], true);
    }
    if (fail_count == 0){
        printf("PASS: buffer and undo (%d checks)\n", check_count);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", fail_count, check_count);
    return(1);
}

// BOTTOM
