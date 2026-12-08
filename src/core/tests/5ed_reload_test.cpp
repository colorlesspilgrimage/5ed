/*
5ed_reload_test.cpp - Test of buffer_reload_from_disk (the reload of a buffer that changed on disk).
*/

// TOP

// Usage: test_reload
// The test includes the core translation unit, makes a Models value with a working set, and makes
// buffers that are attached to real files in a temporary folder. It checks that a reload
// makes the text of the buffer equal to the file, in every kind of change (middle, start, end,
// all of it, to and from an empty file, multi-byte characters), that it is one undo step that undo
// and redo carry through, that the reported range is the part the old text did not have, that a missing file
// leaves the buffer alone, and that the dirty flags are clear afterwards. Then it runs 2000 random
// changes.

#define FIVEED_TEST_LOAD_FILES
#pragma GCC diagnostic ignored "-Wunused-function"
#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>

// The real file functions of the platform layer, as far as the reload needs them.
b32
system_load_handle(Arena* /*scratch*/, char* file_name, Plat_Handle* out){
    int fd = open(file_name, O_RDONLY);
    if (fd != -1){
        *(int*)out = fd;
        return(true);
    }
    return(false);
}

File_Attributes
system_load_attributes(Plat_Handle handle){
    File_Attributes result = {};
    struct stat st;
    if (fstat(*(int*)&handle, &st) == 0){
        result.size = st.st_size;
        result.last_write_time = (u64)st.st_mtim.tv_nsec/1000 + 1000000*(u64)st.st_mtim.tv_sec;
    }
    return(result);
}

b32
system_load_file(Plat_Handle handle, char* buffer, u32 size){
    int got = (int)read(*(int*)&handle, buffer, size);
    return(got >= 0 && (u32)got == size);
}

b32
system_load_close(Plat_Handle handle){
    return(close(*(int*)&handle) == 0);
}

#include "core/5ed_app_target.cpp"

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

global Thread_Context tctx = {};
global Thread_Context_Extra_Info tctx_info = {};
global Models *models = 0;
global Application_Links app = {};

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
    models->view_set.max = MAX_VIEWS;
    models->view_set.views = push_array_zero(models->arena, View, models->view_set.max);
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
    hot_directory_init(models->arena, &models->hot_directory, string_u8_litexpr("/reload/test/"));
    child_process_container_init(allocator, &models->child_processes);
    
    // A scratch buffer, a panel and a view: an edit asks for the active view.
    Editing_File *scratch = working_set_allocate_file(&models->working_set, &models->lifetime_allocator);
    buffer_bind_name(&tctx, models, models->arena, &models->working_set, scratch, string_u8_litexpr("*scratch*"));
    models->scratch_buffer = scratch;
    File_Attributes attributes = {};
    file_create_from_string(&tctx, models, scratch, SCu8(), attributes);
    Panel *root = layout_initialize(models->arena, &models->layout);
    View *view = live_set_alloc_view(&models->lifetime_allocator, &models->view_set, root);
    view->file = scratch;
    view->node_arena = make_arena_system();
    View_Context ctx = {};
    view_push_context(view, &ctx);
    view->cursor_margin = V2f32(0.f, 0.f);
    view->cursor_push_in_multiplier = V2f32(1.5f, 1.5f);
    return(models);
}

global char test_dir[128];

function void
write_file(const char *name, const std::string &text){
    char path[256];
    snprintf(path, sizeof(path), "%s/%s", test_dir, name);
    FILE *file = fopen(path, "wb");
    fwrite(text.data(), 1, text.size(), file);
    fclose(file);
}

// A buffer attached to the file `name` in the test folder, loaded from it.
function Buffer_ID
open_file_buffer(const char *name){
    char path[256];
    snprintf(path, sizeof(path), "%s/%s", test_dir, name);
    Plat_Handle handle = {};
    system_load_handle(0, path, &handle);
    File_Attributes attributes = system_load_attributes(handle);
    std::string text(attributes.size, 0);
    system_load_file(handle, &text[0], (u32)attributes.size);
    system_load_close(handle);
    
    Editing_File *file = working_set_allocate_file(&models->working_set, &models->lifetime_allocator);
    buffer_bind_name(&tctx, models, models->arena, &models->working_set, file, SCu8((u8*)name, strlen(name)));
    file->canon.name_size = strlen(path);
    memcpy(file->canon.name_space, path, file->canon.name_size);
    file_create_from_string(&tctx, models, file, SCu8((u8*)text.data(), text.size()), attributes);
    return(file->id);
}

function std::string
buffer_text(Buffer_ID id){
    i64 size = buffer_get_size(&app, id);
    std::string text((size_t)size, 0);
    if (size > 0){
        buffer_read_range(&app, id, Ii64(0, size), (u8*)&text[0]);
    }
    return(text);
}

