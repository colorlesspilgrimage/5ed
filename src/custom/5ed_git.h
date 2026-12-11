#if !defined(FIVEED_GIT_H)
#define FIVEED_GIT_H

#define GIT_STATUS_TIMEOUT_MS 10000
#define GIT_READ_TIMEOUT_MS 5000
#define GIT_NETWORK_TIMEOUT_MS 120000
#define GIT_MAX_OUTPUT KB(16384)
#define GIT_DIFF_MAX_OUTPUT KB(2048)
#define GIT_LOG_COUNT 300

enum{
    GitFile_Tracked = 0,
    GitFile_Untracked = 1,
    GitFile_Conflict = 2,
};

struct Git_File{
    String_Const_u8 path;
    String_Const_u8 orig;
    u8 x;
    u8 y;
    u8 kind;
};

struct Git_Branch{
    String_Const_u8 name;
    String_Const_u8 upstream;
    String_Const_u8 track;
    String_Const_u8 oid;
    String_Const_u8 date;
    String_Const_u8 subject;
    b32 is_head;
};

struct Git_Commit{
    String_Const_u8 hash;
    String_Const_u8 short_hash;
    String_Const_u8 author;
    String_Const_u8 date;
    String_Const_u8 refs;
    String_Const_u8 subject;
    String_Const_u8 graph;
    i32 parent_count;
};

struct Git_Stash{
    String_Const_u8 name;
    String_Const_u8 message;
    String_Const_u8 date;
};

struct Git_State{
    Arena arena;
    b32 arena_ready;
    b32 is_repo;
    b32 no_commits;
    String_Const_u8 root;
    String_Const_u8 error;

    String_Const_u8 head;
    String_Const_u8 head_oid;
    String_Const_u8 upstream;
    b32 has_ab;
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

    Git_Branch *remote_branches;
    i32 remote_branch_count;
    Git_Branch *tags;
    i32 tag_count;

    Git_Branch *worktrees;
    i32 worktree_count;
    Git_Branch *submodules;
    i32 submodule_count;
    b32 want_worktrees;
    b32 want_submodules;

    String_Const_u8 remote;
    i32 commit_limit;
    b32 graph;
    i32 op;
};

enum{
    GitOp_None = 0,
    GitOp_Merge,
    GitOp_Rebase,
    GitOp_CherryPick,
    GitOp_Revert,
};

function b32 git_file_has_staged(Git_File *file);
function b32 git_file_has_unstaged(Git_File *file);

function void git_refresh(Git_State *git, char *dir);
function void git_free(Git_State *git);

struct Git_Refresh;
function Git_Refresh* git_refresh_start(Git_State *options, char *dir);
function b32 git_refresh_done(Git_Refresh *refresh);
function void git_refresh_take(Git_Refresh *refresh, Git_State *git);
function void git_refresh_abandon(Git_Refresh *refresh);

function String_Const_u8 git_text_file(Arena *arena, Git_State *git, Git_File *file);
function String_Const_u8 git_text_commit(Arena *arena, Git_State *git, Git_Commit *commit);
function String_Const_u8 git_text_branch(Arena *arena, Git_State *git, Git_Branch *branch);
function String_Const_u8 git_text_stash(Arena *arena, Git_State *git, Git_Stash *stash);

struct Git_Result{
    b32 ok;
    char command[512];
    char message[1024];
};

