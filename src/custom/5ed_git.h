// Git panel model: what the panel shows, read from the `git` program. No drawing here and no
// editor calls, so the tests can run it against real repositories. See 5ed_git.cpp and ROADMAP
// item 12. The panel is 5ed_git_ui.cpp.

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
    String_Const_u8 graph;     // the graph columns in front of the commit ("| * "), empty without a graph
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

    // Remote branches and tags, shown in the branches box next to the local branches.
    Git_Branch *remote_branches;
    i32 remote_branch_count;
    Git_Branch *tags;
    i32 tag_count;

    // Worktrees and submodules, in the lists of Git_Branch: name is the path, oid the short hash,
    // subject the branch or the description, track the state. They are read only when want_* is
    // set, because each one runs git once more.
    Git_Branch *worktrees;
    i32 worktree_count;
    Git_Branch *submodules;
    i32 submodule_count;
    b32 want_worktrees;
    b32 want_submodules;

    String_Const_u8 remote;  // the remote that push and fetch use: the upstream's, else the first one; empty if none
    // What git_refresh reads of the history. 0 and false give 300 commits and no graph.
    i32 commit_limit;
    b32 graph;
    i32 op;                  // GitOp_*: a merge, rebase, cherry-pick or revert that is not finished
};

enum{
    GitOp_None = 0,
    GitOp_Merge,
    GitOp_Rebase,
    GitOp_CherryPick,
    GitOp_Revert,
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

// Commands that change the repository. Each runs git, fills *result and returns result->ok. The
// command line, as the command log shows it, is in result->command, and the first lines git
// wrote (or the reason it failed) are in result->message. The caller reads the repository
// again afterwards (git_refresh).
struct Git_Result{
    b32 ok;
    char command[512];
    char message[1024];
};

function b32 git_op_stage(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_unstage(Git_State *git, Git_File *file, Git_Result *result);
function b32 git_op_stage_all(Git_State *git, Git_Result *result);
function b32 git_op_unstage_all(Git_State *git, Git_Result *result);
// Throws the changes of the file away: staged and in the work tree. A new file is deleted.
function b32 git_op_discard(Git_State *git, Git_File *file, Git_Result *result);
// Adds the path of a new file to .gitignore at the top of the repository.
function b32 git_op_ignore(Git_State *git, Git_File *file, Git_Result *result);
// Commits what is staged. description can be empty.
function b32 git_op_commit(Git_State *git, String_Const_u8 summary, String_Const_u8 description, Git_Result *result);
// Puts what is staged into the last commit, keeping its message.
function b32 git_op_amend(Git_State *git, Git_Result *result);
// The files changed by a commit, as a list of Git_File (x is the letter of `git diff-tree`,
// y is '.'; orig is the old path of a rename). Allocated from `arena`.
function Git_File* git_commit_files(Arena *arena, Git_State *git, Git_Commit *commit, i32 *count);
// The diff of one file of a commit.
function String_Const_u8 git_text_commit_file(Arena *arena, Git_State *git, Git_Commit *commit, Git_File *file);

// A git command line, for the commands of the branches box. argv has no "git" in front and ends
// with a null. The strings are not copied; they must live until the command is started.
struct Git_Command{
    char *argv[40];
    i32 count;
};

function void git_cmd_checkout(Git_Command *c, char *ref);
function void git_cmd_checkout_remote(Git_Command *c, char *remote_branch); // a local branch that tracks it
function void git_cmd_new_branch(Git_Command *c, char *name, char *start); // start can be empty
function void git_cmd_rename_branch(Git_Command *c, char *old_name, char *new_name);
function void git_cmd_delete_branch(Git_Command *c, char *name, b32 force);
function void git_cmd_delete_remote_branch(Git_Command *c, char *remote, char *branch);
function void git_cmd_delete_tag(Git_Command *c, char *name);
function void git_cmd_merge(Git_Command *c, char *name);
function void git_cmd_rebase(Git_Command *c, char *onto);
function void git_cmd_fetch(Git_Command *c);
function void git_cmd_pull(Git_Command *c);
// A push of the current branch. With set_upstream the remote and branch are named and the branch gets an upstream.
function void git_cmd_push(Git_Command *c, b32 force, char *set_upstream_remote, char *branch);
// What to do about an unfinished merge, rebase, cherry-pick or revert: 0 continue, 1 abort, 2 skip (rebase and cherry-pick).
function b32 git_cmd_op(Git_Command *c, i32 op, i32 action);

// Stage 4: history. Commands that act on one commit or on a stash.
enum{
    GitReset_Soft = 0,
    GitReset_Mixed,
    GitReset_Hard,
};
function void git_cmd_reset(Git_Command *c, i32 mode, char *ref);
function void git_cmd_revert(Git_Command *c, char *hash, b32 is_merge);
function void git_cmd_cherry_pick(Git_Command *c, char **hashes, i32 count); // oldest first
function void git_cmd_fixup_commit(Git_Command *c, char *hash);               // commits what is staged as "fixup! ..."
function void git_cmd_stash_push(Git_Command *c, char *message);              // everything, new files too; message can be empty
function void git_cmd_stash_apply(Git_Command *c, char *name, b32 drop);      // drop: pop
function void git_cmd_stash_drop(Git_Command *c, char *name);
// The command that goes back one step of the reflog: a checkout goes back to the branch it left, anything
// else is `reset --soft HEAD@{1}` for a commit (the changes stay staged) and `reset --keep HEAD@{1}` for the rest,
// which stops if it would lose changes. *what gets the reflog entry.
function b32 git_undo_command(Git_State *git, Git_Command *c, char *what, i32 what_max, char *from_branch, i32 from_max);

// Changes to the commits of the current branch, by an interactive rebase that is told what to do
// by a small script instead of an editor.
enum{
    GitEdit_Drop = 0,
    GitEdit_Squash,    // into the commit before it (older)
    GitEdit_Fixup,     // the same, and the message of the older one stays
    GitEdit_Edit,      // the rebase stops at the commit, to change it: continue it with git_cmd_op
    GitEdit_Reword,    // needs message
    GitEdit_MoveNewer, // swap with the next newer commit
    GitEdit_MoveOlder, // swap with the next older commit
};
function b32 git_history_edit(Git_State *git, Git_Commit *commit, i32 action, char *message, Git_Result *result);
// The whole message of a commit (summary, a blank line, description), allocated from arena.
function String_Const_u8 git_commit_message(Arena *arena, Git_State *git, Git_Commit *commit);

// Stage 5: stage by hunk and by line. A diff of one file is read into lines and hunks. Some of the
// change lines (the ones that start with + or -) are chosen, and git_diff_apply makes a patch from
// them and gives it to `git apply --cached --recount` (reversed, to unstage).
struct Git_Hunk{
    i32 first;  // the index of its @@ line in Git_Diff.lines
    i32 count;  // the lines of the hunk, with the @@ line
};
struct Git_Diff{
    Arena arena;
    b32 ready;
    b32 staged;                 // the diff of the index against HEAD; else the work tree against the index
    String_Const_u8 *lines;
    i32 line_count;
    i32 header_count;           // the lines before the first hunk
    Git_Hunk *hunks;
    i32 hunk_count;
};
function b32 git_diff_load(Git_State *git, Git_File *file, b32 staged, Git_Diff *diff);
function void git_diff_free(Git_Diff *diff);
// The hunk that holds the line, or -1 for the header.
function i32 git_diff_hunk_of(Git_Diff *diff, i32 line);
function b32 git_diff_is_change(Git_Diff *diff, i32 line);
// selected has one entry per line; only the change lines count. False with a message if nothing is selected.
function b32 git_diff_apply(Git_State *git, Git_Diff *diff, b32 *selected, Git_Result *result);

// Runs the command and waits (the tests, and the commands that are fast).
function b32 git_run_command(Git_State *git, Git_Command *c, Git_Result *result);

// The same on a thread, for the commands that can take long. The panel starts it, polls
// git_job_poll each frame, and shows the result when it returns true.
struct Git_Job{
    Run_Job run;
    char *argv[42];
    char *cwd;
    Git_Result result;   // the command line, filled when started
    b32 active;
};
function b32 git_job_start(Git_Job *job, Git_State *git, Git_Command *c);
function b32 git_job_poll(Git_Job *job, Git_Result *result);

// Parsers, exposed for the tests. They allocate from git->arena.
function void git_parse_status(Git_State *git, String_Const_u8 text);
function void git_parse_branches(Git_State *git, String_Const_u8 text);
function void git_parse_log(Git_State *git, String_Const_u8 text);
function void git_parse_remote_branches(Git_State *git, String_Const_u8 text);
function void git_parse_tags(Git_State *git, String_Const_u8 text);
function void git_parse_stash(Git_State *git, String_Const_u8 text);
function void git_parse_worktrees(Git_State *git, String_Const_u8 text);
function void git_parse_submodules(Git_State *git, String_Const_u8 text);

// The text of a worktree or a submodule for the main box.
function String_Const_u8 git_text_worktree(Arena *arena, Git_State *git, Git_Branch *worktree);
function String_Const_u8 git_text_submodule(Arena *arena, Git_State *git, Git_Branch *submodule);
// The work tree of the repository that has this one as a submodule, into out; false if there is none.
function b32 git_superproject(Git_State *git, char *out, i32 max);
function void git_cmd_worktree_add(Git_Command *c, char *path);
function void git_cmd_worktree_remove(Git_Command *c, char *path, b32 force);
function void git_cmd_submodule_update(Git_Command *c, char *path);


////////////////////////////////
// The panel (5ed_git_ui.cpp)

#define GIT_BOX_COUNT 5   // Status, Files, Branches, Commits, Stash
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
    GitConfirm_PushNew,         // no upstream yet: push and set it
    GitConfirm_ForcePush,
    GitConfirm_Operation,       // continue, abort or skip the unfinished operation
    GitConfirm_Reset,           // s, m or h: soft, mixed, hard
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

// The lists of the branches box.
enum{
    GitTab_Local = 0,
    GitTab_Remote,
    GitTab_Tags,
    GitTab_Worktrees,
    GIT_TAB_COUNT,
};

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
    i32 branch_tab;                // GitTab_*: what the branches box lists
    i32 files_tab;                 // 0: the changed files, 1: the submodules
    i32 tab_cursor[GIT_TAB_COUNT]; // cursor and scroll of the lists that are not shown
    i32 tab_scroll[GIT_TAB_COUNT];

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
    Git_Cells boxes[GIT_BOX_LOG + 1];
    b32 was_active;

    // The command log: what the panel ran, newest last.
    struct Log_Entry{
        b32 ok;
        char text[640];
    };
    Log_Entry log[GIT_LOG_MAX];
    i32 log_count;

    // The staging view (Enter on a file): the diff in lines, a cursor, and the lines chosen to stage.
    b32 staging;
    Git_Diff sdiff;
    b32 *s_sel;                    // one flag per line of sdiff, malloc'd
    i32 s_cursor;
    i32 s_anchor;                  // the other end of a range of lines, or -1
    i32 s_scroll;
    i32 s_page_rows;
    b32 s_hunk_mode;               // the cursor is a whole hunk
    char s_path[1024];

    char filter[GIT_BOX_COUNT][128]; // the filter of each box (/): the lines that do not have the text are not in the lists
    b32 all_staged;                // before the filter: a file is staged
    b32 all_unstaged;              // before the filter: a file has changes in the work tree
    b32 menu_open;                 // the menu of commands (x)
    i32 menu_cursor;

    // Commits marked with C, for V to cherry-pick.
    char copied[GIT_COPY_MAX][48];
    i32 copied_count;

    // A text prompt over the panel (the commit message), and a yes or no question.
    i32 prompt_kind;
    char prompt_title[64];
    i32 prompt_fields;             // 1 or 2
    i32 prompt_field;              // the field with the cursor
    char prompt_text[2][GIT_PROMPT_MAX];
    i32 prompt_len[2];
    i32 prompt_cursor[2];          // byte offsets
    i32 confirm_kind;
    char confirm_text[256];
    char confirm_path[1024];       // what the question is about
    char confirm_arg[64];          // the hash or the name the question acts on
    char prompt_arg[256];          // what the name prompt is about: the branch to rename, or to start from

    // The files of one commit, shown in place of the commits (Enter on a commit).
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