// The text must be valid UTF-8 for the cases here.
function b32
valid_utf8(const std::string &text){
    size_t i = 0;
    while (i < text.size()){
        u8 c = (u8)text[i];
        size_t n = (c < 0x80) ? 1 : ((c >> 5) == 6) ? 2 : ((c >> 4) == 14) ? 3 : ((c >> 3) == 30) ? 4 : 0;
        if (n == 0 || i + n > text.size()){
            return(false);
        }
        for (size_t k = 1; k < n; k += 1){
            if (((u8)text[i + k] & 0xc0) != 0x80){
                return(false);
            }
        }
        i += n;
    }
    return(true);
}

// Writes `after` to the file, reloads, and checks everything about the result.
function void
check_reload(Buffer_ID id, const char *name, const std::string &after, const char *what){
    std::string before = buffer_text(id);
    i32 records_before = buffer_history_get_max_record_index(&app, id);
    write_file(name, after);
    Range_i64 changed = {};
    Buffer_Reload_Result result = buffer_reload_from_disk(&app, id, &changed);
    std::string now = buffer_text(id);
    CHECK(now == after, "%s: the text after the reload is '%s', expected '%s'", what, now.c_str(), after.c_str());
    CHECK(buffer_get_dirty_state(&app, id) == DirtyState_UpToDate, "%s: dirty state %u", what, (u32)buffer_get_dirty_state(&app, id));
    if (before == after){
        CHECK(result == BufferReloadResult_Unchanged, "%s: result %u for equal text", what, result);
        CHECK(buffer_history_get_max_record_index(&app, id) == records_before, "%s: an equal reload made a record", what);
        return;
    }
    CHECK(result == BufferReloadResult_Reloaded, "%s: result %u", what, result);
    CHECK(buffer_history_get_max_record_index(&app, id) == records_before + 1, "%s: the reload made %d records",
          what, buffer_history_get_max_record_index(&app, id) - records_before);
    
    // The range: what is outside it is the same in both texts.
    CHECK(0 <= changed.min && changed.min <= changed.max && changed.max <= (i64)after.size(), "%s: range %lld..%lld", what, (long long)changed.min, (long long)changed.max);
    if (0 <= changed.min && changed.max <= (i64)after.size()){
        CHECK(before.compare(0, changed.min, after, 0, changed.min) == 0, "%s: the text before the range differs", what);
        size_t tail = after.size() - changed.max;
        CHECK(tail <= before.size() && before.compare(before.size() - tail, tail, after, changed.max, tail) == 0, "%s: the text after the range differs", what);
        if (valid_utf8(before) && valid_utf8(after)){
            CHECK(valid_utf8(after.substr(changed.min, changed.max - changed.min)), "%s: the range cuts a character", what);
        }
    }
    
    // Undo brings the old text back, and redo the new one.
    i32 state = buffer_history_get_current_state_index(&app, id);
    buffer_history_set_current_state_index(&app, id, state - 1);
    CHECK(buffer_text(id) == before, "%s: undo gives '%s', expected '%s'", what, buffer_text(id).c_str(), before.c_str());
    buffer_history_set_current_state_index(&app, id, state);
    CHECK(buffer_text(id) == after, "%s: redo gives '%s'", what, buffer_text(id).c_str());
    // Undo and redo mark the buffer as changed. The next reload makes it clean again.
    file_clear_dirty_flags(api_file(&app, id));
}

function std::string
random_text(u32 *seed, i32 max_len){
    static const char *pieces[] = {"a", "b", "c", "\n", " ", "\xc3\xa9", "\xc3\xa8", "\xe2\x82\xac", "\xf0\x9f\x98\x80", "xyz", "ab"};
    std::string text;
    i32 n = (i32)(*seed = *seed*1664525u + 1013904223u) >> 8;
    n = (n & 0xffff) % (max_len + 1);
    for (i32 i = 0; i < n; i += 1){
        *seed = *seed*1664525u + 1013904223u;
        text += pieces[(*seed >> 12) % (sizeof(pieces)/sizeof(pieces[0]))];
    }
    return(text);
}