function b32 git_op_stage(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_unstage(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_stage_all(Git_State *git, Git_Result *result);
function b32 git_op_unstage_all(Git_State *git, Git_Result *result);
function b32 git_op_discard(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_ignore(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_commit(Git_State *git, String_Const_u8 summary, String_Const_u8 description, Git_Result *result);
function b32 git_op_amend(Git_State *git, Git_Result *result);
function Git_File* git_commit_files(Arena *arena, Git_State *git, Git_Commit *commit, i32 *count);
function String_Const_u8 git_text_commit_file(Arena *arena, Git_State *git, Git_Commit *commit, Git_File *file);

struct Git_Command{
    char *argv[40];
    i32 count;
    // Set when a name argument starts with '-'. Such a command is never run.
    b32 refused;
};

function void git_cmd_checkout(Git_Command *c, char *ref);
function void git_cmd_checkout_remote(Git_Command *c, char *remote_branch);
function void git_cmd_new_branch(Git_Command *c, char *name, char *start);
function void git_cmd_rename_branch(Git_Command *c, char *old_name, char *new_name);
function void git_cmd_delete_branch(Git_Command *c, char *name, b32 force);
function void git_cmd_delete_remote_branch(Git_Command *c, char *remote, char *branch);
function void git_cmd_delete_tag(Git_Command *c, char *name);
function void git_cmd_merge(Git_Command *c, char *name);
function void git_cmd_rebase(Git_Command *c, char *onto);
function void git_cmd_fetch(Git_Command *c);
function void git_cmd_pull(Git_Command *c);
function void git_cmd_push(Git_Command *c, b32 force, char *set_upstream_remote, char *branch);
function b32 git_cmd_op(Git_Command *c, i32 op, i32 action);

enum{
    GitReset_Soft = 0,
    GitReset_Mixed,
    GitReset_Hard,
};
function void git_cmd_reset(Git_Command *c, i32 mode, char *ref);
function void git_cmd_revert(Git_Command *c, char *hash, b32 is_merge);
function void git_cmd_cherry_pick(Git_Command *c, char **hashes, i32 count);
function void git_cmd_fixup_commit(Git_Command *c, char *hash);
function void git_cmd_stash_push(Git_Command *c, char *message);
function void git_cmd_stash_apply(Git_Command *c, char *name, b32 drop);
function void git_cmd_stash_drop(Git_Command *c, char *name);
function b32 git_undo_command(Git_State *git, Git_Command *c, char *what, i32 what_max, char *from_branch, i32 from_max);

enum{
    GitEdit_Drop = 0,
    GitEdit_Squash,
    GitEdit_Fixup,
    GitEdit_Edit,
    GitEdit_Reword,
    GitEdit_MoveNewer,
    GitEdit_MoveOlder,
};
function b32 git_history_edit(Git_State *git, Git_Commit *commit, i32 action, char *message, Git_Result *result);
function String_Const_u8 git_commit_message(Arena *arena, Git_State *git, Git_Commit *commit);

struct Git_Hunk{
    i32 first;
    i32 count;
};
struct Git_Diff{
    Arena arena;
    b32 ready;
    b32 staged;
    String_Const_u8 *lines;
    i32 line_count;
    i32 header_count;
    Git_Hunk *hunks;
    i32 hunk_count;
};
function b32 git_diff_load(Git_State *git, Git_File *file, b32 staged, Git_Diff *diff);
function void git_diff_free(Git_Diff *diff);
function i32 git_diff_hunk_of(Git_Diff *diff, i32 line);
function b32 git_diff_is_change(Git_Diff *diff, i32 line);
function b32 git_diff_apply(Git_State *git, Git_Diff *diff, b32 *selected, Git_Result *result);

function b32 git_run_command(Git_State *git, Git_Command *c, Git_Result *result);

struct Git_Job{
    Run_Job run;
    char *argv[44];
    char *cwd;
    Git_Result result;
    b32 active;
};
function b32 git_job_start(Git_Job *job, Git_State *git, Git_Command *c);
function b32 git_job_poll(Git_Job *job, Git_Result *result);

function void git_parse_status(Git_State *git, String_Const_u8 text);
function void git_parse_branches(Git_State *git, String_Const_u8 text);
function void git_parse_log(Git_State *git, String_Const_u8 text);
function void git_parse_remote_branches(Git_State *git, String_Const_u8 text);
function void git_parse_tags(Git_State *git, String_Const_u8 text);
function void git_parse_stash(Git_State *git, String_Const_u8 text);
function void git_parse_worktrees(Git_State *git, String_Const_u8 text);
function void git_parse_submodules(Git_State *git, String_Const_u8 text);

function String_Const_u8 git_text_worktree(Arena *arena, Git_State *git, Git_Branch *worktree);
function String_Const_u8 git_text_submodule(Arena *arena, Git_State *git, Git_Branch *submodule);
function b32 git_superproject(Git_State *git, char *out, i32 max);
function void git_cmd_worktree_add(Git_Command *c, char *path);
function void git_cmd_worktree_remove(Git_Command *c, char *path, b32 force);
function void git_cmd_submodule_update(Git_Command *c, char *path);

#define GIT_BOX_COUNT 5
#define GIT_BOX_MAIN 5
#define GIT_BOX_LOG 6
#define GIT_LOG_MAX 40
#define GIT_COPY_MAX 24
#define GIT_PROMPT_MAX 4096

enum{
    GitPrompt_None = 0,
    GitPrompt_Commit,
    GitPrompt_NewBranch,
    GitPrompt_RenameBranch,
    GitPrompt_Reword,
    GitPrompt_Stash,
    GitPrompt_Filter,
    GitPrompt_NewWorktree,
};

enum{
    GitConfirm_None = 0,
    GitConfirm_Discard,
    GitConfirm_Amend,
    GitConfirm_DeleteBranch,
    GitConfirm_ForceDeleteBranch,
    GitConfirm_DeleteRemoteBranch,
    GitConfirm_DeleteTag,
    GitConfirm_Merge,
    GitConfirm_Rebase,
    GitConfirm_PushNew,
    GitConfirm_ForcePush,
    GitConfirm_Operation,
    GitConfirm_Reset,
    GitConfirm_ResetHard,
    GitConfirm_Revert,
    GitConfirm_Drop,
    GitConfirm_Squash,
    GitConfirm_Fixup,
    GitConfirm_StashDrop,
    GitConfirm_Undo,
    GitConfirm_RemoveWorktree,
    GitConfirm_ForceRemoveWorktree,
};

enum{
    GitTab_Local = 0,
    GitTab_Remote,
    GitTab_Tags,
    GitTab_Worktrees,
    GIT_TAB_COUNT,
};

struct Git_Cells{
    i32 x0, y0, x1, y1;
};

struct Git_Panel{
    b32 in_use;
    Buffer_ID buffer;
    Git_State git;
    char *dir;

    i32 focus;
    i32 cursor[GIT_BOX_COUNT];
    i32 scroll[GIT_BOX_COUNT];
    i32 page_rows[GIT_BOX_COUNT];
    i32 branch_tab;
    i32 files_tab;
    i32 tab_cursor[GIT_TAB_COUNT];
    i32 tab_scroll[GIT_TAB_COUNT];

    Arena text_arena;
    b32 text_ready;
    b32 main_dirty;
    String_Const_u8 *main_lines;
    i32 main_line_count;
    i32 main_scroll;
    i32 main_page_rows;
    b32 show_help;

    String_Const_u8 message;
    char message_data[256];

    View_ID draw_view;
    Rect_f32 draw_region;
    f32 cell_w;
    f32 cell_h;
    Git_Cells boxes[GIT_BOX_LOG + 1];
    b32 was_active;

    struct Log_Entry{
        b32 ok;
        char text[640];
    };
    Log_Entry log[GIT_LOG_MAX];
    i32 log_count;

    b32 staging;
    Git_Diff sdiff;
    b32 *s_sel;
    i32 s_cursor;
    i32 s_anchor;
    i32 s_scroll;
    i32 s_page_rows;
    b32 s_hunk_mode;
    char s_path[1024];

    char filter[GIT_BOX_COUNT][128];
    b32 all_staged;
    b32 all_unstaged;
    b32 menu_open;
    i32 menu_cursor;

    char copied[GIT_COPY_MAX][48];
    i32 copied_count;

    i32 prompt_kind;
    char prompt_title[64];
    i32 prompt_fields;
    i32 prompt_field;
    char prompt_text[2][GIT_PROMPT_MAX];
    i32 prompt_len[2];
    i32 prompt_cursor[2];
    i32 confirm_kind;
    char confirm_text[256];
    char confirm_path[1024];
    char confirm_arg[64];
    char prompt_arg[256];

    b32 in_commit;
    Arena sub_arena;
    b32 sub_ready;
    Git_File *sub_files;
    i32 sub_count;
    char sub_hash[48];
    i32 sub_cursor;
    i32 sub_scroll;
};

global Git_Panel git_panel;

#endif
