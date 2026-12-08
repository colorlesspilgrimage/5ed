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
// and after redo to each state.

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
custom_layer_init(Application_Links *app){}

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

function void
env_init(Test_Env *env, const char *initial){
    Base_Allocator *allocator = get_base_allocator_system();
    thread_ctx_init(&env->tctx, ThreadKind_Main, allocator, allocator);
    Models *models = models_init();
    env->models = models;
    models->keep_playing = true;
    profile_init(&models->profile_list);
    managed_ids_init(allocator, &models->managed_id_set);
    // No views: the list of open panels is empty, so the edit path fixes no
    // cursors. The count stays 1 so that edit_fix_markers allocates its arrays.
    Panel *root = layout_initialize(models->arena, &models->layout);
    dll_remove(&root->node);
    lifetime_allocator_init(allocator, &models->lifetime_allocator);
    dynamic_workspace_init(&models->lifetime_allocator, DynamicWorkspace_Global, 0, &models->dynamic_workspace);
    global_history_init(&models->global_history);
    log_init();

    Editing_File *file = push_array_zero(models->arena, Editing_File, 1);
    file->id = 1;
    File_Attributes attributes = {};
    file_create_from_string(&env->tctx, models, file, SCu8((u8*)initial, strlen(initial)), attributes);
    env->file = file;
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

int
main(void){
    test_gap_buffer_basics();
    test_empty_file();
    test_undo_redo_sequence();
    test_history_merge();
    test_history_merge_tail();
    u64 seeds[] = {1, 2, 3, 42, 12345, 987654321};
    for (i32 i = 0; i < ArrayCount(seeds); i += 1){
        test_undo_random(seeds[i], 120);
        test_cursor_lean(seeds[i]);
    }
    if (fail_count == 0){
        printf("PASS: buffer and undo (%d checks)\n", check_count);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", fail_count, check_count);
    return(1);
}

// BOTTOM
