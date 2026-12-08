// Git panel model: what the panel shows, read from the `git` program. No drawing here and no
// editor calls, so the tests can run it against real repositories. See 5ed_git.cpp and ROADMAP
// item 12. The panel is 5ed_git_ui.cpp.

#if !defined(FIVEED_GIT_H)
#define FIVEED_GIT_H

#define GIT_STATUS_TIMEOUT_MS 10000
#define GIT_READ_TIMEOUT_MS 5000
#define GIT_MAX_OUTPUT KB(16384)
#define GIT_DIFF_MAX_OUTPUT KB(2048)
#define GIT_LOG_COUNT 300

enum{
    GitFile_Tracked = 0,
    GitFile_Untracked = 1,
    GitFile_Conflict = 2,
};

struct Git_File{
    String_Const_u8 path; // relative to the top of the repository
    String_Const_u8 orig; // the old path of a rename or copy, else empty
    u8 x;    // the index column of `git status`, '.' for unchanged
    u8 y;    // the work tree column, '.' for unchanged
    u8 kind; // GitFile_*
};

struct Git_Branch{
    String_Const_u8 name;
    String_Const_u8 upstream; // empty if none
    String_Const_u8 track;    // "ahead 1", "behind 2", "ahead 1, behind 2", "gone" or empty
    String_Const_u8 oid;      // short
    String_Const_u8 date;     // relative
    String_Const_u8 subject;
    b32 is_head;
};

struct Git_Commit{
    String_Const_u8 hash;      // 40 characters
    String_Const_u8 short_hash;
    String_Const_u8 author;
    String_Const_u8 date;      // relative
    String_Const_u8 refs;      // "HEAD -> main, origin/main" or empty
    String_Const_u8 subject;
    i32 parent_count;
};

struct Git_Stash{
    String_Const_u8 name;    // stash@{0}
    String_Const_u8 message;
    String_Const_u8 date;    // relative
};

struct Git_State{
    Arena arena;           // everything below, cleared by git_refresh
    b32 arena_ready;
    b32 is_repo;           // the directory is in a repository
    b32 no_commits;        // the repository has no commit yet
    String_Const_u8 root;  // the top of the work tree
    String_Const_u8 error; // why is_repo is false, or what failed last, or empty

    String_Const_u8 head;      // branch name, or "(detached)"
    String_Const_u8 head_oid;  // full, or empty with no commits
    String_Const_u8 upstream;  // empty if none
    b32 has_ab;                // upstream, ahead and behind are known
    i32 ahead;
    i32 behind;

    Git_File *files;
    i32 file_count;
    Git_Branch *branches;
    i32 branch_count;
    Git_Commit *commits;
    i32 commit_count;
    Git_Stash *stashes;
    i32 stash_count;
};

// How a file shows in the list: staged, changed in the work tree, untracked, conflicted.
function b32 git_file_has_staged(Git_File *file);
function b32 git_file_has_unstaged(Git_File *file);

function void git_refresh(Git_State *git, char *dir);
function void git_free(Git_State *git);

// The text of a diff or log for the main box. Returns an empty string if git fails; the message
// is then in *error (if not null).
function String_Const_u8 git_text_file(Arena *arena, Git_State *git, Git_File *file);
function String_Const_u8 git_text_commit(Arena *arena, Git_State *git, Git_Commit *commit);
function String_Const_u8 git_text_branch(Arena *arena, Git_State *git, Git_Branch *branch);
function String_Const_u8 git_text_stash(Arena *arena, Git_State *git, Git_Stash *stash);

// Parsers, exposed for the tests. They allocate from git->arena.
function void git_parse_status(Git_State *git, String_Const_u8 text);
function void git_parse_branches(Git_State *git, String_Const_u8 text);
function void git_parse_log(Git_State *git, String_Const_u8 text);
function void git_parse_stash(Git_State *git, String_Const_u8 text);


////////////////////////////////
// The panel (5ed_git_ui.cpp)

#define GIT_BOX_COUNT 5   // Status, Files, Branches, Commits, Stash
#define GIT_BOX_MAIN 5

struct Git_Cells{
    i32 x0, y0, x1, y1; // in cells of the panel, x1 and y1 one past
};

struct Git_Panel{
    b32 in_use;
    Buffer_ID buffer;
    Git_State git;
    char *dir;       // where the panel was opened: the repository is the one that holds it

    i32 focus;                     // 0 to 4
    i32 cursor[GIT_BOX_COUNT];     // the selected line of each box
    i32 scroll[GIT_BOX_COUNT];     // the first line shown
    i32 page_rows[GIT_BOX_COUNT];  // the lines the box showed at the last draw

    // The main box: the text for the selected line, cut into lines.
    Arena text_arena;
    b32 text_ready;
    b32 main_dirty;               // the selection changed: read the text before the next draw
    String_Const_u8 *main_lines;
    i32 main_line_count;
    i32 main_scroll;
    i32 main_page_rows;
    b32 show_help;

    String_Const_u8 message;      // shown in the bar at the bottom until the next key
    char message_data[256];

    // Where things were drawn last, for the mouse and for refreshing when the panel is entered.
    View_ID draw_view;
    Rect_f32 draw_region;
    f32 cell_w;
    f32 cell_h;
    Git_Cells boxes[GIT_BOX_COUNT + 1];
    b32 was_active;
};

global Git_Panel git_panel;

#endif