int
main(void){
    snprintf(test_dir, sizeof(test_dir), "/tmp/5ed-reload-test.XXXXXX");
    if (mkdtemp(test_dir) == 0){
        printf("FAIL: cannot make a temporary folder\n");
        return(1);
    }
    models = setup();
    app.tctx = &tctx;
    app.cmd_context = models;
    
    write_file("a.txt", "one\ntwo\nthree\n");
    Buffer_ID id = open_file_buffer("a.txt");
    CHECK(buffer_text(id) == "one\ntwo\nthree\n", "the buffer starts with the text of the file");
    
    check_reload(id, "a.txt", "one\ntwo\nthree\n", "equal");
    check_reload(id, "a.txt", "one\nTWO\nthree\n", "middle line");
    check_reload(id, "a.txt", "zero\none\nTWO\nthree\n", "line at the start");
    check_reload(id, "a.txt", "zero\none\nTWO\nthree\nfour\n", "line at the end");
    check_reload(id, "a.txt", "zero\none\nthree\nfour\n", "line removed");
    check_reload(id, "a.txt", "completely different", "all of it");
    check_reload(id, "a.txt", "", "empty file");
    check_reload(id, "a.txt", "", "empty again");
    check_reload(id, "a.txt", "back again\n", "from empty");
    check_reload(id, "a.txt", "back again\n\n\n", "only the end");
    check_reload(id, "a.txt", "aaa", "repeated characters");
    check_reload(id, "a.txt", "aaaa", "one more repeated character");
    check_reload(id, "a.txt", "aa", "two fewer repeated characters");
    // The same first byte, a different second byte: the edit must cover the whole character.
    check_reload(id, "a.txt", "caf\xc3\xa9 x", "multi-byte: e acute");
    check_reload(id, "a.txt", "caf\xc3\xa8 x", "multi-byte: e grave, same first byte");
    check_reload(id, "a.txt", "caf\xe2\x82\xac x", "multi-byte: euro sign");
    check_reload(id, "a.txt", "caf\xf0\x9f\x98\x80 x", "multi-byte: four bytes");
    check_reload(id, "a.txt", "caf\xf0\x9f\x98\x81 x", "multi-byte: four bytes, last byte differs");
    check_reload(id, "a.txt", "one\r\ntwo\r\n", "crlf");
    check_reload(id, "a.txt", "one\r\nTWO\r\n", "crlf, edit");
    
    {   // The unsaved-changes flag and the unloaded-changes flag are cleared by a reload.
        write_file("a.txt", "x");
        Range_i64 ignored = {};
        buffer_reload_from_disk(&app, id, &ignored);
        Editing_File *file = api_file(&app, id);
        buffer_replace_range(&app, id, Ii64(0, 0), string_u8_litexpr("edit"));
        file_add_dirty_flag(file, DirtyState_UnloadedChanges);
        CHECK(buffer_get_dirty_state(&app, id) == DirtyState_UnsavedChangesAndUnloadedChanges, "both flags set");
        Range_i64 changed = {};
        buffer_reload_from_disk(&app, id, &changed);
        CHECK(buffer_get_dirty_state(&app, id) == DirtyState_UpToDate, "both flags cleared");
        CHECK(buffer_text(id) == "x", "unsaved edit replaced by the disk text");
        // And undo brings the unsaved edit back.
        i32 state = buffer_history_get_current_state_index(&app, id);
        buffer_history_set_current_state_index(&app, id, state - 1);
        CHECK(buffer_text(id) == "editx", "undo of the reload brings back the unsaved edit, got '%s'", buffer_text(id).c_str());
    }
    
    {   // A file that is gone, and a buffer with no file.
        write_file("g.txt", "gone soon");
        Buffer_ID gone = open_file_buffer("g.txt");
        char path[256];
        snprintf(path, sizeof(path), "%s/g.txt", test_dir);
        std::string before = buffer_text(gone);
        unlink(path);
        Range_i64 changed = {};
        Buffer_Reload_Result result = buffer_reload_from_disk(&app, gone, &changed);
        CHECK(result == BufferReloadResult_Failed, "a missing file fails, got %u", result);
        CHECK(buffer_text(gone) == before, "a missing file leaves the text alone");
        result = buffer_reload_from_disk(&app, 99999, &changed);
        CHECK(result == BufferReloadResult_Failed, "an invalid buffer fails, got %u", result);
        // The scratch buffer has no file.
        result = buffer_reload_from_disk(&app, models->scratch_buffer->id, &changed);
        CHECK(result == BufferReloadResult_Failed, "a buffer without a file fails, got %u", result);
    }
    
    {   // Random changes, 2000 of them, on a few buffers.
        write_file("r.txt", "");
        Buffer_ID r = open_file_buffer("r.txt");
        u32 seed = 12345;
        for (i32 i = 0; i < 2000 && fail_count == 0; i += 1){
            std::string text = random_text(&seed, (i%7 == 0) ? 60 : 12);
            if (i%3 == 0){
                // A small change of the current text, which is the common case.
                std::string current = buffer_text(r);
                if (current.size() > 4){
                    size_t at = (seed >> 8) % current.size();
                    while (at > 0 && ((u8)current[at] & 0xc0) == 0x80){
                        at -= 1;
                    }
                    text = current.substr(0, at) + random_text(&seed, 2) + current.substr(at);
                }
            }
            char what[64];
            snprintf(what, sizeof(what), "random %d", i);
            check_reload(r, "r.txt", text, what);
        }
    }
    
    // Clean up.
    char command[256];
    snprintf(command, sizeof(command), "rm -rf %s", test_dir);
    if (system(command) != 0){
        printf("note: could not remove %s\n", test_dir);
    }
    
    if (fail_count == 0){
        printf("PASS: reload: %d checks\n", check_count);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", fail_count, check_count);
    return(1);
}

// BOTTOM
