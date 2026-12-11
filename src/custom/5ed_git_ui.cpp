global char *git_box_names[GIT_BOX_COUNT] = { (char*)"Status", (char*)"Files", (char*)"Branches", (char*)"Commits", (char*)"Stash" };
function void git_set_filter(Git_Panel *panel, i32 box);
function void git_submodule_enter(Git_Panel *panel);
function void git_apply_filters(Git_Panel *panel);
function void git_staging_close(Git_Panel *panel);
function void git_staging_reload(Git_Panel *panel);
function void git_staging_select(Git_Panel *panel);
function void git_panel_refresh_cancel(void);
function void git_draw_menu(Application_Links *app, Git_Panel *panel, Face_ID face, Rect_f32 region, f32 cell_w, f32 cell_h, i32 cols, i32 rows);

global char *git_tab_names[GIT_TAB_COUNT] = { (char*)"Branches", (char*)"Remotes", (char*)"Tags", (char*)"Worktrees" };

enum{
    GitJob_Other = 0,
    GitJob_Push,
    GitJob_ForcePush,
};
global Git_Job git_panel_job;
global i32 git_panel_job_kind;

function Git_Branch*
git_branch_list(Git_Panel *panel, i32 *count){
    Git_State *git = &panel->git;
    switch (panel->branch_tab){
        case GitTab_Remote: *count = git->remote_branch_count; return(git->remote_branches);
        case GitTab_Tags: *count = git->tag_count; return(git->tags);
        case GitTab_Worktrees: *count = git->worktree_count; return(git->worktrees);
    }
    *count = git->branch_count;
    return(git->branches);
}

function Git_Panel*
git_panel_from_buffer(Buffer_ID buffer){
    Git_Panel *result = 0;
    if (buffer != 0 && git_panel.in_use && git_panel.buffer == buffer){
        result = &git_panel;
    }
    return(result);
}

function Git_Panel*
git_panel_from_view(Application_Links *app, View_ID view){
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
    return(git_panel_from_buffer(buffer));
}

function void
git_panel_release(Git_Panel *panel){
    git_panel_refresh_cancel();
    git_staging_close(panel);
    git_free(&panel->git);
    if (panel->text_ready){
        linalloc_clear(&panel->text_arena);
    }
    if (panel->sub_ready){
        linalloc_clear(&panel->sub_arena);
    }
    free(panel->dir);
    block_zero_struct(panel);
}

function void
git_buffer_ended(Buffer_ID buffer){
    Git_Panel *panel = git_panel_from_buffer(buffer);
    if (panel != 0){
        git_panel_release(panel);
    }
}

function void
git_say(Git_Panel *panel, char *text){
    i32 n = (i32)Min(cstring_length(text), sizeof(panel->message_data) - 1);
    block_copy(panel->message_data, text, n);
    panel->message_data[n] = 0;
    panel->message = SCu8((u8*)panel->message_data, n);
}

function i32
git_box_count(Git_Panel *panel, i32 box){
    Git_State *git = &panel->git;
    switch (box){
        case 1: return(panel->files_tab ? git->submodule_count : git->file_count);
        case 2: { i32 n = 0; git_branch_list(panel, &n); return(n); }
        case 3: return(panel->in_commit ? panel->sub_count : git->commit_count);
        case 4: return(git->stash_count);
    }
    return(0);
}

function void
git_clamp_cursors(Git_Panel *panel){
    for (i32 box = 0; box < GIT_BOX_COUNT; box += 1){
        i32 count = git_box_count(panel, box);
        panel->cursor[box] = clamp(0, panel->cursor[box], Max(0, count - 1));
    }
}

global i32 git_config_commit_limit = 300;
global b32 git_config_graph = false;

function void
git_read_config(Application_Links *app){
    u64 count = def_get_config_u64(app, vars_save_string_lit("git_panel_commit_count"));
    git_config_commit_limit = (count > 0) ? (i32)Min(count, (u64)5000) : 300;
    String_ID graph_key = vars_save_string_lit("git_panel_graph");
    git_config_graph = vars_is_nil(def_get_config_var(graph_key)) ? true : def_get_config_b32(graph_key);
}

// Reading the repository runs git many times, so it happens on a thread (git_refresh_start) and the
// result is put in the panel by git_panel_refresh_apply: from git_tick when it is done, or at once when
// input comes, so keys always act on what the repository looked like after the last change.
global Git_Refresh *git_panel_refreshing;
global b32 git_panel_refresh_again;

enum{
    GitAfter_OpStopped = 1,
    GitAfter_HeadWorktree = 2,
    GitAfter_Filter = 4,
};
global u32 git_panel_after;
global i32 git_panel_after_filter_box;

// True while the panel has no repository to show yet because the first read is still running.
function b32
git_panel_loading(Git_Panel *panel){
    return(git_panel_refreshing != 0 && !panel->git.is_repo);
}

function void
git_panel_refresh_begin(Git_Panel *panel){
    panel->git.commit_limit = git_config_commit_limit;
    panel->git.graph = git_config_graph;
    panel->git.want_worktrees = (panel->branch_tab == GitTab_Worktrees);
    panel->git.want_submodules = (panel->files_tab != 0);
    git_panel_refreshing = git_refresh_start(&panel->git, panel->dir);
}

function void
git_panel_refresh(Git_Panel *panel){
    if (git_panel_refreshing != 0){
        git_panel_refresh_again = true;
        return;
    }
    if (!panel->git.is_repo && panel->git.error.size == 0){
        panel->git.error = string_u8_litexpr("Reading the repository ...");
        panel->main_dirty = true;
    }
    git_panel_refresh_begin(panel);
}

function void
git_panel_refresh_cancel(void){
    if (git_panel_refreshing != 0){
        git_refresh_abandon(git_panel_refreshing);
        git_panel_refreshing = 0;
    }
    git_panel_refresh_again = false;
    git_panel_after = 0;
}

function void
git_panel_refresh_apply(Git_Panel *panel){
    String_Const_u8 file_path = {};
    char *kept_path = 0;
    if (panel->files_tab == 0 && panel->git.file_count > 0 && panel->cursor[1] < panel->git.file_count){
        file_path = panel->git.files[panel->cursor[1]].path;
        kept_path = strdup((char*)file_path.str);
    }
    char *kept_branch = 0;
    {
        i32 n = 0;
        Git_Branch *list = git_branch_list(panel, &n);
        if (panel->cursor[2] < n){
            kept_branch = strdup((char*)list[panel->cursor[2]].name.str);
        }
    }
    git_refresh_take(git_panel_refreshing, &panel->git);
    git_panel_refreshing = 0;
    git_apply_filters(panel);
    if (kept_path != 0){
        for (i32 i = 0; i < panel->git.file_count; i += 1){
            if (strcmp((char*)panel->git.files[i].path.str, kept_path) == 0){
                panel->cursor[1] = i;
                break;
            }
        }
    }
    if (kept_branch != 0){
        i32 n = 0;
        Git_Branch *list = git_branch_list(panel, &n);
        for (i32 i = 0; i < n; i += 1){
            if (strcmp((char*)list[i].name.str, kept_branch) == 0){
                panel->cursor[2] = i;
                break;
            }
        }
    }
    free(kept_path);
    free(kept_branch);
    git_clamp_cursors(panel);
    panel->main_dirty = true;
    if (panel->staging){
        git_staging_reload(panel);
    }
}

function void git_panel_after_refresh(Git_Panel *panel, u32 after, i32 filter_box);

// Puts a finished refresh in the panel; with wait, first waits for the one running (and any asked for
// while it ran). A refresh asked for while one ran starts again, since what it read may be out of date.
function void
git_panel_refresh_finish(Git_Panel *panel, b32 wait){
    while (git_panel_refreshing != 0 && (wait || git_refresh_done(git_panel_refreshing))){
        if (git_panel_refresh_again){
            git_panel_refresh_again = false;
            git_refresh_abandon(git_panel_refreshing);
            git_panel_refresh_begin(panel);
            continue;
        }
        git_panel_refresh_apply(panel);
        u32 after = git_panel_after;
        git_panel_after = 0;
        git_panel_after_refresh(panel, after, git_panel_after_filter_box);
    }
}

function void
git_log_add(Git_Panel *panel, b32 ok, char *command, char *message){
    if (panel->log_count >= GIT_LOG_MAX){
        for (i32 i = 1; i < GIT_LOG_MAX; i += 1){
            panel->log[i - 1] = panel->log[i];
        }
        panel->log_count = GIT_LOG_MAX - 1;
    }
    Git_Panel::Log_Entry *entry = &panel->log[panel->log_count];
    panel->log_count += 1;
    entry->ok = ok;
    if (!ok && message != 0 && message[0] != 0){
        i32 n = 0;
        while (message[n] != 0 && message[n] != '\n' && n < 200){
            n += 1;
        }
        snprintf(entry->text, sizeof(entry->text), "%s: %.*s", command, n, message);
    }
    else{
        snprintf(entry->text, sizeof(entry->text), "%s", command);
    }
}

function void
git_ask(Git_Panel *panel, i32 kind, const char *text, const char *path){
    panel->confirm_kind = kind;
    snprintf(panel->confirm_text, sizeof(panel->confirm_text), "%s", text);
    snprintf(panel->confirm_path, sizeof(panel->confirm_path), "%s", path);
    panel->confirm_arg[0] = 0;
}

function char*
git_op_name(i32 op){
    switch (op){
        case GitOp_Merge: return((char*)"merge");
        case GitOp_Rebase: return((char*)"rebase");
        case GitOp_CherryPick: return((char*)"cherry-pick");
        case GitOp_Revert: return((char*)"revert");
    }
    return((char*)"");
}

function void
git_after_op(Git_Panel *panel, Git_Result *result){
    git_log_add(panel, result->ok != 0, result->command, result->message);
    if (!result->ok){
        char text[300];
        snprintf(text, sizeof(text), "git failed: %.200s", result->message);
        git_say(panel, text);
    }
    git_panel_refresh(panel);
    if (!result->ok){
        git_panel_after |= GitAfter_OpStopped;
    }
}

function void
git_start_job(Git_Panel *panel, Git_Command *c, i32 kind){
    if (git_panel_job.active){
        git_say(panel, (char*)"Another git command is still running");
        return;
    }
    if (!git_job_start(&git_panel_job, &panel->git, c)){
        git_say(panel, (char*)"Could not start git");
        return;
    }
    git_panel_job_kind = kind;
}

function void
git_job_finished(Git_Panel *panel, Git_Result *result, i32 kind){
    if (kind == GitJob_Push && !result->ok &&
        (strstr(result->message, "rejected") != 0 || strstr(result->message, "non-fast-forward") != 0 ||
         strstr(result->message, "fetch first") != 0)){
        git_log_add(panel, false, result->command, result->message);
        git_panel_refresh(panel);
        git_ask(panel, GitConfirm_ForcePush, "The remote has commits you do not have. Force push (with lease)?",
                (char*)panel->git.head.str);
        return;
    }
    git_after_op(panel, result);
}

function void
git_help_text(Arena *arena, String_Const_u8 *out){
    *out = push_u8_stringf(arena,
        "Keys of the git panel\n"
        "\n"
        "  j k, Down Up      move in the box\n"
        "  Tab, l, Right     next box      Shift+Tab, h, Left  previous box\n"
        "  [ ]               previous and next box (in Branches: the list)\n"
        "  1 2 3 4 5         go to Status, Files, Branches, Commits, Stash\n"
        "  PageDown PageUp   scroll the box on the right\n"
        "  < >, Home End     first and last line\n"
        "  Enter             files: stage by hunk and line     commits: show the files of the commit\n"
        "  /                 filter the box: only the lines with the text show (Escape clears)\n"
        "  x                 a menu of the commands of the box\n"
        "  Escape            leave the files of a commit, or cancel a question\n"
        "\n"
        "Files box\n"
        "  space             stage or unstage the file\n"
        "  a                 stage everything, or unstage everything when all is staged\n"
        "  c                 commit what is staged (Tab: description, Enter: commit)\n"
        "  A                 amend: put what is staged into the last commit\n"
        "  d                 discard the changes of the file (asks first)\n"
        "  i                 add a new file to .gitignore\n"
        "  e                 open the file in the editor\n"
        "  Enter             staging view: j k move, [ ] hunk, a whole hunk, v range, space stage, Tab staged/unstaged\n"
        "\n"
        "Submodules (in the Files box: [ ] changes the list)\n"
        "  space, Enter      go into the submodule (the panel works in it; - goes back up)\n"
        "  u                 initialize and update the submodule\n"
        "\n"
        "Branches box (lists: Branches, Remotes, Tags, Worktrees; [ ] changes it)\n"
        "  space             check out the branch (a remote branch makes a local one)\n"
        "  n                 new branch, started from the selected one\n"
        "  R                 rename the branch\n"
        "  d                 delete the branch or tag (asks first)\n"
        "  M                 merge the selected branch into the current one\n"
        "  r                 rebase the current branch onto the selected one\n"
        "  Worktrees list:   space or Enter goes into it, n adds one, d removes it, D removes it with changes\n"
        "\n"
        "Commits box\n"
        "  space             check out the commit (the head is detached)\n"
        "  n                 new branch from the commit\n"
        "  r                 reword (summary and description)\n"
        "  d                 drop the commit\n"
        "  s, f              squash or fix up the commit into the one before it\n"
        "  e                 edit: stop the rebase at the commit (continue with m)\n"
        "  Ctrl+K, Ctrl+J    move the commit up (newer) or down (older)\n"
        "  F                 commit the staged changes as a fixup of this commit\n"
        "  g                 reset the branch to the commit: soft, mixed or hard\n"
        "  t                 revert the commit\n"
        "  C, V              mark commits, then pick them onto this branch (cherry-pick)\n"
        "\n"
        "Stash box and files box\n"
        "  s (files)         stash all changes, new files too\n"
        "  space, g, d       apply, pop and drop the stash\n"
        "\n"
        "Everywhere\n"
        "  z                 undo the last move of the branch (reflog)\n"
        "  f p P             fetch, pull, push (these run in the background)\n"
        "  m                 continue, abort or skip a merge, rebase, cherry-pick or revert\n"
        "  Ctrl+R, R         read the repository again\n"
        "  ?                 this text\n"
        "  q                 close the panel\n"
        "\n"
        "Alt+G opens the panel, and closes it when it is active.\n"
        "The panel reads the repository again each time you come back to it.\n");
}

function void
git_set_main_text(Git_Panel *panel, String_Const_u8 text){
    if (!panel->text_ready){
        panel->text_arena = make_arena_system(KB(64));
        panel->text_ready = true;
    }
    linalloc_clear(&panel->text_arena);
    Arena *arena = &panel->text_arena;
    i32 line_count = 1;
    for (u64 i = 0; i < text.size; i += 1){
        if (text.str[i] == '\n'){
            line_count += 1;
        }
    }
    panel->main_lines = push_array_zero(arena, String_Const_u8, line_count);
    panel->main_line_count = 0;
    u8 *buffer = push_array(arena, u8, text.size*4 + 16);
    u64 used = 0;
    u64 line_start = 0;
    i32 column = 0;
    for (u64 i = 0; i <= text.size; i += 1){
        if (i == text.size || text.str[i] == '\n'){
            if (i == text.size && used == line_start){
                break;
            }
            panel->main_lines[panel->main_line_count] = SCu8(buffer + line_start, used - line_start);
            panel->main_line_count += 1;
            line_start = used;
            column = 0;
            continue;
        }
        u8 c = text.str[i];
        if (c == '\t'){
            i32 n = 4 - (column % 4);
            for (i32 k = 0; k < n; k += 1){
                buffer[used] = ' ';
                used += 1;
            }
            column += n;
        }
        else if (c == '\r'){
        }
        else if (c < 0x20 || c == 0x7f){
            buffer[used] = '?';
            used += 1;
            column += 1;
        }
        else{
            buffer[used] = c;
            used += 1;
            if ((c & 0xc0) != 0x80){
                column += 1;
            }
        }
    }
    panel->main_scroll = 0;
}

function void
git_update_main(Git_Panel *panel){
    panel->main_dirty = false;
    Git_State *git = &panel->git;
    Arena scratch = make_arena_system(KB(64));
    String_Const_u8 text = {};
    if (panel->show_help){
        git_help_text(&scratch, &text);
    }
    else if (!git->is_repo){
        text = push_u8_stringf(&scratch, "%.*s\n", string_expand(git->error));
    }
    else{
        i32 box = panel->focus;
        i32 index = panel->cursor[box];
        switch (box){
            case 0:
            {
                text = push_u8_stringf(&scratch,
                                       "Repository: %.*s\nBranch: %.*s\n",
                                       string_expand(git->root), string_expand(git->head));
                if (git->upstream.size > 0){
                    text = push_u8_stringf(&scratch, "%.*sUpstream: %.*s\n", string_expand(text), string_expand(git->upstream));
                    if (git->has_ab){
                        text = push_u8_stringf(&scratch, "%.*sAhead %d, behind %d\n", string_expand(text), git->ahead, git->behind);
                    }
                }
                text = push_u8_stringf(&scratch, "%.*s\n%d changed files, %d branches, %d stashes\n",
                                       string_expand(text), git->file_count, git->branch_count, git->stash_count);
                if (git->op != GitOp_None){
                    text = push_u8_stringf(&scratch, "%.*s\nA %s is in progress. Resolve the conflicts (files marked UU),\nstage them, then press m to continue or abort.\n",
                                           string_expand(text), git_op_name(git->op));
                }
                if (git_panel_job.active){
                    text = push_u8_stringf(&scratch, "%.*s\nRunning: %s\n", string_expand(text), git_panel_job.result.command);
                }
            }break;
            case 1:
            {
                if (panel->files_tab != 0){
                    text = (index < git->submodule_count) ? git_text_submodule(&scratch, git, &git->submodules[index])
                                                          : string_u8_litexpr("This repository has no submodules.\n");
                }
                else if (index < git->file_count){
                    text = git_text_file(&scratch, git, &git->files[index]);
                }
                else{
                    text = string_u8_litexpr("Nothing to commit, the work tree is clean.\n");
                }
            }break;
            case 2:
            {
                i32 count = 0;
                Git_Branch *list = git_branch_list(panel, &count);
                if (index < count){
                    text = (panel->branch_tab == GitTab_Worktrees) ? git_text_worktree(&scratch, git, &list[index])
                                                                   : git_text_branch(&scratch, git, &list[index]);
                }
                else if (panel->branch_tab == GitTab_Worktrees){
                    text = string_u8_litexpr("No worktrees.\n");
                }
            }break;
            case 3:
            {
                if (panel->in_commit){
                    if (index < panel->sub_count){
                        Git_Commit commit = {};
                        commit.hash = SCu8((u8*)panel->sub_hash, cstring_length(panel->sub_hash));
                        text = git_text_commit_file(&scratch, git, &commit, &panel->sub_files[index]);
                    }
                }
                else if (index < git->commit_count){
                    text = git_text_commit(&scratch, git, &git->commits[index]);
                }
                else if (git->no_commits){
                    text = string_u8_litexpr("No commits yet.\n");
                }
            }break;
            case 4:
            {
                if (index < git->stash_count){
                    text = git_text_stash(&scratch, git, &git->stashes[index]);
                }
                else{
                    text = string_u8_litexpr("No stashes.\n");
                }
            }break;
        }
    }
    git_set_main_text(panel, text);
    linalloc_clear(&scratch);
}

function void
git_tick(Application_Links *app){
    if (git_panel_refreshing != 0){
        if (git_panel.in_use){
            git_panel_refresh_finish(&git_panel, false);
        }
        if (git_panel_refreshing != 0){
            animate_in_n_milliseconds(app, 15);
        }
    }
    if (git_panel.in_use && git_panel.main_dirty){
        git_update_main(&git_panel);
        animate_in_n_milliseconds(app, 0);
    }
    if (git_panel_job.active){
        Git_Result result;
        if (git_job_poll(&git_panel_job, &result)){
            if (git_panel.in_use){
                git_job_finished(&git_panel, &result, git_panel_job_kind);
            }
            animate_in_n_milliseconds(app, 0);
        }
        else{
            animate_in_n_milliseconds(app, 100);
        }
    }
}

function void
git_layout(Git_Panel *panel, i32 cols, i32 rows, Git_Cells *boxes){
    for (i32 b = 0; b <= GIT_BOX_LOG; b += 1){
        boxes[b] = {0, 0, 0, 0};
    }
    i32 body = Max(1, rows - 1);
    i32 focus = panel->focus;
    if (cols < 80){
        i32 top = Max(3, body*55/100);
        top = Min(top, body);
        boxes[focus] = {0, 0, cols, top};
        boxes[GIT_BOX_MAIN] = {0, top, cols, body};
        return;
    }
    i32 left = clamp(28, cols/3, 64);
    left = Min(left, cols - 20);
    boxes[GIT_BOX_MAIN] = {left, 0, cols, body};
    if (body >= 18){
        i32 log_rows = clamp(4, body/5, 8);
        boxes[GIT_BOX_LOG] = {left, body - log_rows, cols, body};
        boxes[GIT_BOX_MAIN].y1 = body - log_rows;
    }
    i32 y = 0;
    // The command deck's box frames need a row under the status line, or the text sits on the bottom border.
    i32 status_rows = (command_deck_chrome() && body >= 18) ? 3 : 2;
    boxes[0] = {0, 0, left, Min(status_rows, body)};
    y = boxes[0].y1;
    i32 avail = body - y;
    i32 heights[GIT_BOX_COUNT] = {};
    i32 weights = 4 + ((focus >= 1) ? 1 : 0);
    b32 enough = (avail >= 3*weights);
    for (i32 b = 1; b < GIT_BOX_COUNT; b += 1){
        if (enough){
            heights[b] = avail*((b == focus) ? 2 : 1)/weights;
        }
        else{
            heights[b] = (b == focus) ? Max(1, avail - 3) : 1;
        }
    }
    if (focus == 0 && !enough){
        for (i32 b = 1; b < GIT_BOX_COUNT; b += 1){
            heights[b] = Max(1, avail/4);
        }
    }
    i32 sum = 0;
    for (i32 b = 1; b < GIT_BOX_COUNT; b += 1){
        sum += heights[b];
    }
    heights[GIT_BOX_COUNT - 1] += Max(0, avail - sum);
    for (i32 b = 1; b < GIT_BOX_COUNT; b += 1){
        boxes[b] = {0, y, left, Min(body, y + heights[b])};
        y = boxes[b].y1;
    }
}

function ARGB_Color
git_color_staged(void){ return(fcolor_resolve(fcolor_id(defcolor_comment_pop, 0))); }
function ARGB_Color
git_color_unstaged(void){ return(fcolor_resolve(fcolor_id(defcolor_comment_pop, 1))); }
function ARGB_Color
git_color_text(void){ return(fcolor_resolve(fcolor_id(defcolor_text_default))); }
function ARGB_Color
git_color_dim(void){ return(fcolor_resolve(fcolor_id(defcolor_ghost_character))); }
function ARGB_Color
git_color_hash(void){ return(fcolor_resolve(fcolor_id(defcolor_keyword))); }
function ARGB_Color
git_color_title(void){ return(fcolor_resolve(fcolor_id(defcolor_pop1))); }
function ARGB_Color
git_color_header(void){ return(fcolor_resolve(fcolor_id(defcolor_preproc))); }

// While set, every git_draw_text draws in this colour: the command deck draws the chosen row's text in the ground
// colour on its green fill.
global ARGB_Color git_ink_override;

// The command deck's diff colours: headers orange, hunk lines blue, added green, removed red, context dim green.
function ARGB_Color
git_deck_diff_color(String_Const_u8 line, b32 header, b32 in_diff, ARGB_Color fallback){
    ARGB_Color color = fallback;
    if (line.size == 0){
        return(color);
    }
    u8 c = line.str[0];
    if (header || git_starts_with(line, "diff ") || git_starts_with(line, "index ") || git_starts_with(line, "+++") ||
        git_starts_with(line, "---") || git_starts_with(line, "new file") || git_starts_with(line, "deleted file") ||
        git_starts_with(line, "similarity") || git_starts_with(line, "rename ")){
        color = fcolor_resolve(fcolor_id(defcolor_pop2));
    }
    else if (c == '@' && git_starts_with(line, "@@")){
        color = fcolor_resolve(fcolor_id(defcolor_text_cycle, 2));
    }
    else if (c == '+'){
        color = fcolor_resolve(fcolor_id(defcolor_text_default));
    }
    else if (c == '-'){
        color = fcolor_resolve(fcolor_id(defcolor_special_character));
    }
    else if (in_diff && c == ' '){
        color = fcolor_resolve(fcolor_id(defcolor_comment));
    }
    return(color);
}

// A faint green band behind an added line.
function void
git_deck_diff_band(Application_Links *app, String_Const_u8 line, Rect_f32 row){
    if (line.size > 0 && line.str[0] == '+' && !git_starts_with(line, "+++")){
        draw_rectangle(app, row, 0.f, argb_with_alpha(fcolor_resolve(fcolor_id(defcolor_text_default)), 0.07f));
    }
}

function i32
git_draw_text(Application_Links *app, Face_ID face, f32 x, f32 y, f32 cell_w, i32 max_cols,
              String_Const_u8 text, ARGB_Color color){
    if (max_cols <= 0 || text.size == 0){
        return(0);
    }
    if (git_ink_override != 0){
        color = git_ink_override;
    }
    i32 cols = 0;
    u64 end = 0;
    while (end < text.size && cols < max_cols){
        end += 1;
        while (end < text.size && (text.str[end] & 0xc0) == 0x80){
            end += 1;
        }
        cols += 1;
    }
    draw_string_oriented(app, face, color, SCu8(text.str, end), V2f32(x, y), 0, V2f32(1.f, 0.f));
    (void)cell_w;
    return(cols);
}

function Rect_f32
git_cells_rect(Rect_f32 region, f32 cell_w, f32 cell_h, Git_Cells c){
    return(Rf32(region.x0 + c.x0*cell_w, region.y0 + c.y0*cell_h, region.x0 + c.x1*cell_w, region.y0 + c.y1*cell_h));
}

function void
git_draw_frame(Application_Links *app, Rect_f32 frame, ARGB_Color color){
    f32 w = theme_style_f32(style_frame_width, 1, 4);
    draw_rectangle(app, Rf32(frame.x0, frame.y0, frame.x1, frame.y0 + w), 0.f, color);
    draw_rectangle(app, Rf32(frame.x0, frame.y1 - w, frame.x1, frame.y1), 0.f, color);
    draw_rectangle(app, Rf32(frame.x0, frame.y0, frame.x0 + w, frame.y1), 0.f, color);
    draw_rectangle(app, Rf32(frame.x1 - w, frame.y0, frame.x1, frame.y1), 0.f, color);
}

function void
git_draw_row_background(Application_Links *app, Rect_f32 rect, b32 focused_box){
    b32 workspace = workspace_chrome_enabled();
    FColor color = fcolor_id(focused_box ? defcolor_list_item_active : defcolor_list_item_hover, workspace ? 1 : 0);
    draw_rectangle_fcolor(app, rect, workspace ? 2.f : 0.f, color);
}

struct Git_Piece{
    String_Const_u8 text;
    ARGB_Color color;
};

function void
git_draw_pieces(Application_Links *app, Face_ID face, f32 x, f32 y, f32 cell_w, i32 max_cols,
                Git_Piece *pieces, i32 count){
    i32 used = 0;
    for (i32 i = 0; i < count && used < max_cols; i += 1){
        used += git_draw_text(app, face, x + used*cell_w, y, cell_w, max_cols - used, pieces[i].text, pieces[i].color);
    }
}

function void
git_draw_file_row(Application_Links *app, Face_ID face, Git_File *file, b32 in_commit,
                  f32 x, f32 y, f32 cell_w, i32 cols){
    Scratch_Block scratch(app);
    ARGB_Color text = git_color_text();
    ARGB_Color x_color = (file->x != '.' && file->kind == GitFile_Tracked) ? git_color_staged() : git_color_unstaged();
    ARGB_Color y_color = git_color_unstaged();
    if (file->kind == GitFile_Conflict){
        x_color = git_color_hash();
        y_color = git_color_hash();
    }
    if (in_commit){
        x_color = (file->x == 'A') ? git_color_staged() : (file->x == 'D') ? git_color_unstaged() : git_color_hash();
    }
    u8 xy[3] = { (u8)((file->x == '.') ? ' ' : file->x), (u8)((file->y == '.') ? ' ' : file->y), ' ' };
    String_Const_u8 path = file->path;
    if (file->orig.size > 0){
        path = push_u8_stringf(scratch, "%.*s -> %.*s", string_expand(file->orig), string_expand(file->path));
    }
    ARGB_Color path_color = text;
    if (!in_commit){
        path_color = (file->kind == GitFile_Untracked) ? y_color : (git_file_has_unstaged(file) ? text : x_color);
    }
    Git_Piece pieces[3] = {
        {SCu8(xy, 1), x_color},
        {SCu8(xy + 1, 2), y_color},
        {path, path_color},
    };
    git_draw_pieces(app, face, x, y, cell_w, cols, pieces, 3);
}

function b32
git_is_copied(Git_Panel *panel, Git_Commit *commit){
    for (i32 i = 0; i < panel->copied_count; i += 1){
        if (strncmp(panel->copied[i], (char*)commit->hash.str, 40) == 0){
            return(true);
        }
    }
    return(false);
}

function void
git_draw_box_row(Application_Links *app, Git_Panel *panel, Face_ID face, i32 box, i32 index,
                 f32 x, f32 y, f32 cell_w, i32 cols){
    Git_State *git = &panel->git;
    Scratch_Block scratch(app);
    ARGB_Color text = git_color_text();
    ARGB_Color dim = git_color_dim();
    switch (box){
        case 0:
        {
            String_Const_u8 repo = string_front_of_path(git->root);
            String_Const_u8 head = git->head;
            Git_Piece pieces[5];
            i32 n = 0;
            pieces[n++] = {repo, text};
            pieces[n++] = {string_u8_litexpr(" -> "), dim};
            pieces[n++] = {head, git_color_staged()};
            if (git->has_ab && (git->ahead > 0 || git->behind > 0)){
                pieces[n++] = {push_u8_stringf(scratch, " (ahead %d, behind %d)", git->ahead, git->behind), git_color_hash()};
            }
            pieces[n++] = {push_u8_stringf(scratch, "%s%s", (git->op != GitOp_None) ? "  IN PROGRESS: " : "", git_op_name(git->op)), git_color_unstaged()};
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
        }break;
        case 1:
        {
            if (panel->files_tab != 0){
                Git_Branch *module = &git->submodules[index];
                Git_Piece pieces[4];
                i32 n = 0;
                pieces[n++] = {module->name, text};
                pieces[n++] = {push_u8_stringf(scratch, " %.*s", string_expand(module->oid)), git_color_hash()};
                if (module->subject.size > 0){
                    pieces[n++] = {push_u8_stringf(scratch, " %.*s", string_expand(module->subject)), dim};
                }
                if (module->track.size > 0){
                    pieces[n++] = {push_u8_stringf(scratch, "  %.*s", string_expand(module->track)), git_color_unstaged()};
                }
                git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
                break;
            }
            git_draw_file_row(app, face, &git->files[index], false, x, y, cell_w, cols);
        }break;
        case 2:
        {
            i32 count = 0;
            Git_Branch *list = git_branch_list(panel, &count);
            Git_Branch *branch = &list[index];
            Git_Piece pieces[3];
            i32 n = 0;
            String_Const_u8 shown = (panel->branch_tab == GitTab_Worktrees) ? string_front_of_path(branch->name) : branch->name;
            pieces[n++] = {shown, branch->is_head ? git_color_staged() : text};
            if (panel->branch_tab == GitTab_Local && branch->track.size > 0){
                pieces[n++] = {push_u8_stringf(scratch, " (%.*s)", string_expand(branch->track)), git_color_hash()};
            }
            else if ((panel->branch_tab == GitTab_Tags || panel->branch_tab == GitTab_Worktrees) && branch->subject.size > 0){
                pieces[n++] = {push_u8_stringf(scratch, "  %.*s", string_expand(branch->subject)), dim};
                if (branch->track.size > 0){
                    pieces[n++] = {push_u8_stringf(scratch, " (%.*s)", string_expand(branch->track)), git_color_unstaged()};
                }
            }
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
        }break;
        case 3:
        {
            if (panel->in_commit){
                git_draw_file_row(app, face, &panel->sub_files[index], true, x, y, cell_w, cols);
                break;
            }
            Git_Commit *commit = &git->commits[index];
            Git_Piece pieces[5];
            i32 n = 0;
            if (commit->graph.size > 0){
                pieces[n++] = {commit->graph, git_color_title()};
            }
            pieces[n++] = {commit->short_hash, git_is_copied(panel, commit) ? git_color_title() : (commit->parent_count > 1) ? git_color_unstaged() : git_color_hash()};
            pieces[n++] = {string_u8_litexpr(" "), text};
            if (commit->refs.size > 0){
                pieces[n++] = {push_u8_stringf(scratch, "(%.*s) ", string_expand(commit->refs)), git_color_staged()};
            }
            pieces[n++] = {commit->subject, text};
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
        }break;
        case 4:
        {
            Git_Stash *stash = &git->stashes[index];
            Git_Piece pieces[3] = {
                {stash->name, git_color_hash()},
                {string_u8_litexpr(": "), dim},
                {stash->message, text},
            };
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, 3);
        }break;
    }
}

// The command deck box title: the number and name as a thin tag on the top border (filled while the box has the
// focus), and the position and filter as a label on the right of the border.
function void
git_deck_draw_title(Application_Links *app, Git_Panel *panel, Face_ID code_face, Rect_f32 rect, f32 border_y,
                    f32 cell_w, i32 box, b32 focused){
    Scratch_Block scratch(app);
    Face_ID face = ui_face(code_face);
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color ground = fcolor_resolve(fcolor_id(defcolor_back));
    String_Const_u8 name = {};
    String_Const_u8 count = {};
    if (box == GIT_BOX_MAIN){
        if (panel->staging){
            name = string_u8_litexpr("STAGE LINES");
            count = push_u8_stringf(scratch, "%s \xC2\xB7 %s", panel->sdiff.staged ? "STAGED" : "UNSTAGED", panel->s_path);
        }
        else if (panel->show_help){
            name = string_u8_litexpr("KEYS");
        }
        else{
            local_const char *main_names[] = {"STATUS", "DIFF", "LOG", "COMMIT", "STASH"};
            name = SCu8(main_names[clamp(0, panel->focus, 4)]);
        }
    }
    else if (box == GIT_BOX_LOG){
        name = string_u8_litexpr("COMMAND LOG");
    }
    else{
        char *box_name = (box == 3 && panel->in_commit) ? (char*)"Commit files" : git_box_names[box];
        if (box == 2){
            box_name = git_tab_names[panel->branch_tab];
        }
        else if (box == 1 && panel->files_tab != 0){
            box_name = (char*)"Submodules";
        }
        name = string_mod_upper(push_u8_stringf(scratch, "%d \xC2\xB7 %s", box + 1, box_name));
        i32 n = git_box_count(panel, box);
        if (box >= 1 && n > 0){
            // Two spaces: one of the interface face is too thin to part the words.
            count = push_u8_stringf(scratch, "%d  OF  %d", panel->cursor[box] + 1, n);
        }
        if (panel->filter[box][0] != 0 && !(box == 3 && panel->in_commit)){
            count = push_u8_stringf(scratch, "/%s  %.*s", panel->filter[box], string_expand(count));
        }
    }

    // The tag is as tall as the title row, so it covers no row of the box: a thin frame around the name.
    f32 h = get_face_metrics(app, face).line_height;
    f32 cell_h = (border_y - rect.y0)*2.f;
    f32 pad = 4.f;
    Rect_f32 tag = Rf32(rect.x0 + cell_w, rect.y0, rect.x0 + cell_w + get_string_advance(app, face, name) + pad*2.f + 2.f,
                        rect.y0 + cell_h);
    f32 ty = f32_round32(rect.y0 + (cell_h - h)*0.5f);
    if (focused){
        draw_rectangle(app, tag, 2.f, amber);
    }
    else{
        draw_deck_frame(app, tag, 2.f, 1.f, amber, ground);
    }
    draw_string_oriented(app, face, focused ? ground : amber, name, V2f32(tag.x0 + 1.f + pad, ty), 0, V2f32(1.f, 0.f));
    if (count.size > 0){
        f32 w = get_string_advance(app, face, count);
        f32 x = rect.x1 - cell_w*2.f - w;
        if (x > tag.x1 + cell_w){
            draw_rectangle(app, Rf32(x - 4.f, ty, x + w + 4.f, ty + h), 0.f, ground);
            draw_string_oriented(app, face, focused ? amber : argb_with_alpha(amber, 0.7f), count, V2f32(x, ty), 0,
                                 V2f32(1.f, 0.f));
        }
    }
}

function void
git_draw_box(Application_Links *app, Git_Panel *panel, Face_ID face, Face_Metrics metrics,
             Rect_f32 region, i32 box, b32 focused){
    f32 cell_w = metrics.space_advance;
    f32 cell_h = metrics.line_height;
    Git_Cells cells = panel->boxes[box];
    if (cells.x1 <= cells.x0 || cells.y1 <= cells.y0){
        return;
    }
    Rect_f32 rect = git_cells_rect(region, cell_w, cell_h, cells);
    i32 cols = cells.x1 - cells.x0;
    i32 rows = cells.y1 - cells.y0;
    ARGB_Color line_color = fcolor_resolve(fcolor_id(focused ? defcolor_margin_active : defcolor_margin_hover));
    if (focused){
        line_color = fcolor_resolve(fcolor_id(defcolor_pop1));
    }
    Rect_f32 clip_prev = draw_set_clip(app, rect);

    // The command deck: 1px amber frames at 30% (the focused box 2px at full amber), the box's name as a tag on the
    // top border and its counts as a label on the right of the border. The selection is filled green.
    b32 deck = command_deck_chrome();
    b32 workspace = workspace_chrome_enabled() && !deck;
    ARGB_Color ground = fcolor_resolve(fcolor_id(defcolor_back));
    ARGB_Color green = fcolor_resolve(fcolor_id(defcolor_text_default));
    Rect_f32 frame = Rf32(rect.x0 + 1.f, rect.y0 + cell_h*0.5f, rect.x1 - 1.f, rect.y1 - 1.f);
    if (deck){
        if (rows > 1){
            ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
            draw_deck_frame(app, frame, 2.f, focused ? 2.f : 1.f, focused ? amber : argb_with_alpha(amber, 0.3f), ground);
        }
    }
    else if (workspace){
        Rect_f32 header = Rf32(rect.x0 + 1.f, rect.y0 + 1.f, rect.x1 - 1.f, rect.y0 + cell_h);
        draw_rectangle_fcolor(app, header, 2.f, fcolor_id(defcolor_bar));
        draw_rectangle_fcolor(app, Rf32(header.x0, header.y1 - 1.f, header.x1, header.y1), 0.f,
                              fcolor_id(focused ? defcolor_pop1 : defcolor_margin));
    }
    else if (rows > 1){
        git_draw_frame(app, frame, line_color);
    }
    Scratch_Block scratch(app);
    String_Const_u8 title;
    if (box == GIT_BOX_MAIN){
        title = panel->show_help ? string_u8_litexpr("Help") : string_u8_litexpr("Main");
        if (panel->staging){
            title = push_u8_stringf(scratch, "Stage lines: %s (%s)", panel->s_path, panel->sdiff.staged ? "staged, space unstages" : "unstaged, space stages");
        }
        else if (!panel->show_help){
            switch (panel->focus){
                case 0: title = string_u8_litexpr("Status"); break;
                case 1: title = string_u8_litexpr("Diff"); break;
                case 2: title = string_u8_litexpr("Log"); break;
                case 3: title = string_u8_litexpr("Commit"); break;
                case 4: title = string_u8_litexpr("Stash"); break;
            }
        }
    }
    else if (box == GIT_BOX_LOG){
        title = string_u8_litexpr("Command log");
    }
    else{
        i32 count = git_box_count(panel, box);
        if (box >= 1 && count > 0){
            char *name = (box == 3 && panel->in_commit) ? (char*)"Commit files" : git_box_names[box];
            if (box == 2){
                name = git_tab_names[panel->branch_tab];
            }
            else if (box == 1 && panel->files_tab != 0){
                name = (char*)"Submodules";
            }
            title = push_u8_stringf(scratch, "[%d]-%s %d of %d", box + 1, name, panel->cursor[box] + 1, count);
        }
        else{
            title = push_u8_stringf(scratch, "[%d]-%s", box + 1, (box == 2) ? git_tab_names[panel->branch_tab] : (box == 1 && panel->files_tab != 0) ? (char*)"Submodules" : git_box_names[box]);
        }
        if (panel->filter[box][0] != 0 && !(box == 3 && panel->in_commit)){
            title = push_u8_stringf(scratch, "%.*s  /%s", string_expand(title), panel->filter[box]);
        }

    }
    if (deck){
        git_deck_draw_title(app, panel, face, rect, frame.y0, cell_w, box, focused);
    }
    else{
        String_Const_u8 label = push_u8_stringf(scratch, " %.*s ", string_expand(title));
        i32 label_cols = (i32)label.size;
        label_cols = Min(label_cols, cols - 2);
        Rect_f32 label_rect = Rf32(rect.x0 + cell_w, rect.y0, rect.x0 + cell_w*(1 + label_cols), rect.y0 + cell_h);
        if (!workspace){
            draw_rectangle_fcolor(app, label_rect, 0.f, fcolor_id(defcolor_back));
        }
        git_draw_text(app, face, label_rect.x0, rect.y0, cell_w, label_cols, label,
                      focused ? git_color_title() : workspace ? finalize_color(defcolor_base, 0) : git_color_dim());
    }

    i32 content_rows = rows - 1;
    if (content_rows <= 0){
        draw_set_clip(app, clip_prev);
        return;
    }
    f32 x = rect.x0 + cell_w*0.5f;
    f32 y0 = rect.y0 + cell_h;
    i32 text_cols = Max(0, cols - 1);
    Rect_f32 content = Rf32(rect.x0 + 2.f, y0, rect.x1 - 2.f, rect.y1);
    draw_set_clip(app, content);

    if (box == GIT_BOX_MAIN && panel->staging){
        Git_Diff *diff = &panel->sdiff;
        panel->s_page_rows = content_rows;
        git_staging_select(panel);
        if (panel->s_cursor < panel->s_scroll){
            panel->s_scroll = panel->s_cursor;
        }
        if (panel->s_cursor >= panel->s_scroll + content_rows){
            panel->s_scroll = panel->s_cursor - content_rows + 1;
        }
        panel->s_scroll = clamp(0, panel->s_scroll, Max(0, diff->line_count - 1));
        i32 cursor_hunk = git_diff_hunk_of(diff, panel->s_cursor);
        for (i32 r = 0; r < content_rows; r += 1){
            i32 i = panel->s_scroll + r;
            if (i >= diff->line_count){
                break;
            }
            f32 y = y0 + r*cell_h;
            Rect_f32 row = Rf32(rect.x0 + 2.f, y, rect.x1 - 2.f, y + cell_h);
            String_Const_u8 line = diff->lines[i];
            if (deck && i == panel->s_cursor){
                draw_rectangle(app, row, 0.f, green);
                git_ink_override = ground;
            }
            else if (deck){
                git_deck_diff_band(app, line, row);
            }
            if (i == panel->s_cursor){
                if (!deck){
                    git_draw_row_background(app, row, true);
                }
                if (workspace){
                    draw_selection_chevron(app, V2f32(x + cell_w*0.5f, y + cell_h*0.5f), fcolor_id(defcolor_pop1));
                }
            }
            else if (panel->s_sel != 0 && panel->s_sel[i]){
                git_draw_row_background(app, row, false);
            }
            else if (panel->s_hunk_mode && cursor_hunk >= 0 && git_diff_hunk_of(diff, i) == cursor_hunk){
                git_draw_row_background(app, row, false);
            }
            ARGB_Color color = git_color_text();
            if (deck){
                color = git_deck_diff_color(line, i < diff->header_count, true, color);
            }
            else if (line.size > 0){
                u8 ch = line.str[0];
                if (ch == '+' && !git_starts_with(line, "+++")){ color = git_color_staged(); }
                else if (ch == '-' && !git_starts_with(line, "---")){ color = git_color_unstaged(); }
                else if (ch == '@'){ color = git_color_title(); }
                else if (i < diff->header_count){ color = git_color_header(); }
            }
            i32 gutter = workspace ? 1 : 0;
            git_draw_text(app, face, x + gutter*cell_w, y, cell_w, text_cols - gutter, line, color);
            git_ink_override = 0;
        }
        draw_set_clip(app, clip_prev);
        return;
    }

    if (box == GIT_BOX_MAIN){
        panel->main_page_rows = content_rows;
        i32 max_scroll = Max(0, panel->main_line_count - 1);
        panel->main_scroll = clamp(0, panel->main_scroll, max_scroll);
        ARGB_Color added = git_color_staged();
        ARGB_Color removed = git_color_unstaged();
        for (i32 r = 0; r < content_rows; r += 1){
            i32 line_index = panel->main_scroll + r;
            if (line_index >= panel->main_line_count){
                break;
            }
            String_Const_u8 line = panel->main_lines[line_index];
            ARGB_Color color = git_color_text();
            if (line.size > 0){
                u8 c = line.str[0];
                if (c == '+' && !git_starts_with(line, "+++")){
                    color = added;
                }
                else if (c == '-' && !git_starts_with(line, "---")){
                    color = removed;
                }
                else if (c == '@' && git_starts_with(line, "@@")){
                    color = git_color_title();
                }
                else if (git_starts_with(line, "diff ") || git_starts_with(line, "index ") ||
                         git_starts_with(line, "+++") || git_starts_with(line, "---") ||
                         git_starts_with(line, "new file") || git_starts_with(line, "deleted file") ||
                         git_starts_with(line, "similarity") || git_starts_with(line, "rename ") ||
                         git_starts_with(line, "Staged changes:")){
                    color = git_color_header();
                }
                else if (git_starts_with(line, "commit ")){
                    color = git_color_hash();
                }
            }
            if (deck && !git_starts_with(line, "Staged changes:") && !git_starts_with(line, "commit ")){
                color = git_deck_diff_color(line, false, panel->focus == 1 && !panel->show_help, git_color_text());
                git_deck_diff_band(app, line, Rf32(rect.x0 + 2.f, y0 + r*cell_h, rect.x1 - 2.f, y0 + (r + 1)*cell_h));
            }
            git_draw_text(app, face, x, y0 + r*cell_h, cell_w, text_cols, line, color);
        }
        draw_set_clip(app, clip_prev);
        return;
    }

    if (box == GIT_BOX_LOG){
        i32 first = Max(0, panel->log_count - content_rows);
        for (i32 i = first; i < panel->log_count; i += 1){
            Git_Panel::Log_Entry *entry = &panel->log[i];
            String_Const_u8 line = SCu8((u8*)entry->text, cstring_length(entry->text));
            ARGB_Color ok_color = deck ? fcolor_resolve(fcolor_id(defcolor_comment)) : git_color_text();
            git_draw_text(app, face, x, y0 + (i - first)*cell_h, cell_w, text_cols, line,
                          entry->ok ? ok_color : git_color_unstaged());
        }
        draw_set_clip(app, clip_prev);
        return;
    }

    panel->page_rows[box] = content_rows;
    i32 count = (box == 0) ? 1 : git_box_count(panel, box);
    if (box == 0){
        if (panel->git.is_repo){
            git_draw_box_row(app, panel, face, 0, 0, x, y0, cell_w, text_cols);
        }
        else if (git_panel_loading(panel)){
            git_draw_text(app, face, x, y0, cell_w, text_cols, string_u8_litexpr("reading ..."), git_color_dim());
        }
        else{
            git_draw_text(app, face, x, y0, cell_w, text_cols, string_u8_litexpr("not a repository"), git_color_unstaged());
        }
        draw_set_clip(app, clip_prev);
        return;
    }
    i32 cursor = clamp(0, panel->cursor[box], Max(0, count - 1));
    i32 scroll = panel->scroll[box];
    if (cursor < scroll){
        scroll = cursor;
    }
    if (cursor >= scroll + content_rows){
        scroll = cursor - content_rows + 1;
    }
    scroll = clamp(0, scroll, Max(0, count - content_rows));
    panel->scroll[box] = scroll;
    i32 gutter = workspace ? 1 : 0;
    for (i32 r = 0; r < content_rows; r += 1){
        i32 index = scroll + r;
        if (index >= count){
            break;
        }
        f32 y = y0 + r*cell_h;
        if (deck){
            Rect_f32 row = Rf32(rect.x0 + 3.f, y, rect.x1 - 3.f, y + cell_h);
            if (index == cursor && focused){
                draw_rectangle(app, row, 0.f, green);
                git_ink_override = ground;
            }
            else if (index == cursor){
                draw_rectangle_fcolor(app, row, 0.f, fcolor_id(defcolor_list_item_hover));
            }
            if (r > 0 && index != cursor && index - 1 != cursor){
                draw_rectangle(app, Rf32(row.x0, y, row.x1, y + 1.f), 0.f,
                               argb_with_alpha(fcolor_resolve(fcolor_id(defcolor_special_character)), 0.25f));
            }
        }
        else if (index == cursor){
            git_draw_row_background(app, Rf32(rect.x0 + 2.f, y, rect.x1 - 2.f, y + cell_h), focused);
            if (workspace){
                draw_selection_chevron(app, V2f32(x + cell_w*0.5f, y + cell_h*0.5f),
                                       fcolor_id(focused ? defcolor_pop1 : defcolor_base));
            }
        }
        git_draw_box_row(app, panel, face, box, index, x + gutter*cell_w, y, cell_w, text_cols - gutter);
        git_ink_override = 0;
    }
    draw_set_clip(app, clip_prev);
}

function i32
git_utf8_count(char *text, i32 bytes){
    i32 n = 0;
    for (i32 i = 0; i < bytes; i += 1){
        if ((((u8)text[i]) & 0xc0) != 0x80){
            n += 1;
        }
    }
    return(n);
}

function i32
git_utf8_offset(char *text, i32 len, i32 start, i32 col){
    i32 i = start;
    while (col > 0 && i < len && text[i] != '\n'){
        i += 1;
        while (i < len && (((u8)text[i]) & 0xc0) == 0x80){
            i += 1;
        }
        col -= 1;
    }
    return(i);
}

function void
git_draw_field(Application_Links *app, Face_ID face, Rect_f32 region, f32 cell_w, f32 cell_h,
               i32 cx, i32 cy, i32 w, i32 rows, char *text, i32 len, i32 cursor, b32 active){
    i32 cursor_line = 0;
    i32 line_start = 0;
    for (i32 i = 0; i < cursor && i < len; i += 1){
        if (text[i] == '\n'){
            cursor_line += 1;
            line_start = i + 1;
        }
    }
    i32 cursor_col = git_utf8_count(text + line_start, cursor - line_start);
    i32 first_line = Max(0, cursor_line - rows + 1);
    i32 first_col = Max(0, cursor_col - (w - 1));
    i32 line = 0;
    i32 start = 0;
    for (i32 i = 0; i <= len; i += 1){
        if (i == len || text[i] == '\n'){
            if (line >= first_line && line < first_line + rows){
                i32 begin = git_utf8_offset(text, i, start, first_col);
                String_Const_u8 shown = SCu8((u8*)text + begin, (u64)(i - begin));
                f32 x = region.x0 + cx*cell_w;
                f32 y = region.y0 + (cy + (line - first_line))*cell_h;
                git_draw_text(app, face, x, y, cell_w, w, shown, git_color_text());
            }
            line += 1;
            start = i + 1;
        }
    }
    if (active && cursor_line >= first_line && cursor_line < first_line + rows){
        f32 x = region.x0 + (cx + cursor_col - first_col)*cell_w;
        f32 y = region.y0 + (cy + cursor_line - first_line)*cell_h;
        draw_rectangle(app, Rf32(x, y, x + cell_w, y + cell_h), 0.f, fcolor_resolve(fcolor_id(defcolor_cursor, 0)));
        if (cursor < len && text[cursor] != '\n'){
            i32 end = cursor + 1;
            while (end < len && (((u8)text[end]) & 0xc0) == 0x80){
                end += 1;
            }
            draw_string_oriented(app, face, fcolor_resolve(fcolor_id(defcolor_at_cursor)),
                                 SCu8((u8*)text + cursor, (u64)(end - cursor)), V2f32(x, y), 0, V2f32(1.f, 0.f));
        }
    }
}

function Git_Cells
git_draw_modal_frame(Application_Links *app, Face_ID face, Rect_f32 region, f32 cell_w, f32 cell_h,
                     i32 cols, i32 rows, i32 w, i32 h, char *title){
    w = Min(w, cols - 2);
    h = Min(h, rows - 1);
    Git_Cells c = {};
    c.x0 = (cols - w)/2;
    c.y0 = Max(0, (rows - 1 - h)/2);
    c.x1 = c.x0 + w;
    c.y1 = c.y0 + h;
    Rect_f32 rect = git_cells_rect(region, cell_w, cell_h, c);
    draw_rectangle(app, rect, 0.f, fcolor_resolve(fcolor_id(defcolor_back)));
    ARGB_Color line = fcolor_resolve(fcolor_id(defcolor_pop1));
    Rect_f32 frame = Rf32(rect.x0 + 1.f, rect.y0 + cell_h*0.5f, rect.x1 - 1.f, rect.y1 - 1.f);
    git_draw_frame(app, frame, line);
    Scratch_Block scratch(app);
    String_Const_u8 label = push_u8_stringf(scratch, " %s ", title);
    i32 label_cols = Min((i32)label.size, w - 2);
    draw_rectangle(app, Rf32(rect.x0 + cell_w, rect.y0, rect.x0 + cell_w*(1 + label_cols), rect.y0 + cell_h), 0.f,
                   fcolor_resolve(fcolor_id(defcolor_back)));
    git_draw_text(app, face, rect.x0 + cell_w, rect.y0, cell_w, label_cols, label, git_color_title());
    return(c);
}

function void
git_draw_modals(Application_Links *app, Git_Panel *panel, Face_ID face, Rect_f32 region,
                f32 cell_w, f32 cell_h, i32 cols, i32 rows){
    if (panel->menu_open){
        git_draw_menu(app, panel, face, region, cell_w, cell_h, cols, rows);
    }
    else if (panel->prompt_kind != GitPrompt_None){
        b32 two = (panel->prompt_fields == 2);
        i32 h = two ? 10 : 5;
        Git_Cells c = git_draw_modal_frame(app, face, region, cell_w, cell_h, cols, rows, 64, h, panel->prompt_title);
        i32 w = c.x1 - c.x0 - 2;
        i32 y = c.y0 + 1;
        Rect_f32 clip = draw_set_clip(app, git_cells_rect(region, cell_w, cell_h, c));
        git_draw_field(app, face, region, cell_w, cell_h, c.x0 + 1, y, w, 1,
                       panel->prompt_text[0], panel->prompt_len[0], panel->prompt_cursor[0], panel->prompt_field == 0);
        y += 1;
        if (two){
            git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + y*cell_h, cell_w, w,
                          string_u8_litexpr("Description"), git_color_dim());
            y += 1;
            i32 desc_rows = Max(1, (c.y1 - 2) - y);
            git_draw_field(app, face, region, cell_w, cell_h, c.x0 + 1, y, w, desc_rows,
                           panel->prompt_text[1], panel->prompt_len[1], panel->prompt_cursor[1], panel->prompt_field == 1);
        }
        char *hint = two ? (char*)"Enter: commit  Tab: switch  Ctrl+Enter: commit  Esc: cancel"
                         : (char*)"Enter: ok  Esc: cancel";
        git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + (c.y1 - 1)*cell_h, cell_w, w,
                      SCu8((u8*)hint, cstring_length(hint)), git_color_dim());
        draw_set_clip(app, clip);
    }
    else if (panel->confirm_kind != GitConfirm_None){
        Git_Cells c = git_draw_modal_frame(app, face, region, cell_w, cell_h, cols, rows, 64, 6, (char*)"Confirm");
        i32 w = c.x1 - c.x0 - 2;
        Rect_f32 clip = draw_set_clip(app, git_cells_rect(region, cell_w, cell_h, c));
        git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + (c.y0 + 1)*cell_h, cell_w, w,
                      SCu8((u8*)panel->confirm_text, cstring_length(panel->confirm_text)), git_color_text());
        git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + (c.y0 + 2)*cell_h, cell_w, w,
                      SCu8((u8*)panel->confirm_path, cstring_length(panel->confirm_path)), git_color_unstaged());
        char *hint = (char*)"Enter or y: yes   Esc or n: no";
        if (panel->confirm_kind == GitConfirm_Reset){
            hint = (char*)"s: soft  m: mixed  h: hard  Esc: cancel";
        }
        if (panel->confirm_kind == GitConfirm_Operation){
            hint = (char*)((panel->git.op == GitOp_Merge || panel->git.op == GitOp_Revert) ? "c: continue   a: abort   Esc: close" : "c: continue   a: abort   s: skip   Esc: close");
        }
        git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + (c.y1 - 1)*cell_h, cell_w, w,
                      SCu8((u8*)hint, cstring_length(hint)), git_color_dim());
        draw_set_clip(app, clip);
    }
}

// The footer: what the keys do in the panel's current state as `key: label` pairs split by two spaces, or a message
// (is_message). The panel draws it on its last row; with the command deck's key-hint row on, the row draws it as
// keycaps instead (key_hints_from_git_footer) and the panel keeps the line for its boxes.
struct Git_Footer{
    String_Const_u8 text;
    b32 is_message;
};

function Git_Footer
git_panel_footer(Arena *arena, Git_Panel *panel){
    Git_Footer footer = {};
    if (panel->message.size > 0){
        footer.text = panel->message;
        footer.is_message = true;
    }
    else if (git_panel_loading(panel)){
        footer.text = string_u8_litexpr("Reading the repository ...");
        footer.is_message = true;
    }
    else if (!panel->git.is_repo){
        footer.text = string_u8_litexpr("q: close  R: read again");
    }
    else if (panel->prompt_kind != GitPrompt_None || panel->confirm_kind != GitConfirm_None){
        footer.text = string_u8_litexpr("Esc: cancel");
    }
    else if (git_panel_job.active){
        footer.text = push_u8_stringf(arena, "Running: %s ...", git_panel_job.result.command);
        footer.is_message = true;
    }
    else if (panel->staging){
        footer.text = string_u8_litexpr("j k: line  [ ]: hunk  a: whole hunk  v: range  space: stage or unstage  Tab: staged or unstaged  Esc: back");
    }
    else if (panel->menu_open){
        footer.text = string_u8_litexpr("j k: move  Enter: do it  Esc: close");
    }
    else if (panel->focus == 1 && panel->files_tab != 0){
        footer.text = string_u8_litexpr("space: go into it  u: init and update  -: back up  [: files  /: filter  ?: keys  q: close");
    }
    else if (panel->focus == 2 && panel->branch_tab == GitTab_Worktrees){
        footer.text = string_u8_litexpr("space: go into it  n: new  d: remove  D: force  [ ]: list  /: filter  ?: keys  q: close");
    }
    else if (panel->focus == 1){
        footer.text = string_u8_litexpr("space: stage  a: all  c: commit  A: amend  d: discard  i: ignore  Enter: lines  ]: submodules  f p P  ?: keys  q: close");
    }
    else if (panel->focus == 2){
        footer.text = (panel->branch_tab == GitTab_Local) ?
            string_u8_litexpr("space: checkout  n: new  R: rename  d: delete  M: merge  r: rebase  [ ]: list  f p P  ?: keys") :
            (panel->branch_tab == GitTab_Remote) ?
            string_u8_litexpr("space: checkout  n: new from it  d: delete  M: merge  r: rebase  [ ]: list  f p P  ?: keys") :
            string_u8_litexpr("space: checkout  n: new from it  d: delete  [ ]: list  f p P  ?: keys");
    }
    else if (panel->focus == 3){
        footer.text = panel->in_commit ? string_u8_litexpr("j k: move  Esc: back to the commits  Tab: next box  ?: keys  q: close")
                                : string_u8_litexpr("space: checkout  r: reword  d: drop  s: squash  f: fixup  e: edit  g: reset  t: revert  C V: copy paste  Enter: files  ?: keys");
    }
    else if (panel->focus == 4){
        footer.text = string_u8_litexpr("space: apply  g: pop  d: drop  s in Files: stash changes  z: undo  ?: keys  q: close");
    }
    else{
        footer.text = string_u8_litexpr("j k: move  Tab: next box  1-5: go to box  PgUp PgDn: scroll  R: refresh  ?: keys  q: close");
    }
    return(footer);
}

function b32 key_hints_shown(void);

function void
git_render(Application_Links *app, Git_Panel *panel, View_ID view_id, Face_ID face_id,
           Rect_f32 region, b32 is_active_view){
    Face_Metrics metrics = get_face_metrics(app, face_id);
    f32 cell_w = metrics.space_advance;
    f32 cell_h = metrics.line_height;
    if (cell_w < 1.f || cell_h < 1.f){
        return;
    }
    i32 cols = Max(4, (i32)(rect_width(region)/cell_w));
    i32 rows = Max(3, (i32)(rect_height(region)/cell_h));
    panel->draw_view = view_id;
    panel->draw_region = region;
    panel->cell_w = cell_w;
    panel->cell_h = cell_h;

    if (is_active_view && !panel->was_active){
        git_panel_refresh(panel);
    }
    panel->was_active = is_active_view;

    Rect_f32 prev_clip = draw_set_clip(app, region);
    draw_rectangle(app, region, 0.f, fcolor_resolve(fcolor_id(defcolor_back)));

    // The last row is the footer, unless the key-hint row shows it; then the boxes get that row too.
    b32 footer_in_panel = !key_hints_shown();
    i32 layout_rows = footer_in_panel ? rows : rows + 1;
    git_layout(panel, cols, layout_rows, panel->boxes);
    for (i32 box = 0; box < GIT_BOX_COUNT; box += 1){
        git_draw_box(app, panel, face_id, metrics, region, box, box == panel->focus && is_active_view);
    }
    git_draw_box(app, panel, face_id, metrics, region, GIT_BOX_MAIN, false);
    git_draw_box(app, panel, face_id, metrics, region, GIT_BOX_LOG, false);

    git_draw_modals(app, panel, face_id, region, cell_w, cell_h, cols, layout_rows);

    if (footer_in_panel){
        Rect_f32 bar = Rf32(region.x0, region.y0 + (rows - 1)*cell_h, region.x1, region.y0 + rows*cell_h);
        draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
        Scratch_Block scratch(app);
        Git_Footer footer = git_panel_footer(scratch, panel);
        git_draw_text(app, face_id, bar.x0 + cell_w*0.5f, bar.y0, cell_w, cols - 1, footer.text, fcolor_resolve(fcolor_id(defcolor_base)));
    }
    draw_set_clip(app, prev_clip);
}

function void
git_focus(Git_Panel *panel, i32 box){
    box = clamp(0, box, GIT_BOX_COUNT - 1);
    if (panel->staging){
        git_staging_close(panel);
    }
    if (box != panel->focus || panel->show_help){
        panel->focus = box;
        panel->show_help = false;
        panel->main_dirty = true;
    }
}

function void
git_set_tab(Git_Panel *panel, i32 tab){
    tab = (tab + GIT_TAB_COUNT) % GIT_TAB_COUNT;
    if (tab == panel->branch_tab){
        return;
    }
    panel->tab_cursor[panel->branch_tab] = panel->cursor[2];
    panel->tab_scroll[panel->branch_tab] = panel->scroll[2];
    panel->branch_tab = tab;
    panel->cursor[2] = panel->tab_cursor[tab];
    panel->scroll[2] = panel->tab_scroll[tab];
    git_clamp_cursors(panel);
    panel->show_help = false;
    panel->main_dirty = true;
    if (tab == GitTab_Worktrees){
        git_panel_refresh(panel);
    }
}

function void
git_set_files_tab(Git_Panel *panel, i32 tab){
    tab = clamp(0, tab, 1);
    if (tab == panel->files_tab){
        return;
    }
    if (panel->staging){
        git_staging_close(panel);
    }
    panel->files_tab = tab;
    panel->cursor[1] = 0;
    panel->scroll[1] = 0;
    panel->show_help = false;
    panel->main_dirty = true;
    git_panel_refresh(panel);
}

function void
git_move_cursor(Git_Panel *panel, i32 delta){
    i32 box = panel->focus;
    i32 count = git_box_count(panel, box);
    if (count <= 0){
        return;
    }
    i32 old = panel->cursor[box];
    panel->cursor[box] = clamp(0, old + delta, count - 1);
    if (panel->cursor[box] != old || panel->show_help){
        panel->show_help = false;
        panel->main_dirty = true;
    }
}

function void
git_open_selected_file(Application_Links *app, Git_Panel *panel, View_ID panel_view){
    Git_State *git = &panel->git;
    i32 index = panel->cursor[1];
    if (panel->focus != 1 || panel->files_tab != 0 || index >= git->file_count){
        return;
    }
    Git_File *file = &git->files[index];
    Scratch_Block scratch(app);
    String_Const_u8 path = push_u8_stringf(scratch, "%.*s/%.*s", string_expand(git->root), string_expand(file->path));
    if (file->x == 'D' || file->y == 'D'){
        git_say(panel, (char*)"That file is deleted");
        return;
    }
    View_ID target = agent_find_editor_view(app);
    (void)panel_view;
    if (target == 0){
        View_ID from = get_active_view(app, Access_Always);
        target = open_view(app, from, ViewSplit_Left);
        new_view_settings(app, target);
    }
    if (view_open_file(app, target, path, true)){
        view_set_active(app, target);
        if (file->kind == GitFile_Conflict){
            Buffer_ID buffer = view_get_buffer(app, target, Access_Always);
            String_Match match = buffer_seek_string(app, buffer, string_u8_litexpr("<<<<<<<"), Scan_Forward, 0);
            if (match.buffer == buffer && match.range.first >= 0 && match.range.first < buffer_get_size(app, buffer)){
                view_set_cursor_and_preferred_x(app, target, seek_pos(match.range.first));
            }
        }
    }
    else{
        git_say(panel, (char*)"Cannot open that file");
    }
}

function i32
git_box_at(Git_Panel *panel, Vec2_i32 p, i32 *row){
    if (panel->draw_view == 0 || panel->cell_w < 1.f || panel->cell_h < 1.f){
        return(-1);
    }
    f32 fx = ((f32)p.x - panel->draw_region.x0)/panel->cell_w;
    f32 fy = ((f32)p.y - panel->draw_region.y0)/panel->cell_h;
    i32 cx = (i32)fx;
    i32 cy = (i32)fy;
    if (fx < 0.f || fy < 0.f){
        return(-1);
    }
    for (i32 box = 0; box <= GIT_BOX_MAIN; box += 1){
        Git_Cells c = panel->boxes[box];
        if (c.x1 > c.x0 && c.y1 > c.y0 && cx >= c.x0 && cx < c.x1 && cy >= c.y0 && cy < c.y1){
            if (row != 0){
                *row = cy - c.y0 - 1;
            }
            return(box);
        }
    }
    return(-1);
}

function void
git_scroll_main(Git_Panel *panel, i32 lines){
    panel->main_scroll = clamp(0, panel->main_scroll + lines, Max(0, panel->main_line_count - 1));
}

function Git_File*
git_selected_file(Git_Panel *panel){
    Git_State *git = &panel->git;
    if (panel->focus == 1 && panel->files_tab == 0 && panel->cursor[1] < git->file_count){
        return(&git->files[panel->cursor[1]]);
    }
    return(0);
}

function Git_File*
git_find_file_by_path(Git_Panel *panel, char *path){
    Git_State *git = &panel->git;
    for (i32 i = 0; i < git->file_count; i += 1){
        if (strcmp((char*)git->files[i].path.str, path) == 0){
            return(&git->files[i]);
        }
    }
    return(0);
}

function b32
git_any_staged(Git_Panel *panel){
    return(panel->all_staged);
}

function void
git_toggle_stage(Git_Panel *panel){
    Git_File *file = git_selected_file(panel);
    if (file == 0){
        return;
    }
    Git_Result result;
    if (git_file_has_unstaged(file)){
        git_op_stage(&panel->git, file, &result);
    }
    else{
        git_op_unstage(&panel->git, file, &result);
    }
    git_after_op(panel, &result);
}

function void
git_toggle_stage_all(Git_Panel *panel){
    if (panel->filter[1][0] != 0){
        git_say(panel, (char*)"The filter hides files. Clear it first (Escape)");
        return;
    }
    if (panel->git.file_count == 0){
        return;
    }
    b32 any_unstaged = panel->all_unstaged;
    Git_Result result;
    if (any_unstaged){
        git_op_stage_all(&panel->git, &result);
    }
    else{
        git_op_unstage_all(&panel->git, &result);
    }
    git_after_op(panel, &result);
}

function void
git_ask_discard(Git_Panel *panel){
    Git_File *file = git_selected_file(panel);
    if (file == 0){
        return;
    }
    git_ask(panel, GitConfirm_Discard,
            (file->kind == GitFile_Untracked) ? "Delete the new file? It cannot be undone." : "Discard all changes to this file? It cannot be undone.",
            (char*)file->path.str);
}

function void
git_ask_amend(Git_Panel *panel){
    if (panel->git.no_commits){
        git_say(panel, (char*)"There is no commit to amend");
        return;
    }
    if (!git_any_staged(panel)){
        git_say(panel, (char*)"Nothing is staged. Stage the changes first (space, a)");
        return;
    }
    git_ask(panel, GitConfirm_Amend, "Amend the last commit with the staged changes?",
            (panel->git.commit_count > 0) ? (char*)panel->git.commits[0].subject.str : (char*)"");
}

function void git_do_operation(Git_Panel *panel, i32 action);

function void
git_copy_name(String_Const_u8 name, char *out, i32 max){
    i32 n = (i32)Min(name.size, (u64)(max - 1));
    block_copy(out, name.str, n);
    out[n] = 0;
}

function Git_Branch*
git_selected_branch(Git_Panel *panel){
    i32 n = 0;
    Git_Branch *list = git_branch_list(panel, &n);
    i32 at = panel->cursor[2];
    return((at >= 0 && at < n) ? &list[at] : 0);
}

function char*
git_after_remote(char *name){
    char *slash = strchr(name, '/');
    return((slash != 0) ? slash + 1 : name);
}

function b32
git_has_local_branch(Git_Panel *panel, char *name){
    for (i32 i = 0; i < panel->git.branch_count; i += 1){
        if (strcmp((char*)panel->git.branches[i].name.str, name) == 0){
            return(true);
        }
    }
    return(false);
}

function b32
git_run_and_report(Git_Panel *panel, Git_Command *c){
    Git_Result result;
    b32 ok = git_run_command(&panel->git, c, &result);
    git_after_op(panel, &result);
    return(ok);
}

function void
git_cursor_to_head(Git_Panel *panel){
    if (panel->branch_tab == GitTab_Local){
        panel->cursor[2] = 0;
        panel->scroll[2] = 0;
        panel->main_dirty = true;
    }
}

function void
git_checkout_selected(Git_Panel *panel){
    Git_Branch *branch = git_selected_branch(panel);
    if (branch == 0){
        return;
    }
    char name[256];
    git_copy_name(branch->name, name, sizeof(name));
    Git_Command c;
    if (panel->branch_tab == GitTab_Local){
        if (branch->is_head){
            git_say(panel, (char*)"That branch is checked out already");
            return;
        }
        git_cmd_checkout(&c, name);
    }
    else if (panel->branch_tab == GitTab_Remote){
        char *short_name = git_after_remote(name);
        if (git_has_local_branch(panel, short_name)){
            git_cmd_checkout(&c, short_name);
        }
        else{
            git_cmd_checkout_remote(&c, name);
        }
    }
    else{
        git_cmd_checkout(&c, name);
    }
    if (git_run_and_report(panel, &c)){
        git_cursor_to_head(panel);
    }
}

function void
git_ask_delete_branch(Git_Panel *panel){
    Git_Branch *branch = git_selected_branch(panel);
    if (branch == 0){
        return;
    }
    char name[256];
    git_copy_name(branch->name, name, sizeof(name));
    if (panel->branch_tab == GitTab_Local){
        if (branch->is_head){
            git_say(panel, (char*)"The checked out branch cannot be deleted. Check out another branch first");
            return;
        }
        git_ask(panel, GitConfirm_DeleteBranch, "Delete the branch?", name);
    }
    else if (panel->branch_tab == GitTab_Remote){
        if (strchr(name, '/') == 0){
            return;
        }
        git_ask(panel, GitConfirm_DeleteRemoteBranch, "Delete the branch on the remote? It cannot be undone.", name);
    }
    else{
        git_ask(panel, GitConfirm_DeleteTag, "Delete the tag?", name);
    }
}

function void
git_ask_merge_or_rebase(Git_Panel *panel, b32 rebase){
    Git_Branch *branch = git_selected_branch(panel);
    if (branch == 0 || panel->branch_tab == GitTab_Tags){
        return;
    }
    if (panel->branch_tab == GitTab_Local && branch->is_head){
        git_say(panel, (char*)(rebase ? "Select another branch to rebase onto" : "Select another branch to merge in"));
        return;
    }
    if (panel->git.no_commits || panel->git.head.size == 0 || string_match(panel->git.head, string_u8_litexpr("(detached)"))){
        git_say(panel, (char*)"Check out a branch first");
        return;
    }
    char name[256];
    git_copy_name(branch->name, name, sizeof(name));
    char text[300];
    snprintf(text, sizeof(text), rebase ? "Rebase %.60s onto:" : "Merge into %.60s:", (char*)panel->git.head.str);
    git_ask(panel, rebase ? GitConfirm_Rebase : GitConfirm_Merge, text, name);
}

function void
git_open_name_prompt(Git_Panel *panel, i32 kind, const char *title, const char *arg, const char *initial);

function void
git_new_branch_prompt(Git_Panel *panel){
    Git_Branch *branch = git_selected_branch(panel);
    char start[256] = {};
    if (branch != 0){
        git_copy_name(branch->name, start, sizeof(start));
    }
    char title[128];
    if (start[0] != 0){
        snprintf(title, sizeof(title), "New branch from %.80s", start);
    }
    else{
        snprintf(title, sizeof(title), "New branch");
    }
    git_open_name_prompt(panel, GitPrompt_NewBranch, title, start, "");
}

function void
git_rename_branch_prompt(Git_Panel *panel){
    Git_Branch *branch = git_selected_branch(panel);
    if (branch == 0 || panel->branch_tab != GitTab_Local){
        git_say(panel, (char*)"Only a local branch can be renamed");
        return;
    }
    char name[256];
    git_copy_name(branch->name, name, sizeof(name));
    char title[128];
    snprintf(title, sizeof(title), "Rename %.80s to", name);
    git_open_name_prompt(panel, GitPrompt_RenameBranch, title, name, name);
}

function void
git_fetch(Git_Panel *panel){
    Git_Command c;
    git_cmd_fetch(&c);
    git_start_job(panel, &c, GitJob_Other);
}

function void
git_pull(Git_Panel *panel){
    if (panel->git.upstream.size == 0){
        git_say(panel, (char*)"This branch has no upstream branch to pull from. Push it first (P)");
        return;
    }
    Git_Command c;
    git_cmd_pull(&c);
    git_start_job(panel, &c, GitJob_Other);
}

function void
git_push(Git_Panel *panel){
    Git_State *git = &panel->git;
    if (git->head.size == 0 || string_match(git->head, string_u8_litexpr("(detached)"))){
        git_say(panel, (char*)"Check out a branch to push");
        return;
    }
    if (git->upstream.size == 0){
        if (git->remote.size == 0){
            git_say(panel, (char*)"There is no remote to push to");
            return;
        }
        char text[300];
        snprintf(text, sizeof(text), "Push %.80s to %.80s and use it as the upstream?", (char*)git->head.str, (char*)git->remote.str);
        char target[600];
        snprintf(target, sizeof(target), "%s %s", (char*)git->remote.str, (char*)git->head.str);
        git_ask(panel, GitConfirm_PushNew, text, target);
        return;
    }
    Git_Command c;
    git_cmd_push(&c, false, (char*)"", (char*)"");
    git_start_job(panel, &c, GitJob_Push);
}

function void
git_ask_operation(Git_Panel *panel){
    if (panel->git.op == GitOp_None){
        git_say(panel, (char*)"No merge, rebase, cherry-pick or revert is in progress");
        return;
    }
    char text[128];
    snprintf(text, sizeof(text), "A %s is in progress.", git_op_name(panel->git.op));
    git_ask(panel, GitConfirm_Operation, text, "");
}

function void
git_do_operation(Git_Panel *panel, i32 action){
    Git_Command c;
    if (!git_cmd_op(&c, panel->git.op, action)){
        git_say(panel, (char*)"A merge cannot be skipped");
        return;
    }
    panel->confirm_kind = GitConfirm_None;
    git_run_and_report(panel, &c);
}

function void git_prompt_clear(Git_Panel *panel);
function void git_prompt_insert(Git_Panel *panel, String_Const_u8 text);

function Git_Commit*
git_selected_commit(Git_Panel *panel){
    if (panel->in_commit || panel->cursor[3] < 0 || panel->cursor[3] >= panel->git.commit_count){
        return(0);
    }
    return(&panel->git.commits[panel->cursor[3]]);
}

function Git_Commit*
git_find_commit(Git_Panel *panel, char *hash){
    for (i32 i = 0; i < panel->git.commit_count; i += 1){
        if (strncmp((char*)panel->git.commits[i].hash.str, hash, 40) == 0){
            return(&panel->git.commits[i]);
        }
    }
    return(0);
}

function void
git_ask_commit(Git_Panel *panel, i32 kind, const char *text, Git_Commit *commit){
    char shown[300];
    snprintf(shown, sizeof(shown), "%.*s %.*s", string_expand(commit->short_hash), string_expand(commit->subject));
    git_ask(panel, kind, text, shown);
    git_copy_name(commit->hash, panel->confirm_arg, sizeof(panel->confirm_arg));
}

function b32
git_history_guard(Git_Panel *panel, Git_Commit *commit){
    Git_State *git = &panel->git;
    if (commit == 0){
        return(false);
    }
    if (git->op != GitOp_None){
        git_say(panel, (char*)"Finish the unfinished operation first (m)");
        return(false);
    }
    i32 index = (i32)(commit - git->commits);
    for (i32 i = 0; i <= index; i += 1){
        if (git->commits[i].parent_count > 1){
            git_say(panel, (char*)"There is a merge commit in the way: a rebase would flatten it. Use the shell for this");
            return(false);
        }
    }
    return(true);
}

function b32
git_edit_commit(Git_Panel *panel, Git_Commit *commit, i32 action, char *message){
    if (!git_history_guard(panel, commit)){
        return(false);
    }
    Git_Result result;
    b32 ok = git_history_edit(&panel->git, commit, action, message, &result);
    git_after_op(panel, &result);
    if (ok){
        panel->main_dirty = true;
    }
    return(ok);
}

function void
git_ask_history_edit(Git_Panel *panel, i32 kind, const char *text){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0 || !git_history_guard(panel, commit)){
        return;
    }
    git_ask_commit(panel, kind, text, commit);
}

function void
git_edit_selected(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit != 0){
        git_edit_commit(panel, commit, GitEdit_Edit, 0);
        if (panel->git.op == GitOp_Rebase){
            git_say(panel, (char*)"The rebase stopped at the commit. Change it, then press m and c to continue");
        }
    }
}

function void
git_move_commit(Git_Panel *panel, b32 newer){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0){
        return;
    }
    i32 index = panel->cursor[3];
    if (panel->filter[3][0] != 0){
        git_say(panel, (char*)"The filter hides commits. Clear it first (Escape)");
        return;
    }
    if (newer ? (index == 0) : (index + 1 >= panel->git.commit_count)){
        git_say(panel, (char*)(newer ? "That is the newest commit" : "That is the oldest commit that is shown"));
        return;
    }
    git_edit_commit(panel, commit, newer ? GitEdit_MoveNewer : GitEdit_MoveOlder, 0);
    if (panel->git.op == GitOp_None){
        panel->cursor[3] = clamp(0, index + (newer ? -1 : 1), Max(0, panel->git.commit_count - 1));
        panel->main_dirty = true;
    }
}

function void
git_open_reword_prompt(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0 || !git_history_guard(panel, commit)){
        return;
    }
    Arena arena = make_arena_system(KB(64));
    String_Const_u8 message = git_commit_message(&arena, &panel->git, commit);
    String_Const_u8 summary = message;
    String_Const_u8 description = {};
    u64 line = string_find_first(message, '\n');
    if (line < message.size){
        summary = string_prefix(message, line);
        description = string_skip(message, line + 1);
        while (description.size > 0 && (description.str[0] == '\n' || description.str[0] == '\r')){
            description = string_skip(description, 1);
        }
    }
    git_prompt_clear(panel);
    panel->prompt_kind = GitPrompt_Reword;
    snprintf(panel->prompt_title, sizeof(panel->prompt_title), "Reword: summary");
    panel->prompt_fields = 2;
    panel->prompt_field = 1;
    git_prompt_insert(panel, description);
    panel->prompt_field = 0;
    git_prompt_insert(panel, summary);
    git_copy_name(commit->hash, panel->prompt_arg, sizeof(panel->prompt_arg));
    linalloc_clear(&arena);
}

function void
git_checkout_commit(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0){
        return;
    }
    char hash[64];
    git_copy_name(commit->hash, hash, sizeof(hash));
    Git_Command c;
    git_cmd_checkout(&c, hash);
    git_run_and_report(panel, &c);
}

function void
git_new_branch_from_commit(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0){
        return;
    }
    char start[64];
    git_copy_name(commit->hash, start, sizeof(start));
    char title[128];
    snprintf(title, sizeof(title), "New branch from %.*s", string_expand(commit->short_hash));
    git_open_name_prompt(panel, GitPrompt_NewBranch, title, start, "");
}

function void
git_toggle_copy(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0){
        return;
    }
    char hash[64];
    git_copy_name(commit->hash, hash, sizeof(hash));
    for (i32 i = 0; i < panel->copied_count; i += 1){
        if (strcmp(panel->copied[i], hash) == 0){
            for (i32 k = i + 1; k < panel->copied_count; k += 1){
                memcpy(panel->copied[k - 1], panel->copied[k], sizeof(panel->copied[0]));
            }
            panel->copied_count -= 1;
            return;
        }
    }
    if (panel->copied_count >= GIT_COPY_MAX){
        git_say(panel, (char*)"Too many commits are marked");
        return;
    }
    memcpy(panel->copied[panel->copied_count], hash, sizeof(panel->copied[0]));
    panel->copied_count += 1;
    char text[100];
    snprintf(text, sizeof(text), "%d commit%s marked. V picks them onto the current branch", panel->copied_count, (panel->copied_count == 1) ? "" : "s");
    git_say(panel, text);
}

function void
git_paste_commits(Git_Panel *panel){
    if (panel->filter[3][0] != 0){
        git_say(panel, (char*)"The filter hides commits. Clear it first (Escape)");
        return;
    }
    if (panel->copied_count == 0){
        git_say(panel, (char*)"No commit is marked. Mark commits with C");
        return;
    }
    char *order[GIT_COPY_MAX];
    i32 count = 0;
    for (i32 i = 0; i < panel->copied_count; i += 1){
        if (git_find_commit(panel, panel->copied[i]) == 0){
            order[count++] = panel->copied[i];
        }
    }
    for (i32 i = panel->git.commit_count - 1; i >= 0; i -= 1){
        if (git_is_copied(panel, &panel->git.commits[i])){
            for (i32 k = 0; k < panel->copied_count; k += 1){
                if (strncmp(panel->copied[k], (char*)panel->git.commits[i].hash.str, 40) == 0){
                    order[count++] = panel->copied[k];
                }
            }
        }
    }
    Git_Command c;
    git_cmd_cherry_pick(&c, order, count);
    if (git_run_and_report(panel, &c)){
        panel->copied_count = 0;
    }
}

function void
git_ask_reset(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit != 0){
        git_ask_commit(panel, GitConfirm_Reset, "Reset the current branch to:", commit);
    }
}

function void
git_do_reset(Git_Panel *panel, i32 mode){
    char hash[64];
    snprintf(hash, sizeof(hash), "%s", panel->confirm_arg);
    if (mode == GitReset_Hard){
        Git_Commit *commit = git_find_commit(panel, hash);
        if (commit != 0){
            git_ask_commit(panel, GitConfirm_ResetHard, "HARD reset. Uncommitted changes are lost. Reset to:", commit);
        }
        return;
    }
    panel->confirm_kind = GitConfirm_None;
    Git_Command c;
    git_cmd_reset(&c, mode, hash);
    git_run_and_report(panel, &c);
}

function void
git_ask_undo(Git_Panel *panel){
    Git_Command c;
    char what[256], from[256];
    if (!git_undo_command(&panel->git, &c, what, sizeof(what), from, sizeof(from))){
        git_say(panel, (char*)"Nothing to undo: the reflog is empty");
        return;
    }
    char text[300];
    snprintf(text, sizeof(text), "Undo the last move of the branch (%s)?", from[0] != 0 ? "back to the branch it left" : (strncmp(what, "commit", 6) == 0 ? "the changes stay staged" : "git reset --keep"));
    git_ask(panel, GitConfirm_Undo, text, what);
}

function void
git_selected_stash_name(Git_Panel *panel, char *out, i32 max){
    out[0] = 0;
    if (panel->cursor[4] >= 0 && panel->cursor[4] < panel->git.stash_count){
        git_copy_name(panel->git.stashes[panel->cursor[4]].name, out, max);
    }
}

function void
git_stash_apply_selected(Git_Panel *panel, b32 pop){
    char name[64];
    git_selected_stash_name(panel, name, sizeof(name));
    if (name[0] == 0){
        return;
    }
    Git_Command c;
    git_cmd_stash_apply(&c, name, pop);
    git_run_and_report(panel, &c);
}

function void
git_ask_stash_drop(Git_Panel *panel){
    char name[64];
    git_selected_stash_name(panel, name, sizeof(name));
    if (name[0] == 0){
        return;
    }
    git_ask(panel, GitConfirm_StashDrop, "Drop the stash? It cannot be undone.", name);
    snprintf(panel->confirm_arg, sizeof(panel->confirm_arg), "%s", name);
}

function void
git_open_stash_prompt(Git_Panel *panel){
    if (panel->git.file_count == 0){
        git_say(panel, (char*)"There are no changes to stash");
        return;
    }
    git_open_name_prompt(panel, GitPrompt_Stash, "Stash all changes (message, optional)", "", "");
}

function void
git_fixup_commit_prompt(Git_Panel *panel){
    Git_Commit *commit = git_selected_commit(panel);
    if (commit == 0){
        return;
    }
    if (!git_any_staged(panel)){
        git_say(panel, (char*)"Nothing is staged. Stage the changes first, then press F");
        return;
    }
    char hash[64];
    git_copy_name(commit->hash, hash, sizeof(hash));
    Git_Command c;
    git_cmd_fixup_commit(&c, hash);
    git_run_and_report(panel, &c);
}

function void
git_confirm_yes(Git_Panel *panel){
    i32 kind = panel->confirm_kind;
    if (kind == GitConfirm_Operation || kind == GitConfirm_Reset){
        return;
    }
    char path[sizeof(panel->confirm_path)];
    snprintf(path, sizeof(path), "%s", panel->confirm_path);
    panel->confirm_kind = GitConfirm_None;
    Git_Result result;
    Git_Command c;
    switch (kind){
        case GitConfirm_Discard:
        {
            Git_File *file = git_find_file_by_path(panel, path);
            if (file == 0){
                git_say(panel, (char*)"That file has changed. Nothing was discarded");
                return;
            }
            git_op_discard(&panel->git, file, &result);
            git_after_op(panel, &result);
        }break;
        case GitConfirm_Amend:
        {
            git_op_amend(&panel->git, &result);
            git_after_op(panel, &result);
        }break;
        case GitConfirm_DeleteBranch:
        {
            git_cmd_delete_branch(&c, path, false);
            git_run_command(&panel->git, &c, &result);
            if (!result.ok && strstr(result.message, "not fully merged") != 0){
                git_log_add(panel, false, result.command, result.message);
                git_ask(panel, GitConfirm_ForceDeleteBranch, "The branch has commits that are not merged. Delete it anyway?", path);
                return;
            }
            git_after_op(panel, &result);
        }break;
        case GitConfirm_ForceDeleteBranch:
        {
            git_cmd_delete_branch(&c, path, true);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_RemoveWorktree:
        case GitConfirm_ForceRemoveWorktree:
        {
            git_cmd_worktree_remove(&c, path, kind == GitConfirm_ForceRemoveWorktree);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_DeleteTag:
        {
            git_cmd_delete_tag(&c, path);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_DeleteRemoteBranch:
        {
            char *slash = strchr(path, '/');
            if (slash == 0){
                return;
            }
            *slash = 0;
            git_cmd_delete_remote_branch(&c, path, slash + 1);
            git_start_job(panel, &c, GitJob_Other);
        }break;
        case GitConfirm_Merge:
        {
            git_cmd_merge(&c, path);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_Rebase:
        {
            git_cmd_rebase(&c, path);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_PushNew:
        {
            char *space = strchr(path, ' ');
            if (space == 0){
                return;
            }
            *space = 0;
            git_cmd_push(&c, false, path, space + 1);
            git_start_job(panel, &c, GitJob_Push);
        }break;
        case GitConfirm_ResetHard:
        {
            git_cmd_reset(&c, GitReset_Hard, panel->confirm_arg);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_Revert:
        {
            Git_Commit *commit = git_find_commit(panel, panel->confirm_arg);
            git_cmd_revert(&c, panel->confirm_arg, commit != 0 && commit->parent_count > 1);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_Drop:
        case GitConfirm_Squash:
        case GitConfirm_Fixup:
        {
            Git_Commit *commit = git_find_commit(panel, panel->confirm_arg);
            if (commit == 0){
                git_say(panel, (char*)"The history changed. Nothing was done");
                return;
            }
            git_edit_commit(panel, commit, (kind == GitConfirm_Drop) ? GitEdit_Drop : (kind == GitConfirm_Squash) ? GitEdit_Squash : GitEdit_Fixup, 0);
        }break;
        case GitConfirm_StashDrop:
        {
            git_cmd_stash_drop(&c, panel->confirm_arg);
            git_run_and_report(panel, &c);
        }break;
        case GitConfirm_Undo:
        {
            char what[256], from[256];
            if (git_undo_command(&panel->git, &c, what, sizeof(what), from, sizeof(from))){
                git_run_and_report(panel, &c);
            }
        }break;
        case GitConfirm_ForcePush:
        {
            git_cmd_push(&c, true, (char*)"", (char*)"");
            git_start_job(panel, &c, GitJob_ForcePush);
        }break;
    }
}

function void
git_prompt_clear(Git_Panel *panel){
    panel->prompt_kind = GitPrompt_None;
    block_zero_array(panel->prompt_len);
    block_zero_array(panel->prompt_cursor);
    panel->prompt_text[0][0] = 0;
    panel->prompt_text[1][0] = 0;
}

function void
git_open_commit_prompt(Git_Panel *panel){
    if (!git_any_staged(panel)){
        git_say(panel, (char*)"Nothing is staged. Stage the changes first (space, a)");
        return;
    }
    git_prompt_clear(panel);
    panel->prompt_kind = GitPrompt_Commit;
    snprintf(panel->prompt_title, sizeof(panel->prompt_title), "Commit summary");
    panel->prompt_fields = 2;
    panel->prompt_field = 0;
}

function void
git_prompt_insert(Git_Panel *panel, String_Const_u8 text){
    i32 f = panel->prompt_field;
    for (u64 i = 0; i < text.size; i += 1){
        u8 c = text.str[i];
        if (c == '\r'){
            continue;
        }
        if (c == '\n' && f == 0){
            continue;
        }
        if (c < 0x20 && c != '\n'){
            continue;
        }
        if (panel->prompt_len[f] + 1 >= GIT_PROMPT_MAX){
            break;
        }
        char *t = panel->prompt_text[f];
        i32 at = panel->prompt_cursor[f];
        memmove(t + at + 1, t + at, (size_t)(panel->prompt_len[f] - at + 1));
        t[at] = (char)c;
        panel->prompt_len[f] += 1;
        panel->prompt_cursor[f] += 1;
    }
}

function void
git_open_name_prompt(Git_Panel *panel, i32 kind, const char *title, const char *arg, const char *initial){
    git_prompt_clear(panel);
    panel->prompt_kind = kind;
    snprintf(panel->prompt_title, sizeof(panel->prompt_title), "%s", title);
    snprintf(panel->prompt_arg, sizeof(panel->prompt_arg), "%s", arg);
    panel->prompt_fields = 1;
    panel->prompt_field = 0;
    git_prompt_insert(panel, SCu8((u8*)initial, cstring_length((char*)initial)));
}

function i32
git_prompt_step(char *t, i32 len, i32 at, i32 dir){
    if (dir < 0){
        if (at > 0){
            at -= 1;
            while (at > 0 && (((u8)t[at]) & 0xc0) == 0x80){
                at -= 1;
            }
        }
    }
    else if (at < len){
        at += 1;
        while (at < len && (((u8)t[at]) & 0xc0) == 0x80){
            at += 1;
        }
    }
    return(at);
}

function void
git_prompt_delete_range(Git_Panel *panel, i32 from, i32 to){
    i32 f = panel->prompt_field;
    char *t = panel->prompt_text[f];
    memmove(t + from, t + to, (size_t)(panel->prompt_len[f] - to + 1));
    panel->prompt_len[f] -= (to - from);
    panel->prompt_cursor[f] = from;
}

function void
git_prompt_vertical(Git_Panel *panel, i32 dir){
    i32 f = panel->prompt_field;
    char *t = panel->prompt_text[f];
    i32 len = panel->prompt_len[f];
    i32 at = panel->prompt_cursor[f];
    i32 line_start = at;
    while (line_start > 0 && t[line_start - 1] != '\n'){
        line_start -= 1;
    }
    i32 col = git_utf8_count(t + line_start, at - line_start);
    if (dir < 0){
        if (line_start == 0){
            return;
        }
        i32 prev_end = line_start - 1;
        i32 prev_start = prev_end;
        while (prev_start > 0 && t[prev_start - 1] != '\n'){
            prev_start -= 1;
        }
        panel->prompt_cursor[f] = git_utf8_offset(t, prev_end, prev_start, col);
    }
    else{
        i32 line_end = at;
        while (line_end < len && t[line_end] != '\n'){
            line_end += 1;
        }
        if (line_end >= len){
            return;
        }
        i32 next_start = line_end + 1;
        i32 next_end = next_start;
        while (next_end < len && t[next_end] != '\n'){
            next_end += 1;
        }
        panel->prompt_cursor[f] = git_utf8_offset(t, next_end, next_start, col);
    }
}

function void
git_prompt_submit(Git_Panel *panel){
    Git_Result result;
    if (panel->prompt_kind == GitPrompt_Filter){
        i32 box = panel->focus;
        i32 n = Min(panel->prompt_len[0], (i32)sizeof(panel->filter[0]) - 1);
        block_copy(panel->filter[box], panel->prompt_text[0], n);
        panel->filter[box][n] = 0;
        git_prompt_clear(panel);
        git_set_filter(panel, box);
        return;
    }
    if (panel->prompt_kind == GitPrompt_NewWorktree){
        char path[1024];
        i32 n = Min(panel->prompt_len[0], (i32)sizeof(path) - 1);
        block_copy(path, panel->prompt_text[0], n);
        path[n] = 0;
        i32 first = 0;
        while (path[first] == ' '){
            first += 1;
        }
        while (n > first && path[n - 1] == ' '){
            n -= 1;
        }
        path[n] = 0;
        if (n == first || strcmp(path + first, "../") == 0){
            git_prompt_clear(panel);
            return;
        }
        Git_Command c;
        git_cmd_worktree_add(&c, path + first);
        b32 ok = git_run_command(&panel->git, &c, &result);
        if (ok){
            git_prompt_clear(panel);
        }
        git_after_op(panel, &result);
        return;
    }
    if (panel->prompt_kind == GitPrompt_NewBranch || panel->prompt_kind == GitPrompt_RenameBranch){
        char name[512];
        i32 n = Min(panel->prompt_len[0], (i32)sizeof(name) - 1);
        block_copy(name, panel->prompt_text[0], n);
        name[n] = 0;
        i32 first = 0;
        while (name[first] == ' '){
            first += 1;
        }
        while (n > first && name[n - 1] == ' '){
            n -= 1;
        }
        name[n] = 0;
        if (n == first){
            git_prompt_clear(panel);
            return;
        }
        Git_Command c;
        if (panel->prompt_kind == GitPrompt_NewBranch){
            git_cmd_new_branch(&c, name + first, panel->prompt_arg);
        }
        else{
            git_cmd_rename_branch(&c, panel->prompt_arg, name + first);
        }
        b32 ok = git_run_command(&panel->git, &c, &result);
        if (ok){
            git_prompt_clear(panel);
        }
        git_after_op(panel, &result);
        if (ok){
            git_cursor_to_head(panel);
        }
        return;
    }
    if (panel->prompt_kind == GitPrompt_Reword){
        if (panel->prompt_len[0] == 0){
            git_say(panel, (char*)"The summary is empty");
            return;
        }
        Git_Commit *commit = git_find_commit(panel, panel->prompt_arg);
        if (commit == 0){
            git_prompt_clear(panel);
            git_say(panel, (char*)"The history changed. Nothing was done");
            return;
        }
        static char message[2*GIT_PROMPT_MAX + 8];
        snprintf(message, sizeof(message), "%s%s%s", panel->prompt_text[0], (panel->prompt_len[1] > 0) ? "\n\n" : "", panel->prompt_text[1]);
        if (git_edit_commit(panel, commit, GitEdit_Reword, message)){
            git_prompt_clear(panel);
        }
        return;
    }
    if (panel->prompt_kind == GitPrompt_Stash){
        Git_Command c;
        git_cmd_stash_push(&c, panel->prompt_text[0]);
        git_prompt_clear(panel);
        git_run_and_report(panel, &c);
        return;
    }
    String_Const_u8 summary = SCu8((u8*)panel->prompt_text[0], (u64)panel->prompt_len[0]);
    String_Const_u8 description = SCu8((u8*)panel->prompt_text[1], (u64)panel->prompt_len[1]);
    if (git_op_commit(&panel->git, summary, description, &result)){
        git_prompt_clear(panel);
    }
    git_after_op(panel, &result);
}

function void
git_paste_into_prompt(Application_Links *app, Git_Panel *panel){
    clipboard_update_history_from_system(app, 0);
    if (clipboard_count(0) > 0){
        Scratch_Block scratch(app);
        git_prompt_insert(panel, push_clipboard_index(scratch, 0, 0));
    }
}

function b32
git_modal_input(Application_Links *app, Git_Panel *panel, User_Input *input){
    Input_Event *event = &input->event;
    b32 prompt = (panel->prompt_kind != GitPrompt_None);
    switch (event->kind){
        case InputEventKind_KeyStroke:
        {
            Command_Map *map = mapping_get_map(&framework_mapping, vars_save_string_lit("keys_git"));
            if (map != 0){
                Command_Binding binding = map_get_binding_non_recursive(map, event);
                if (binding.custom != 0){
                    binding.custom(app);
                    return(true);
                }
            }
            b32 control = has_modifier(&event->key.modifiers, KeyCode_Control);
            b32 alt = has_modifier(&event->key.modifiers, KeyCode_Alt);
            i32 code = event->key.code;
            if (code == KeyCode_Escape){
                git_prompt_clear(panel);
                panel->confirm_kind = GitConfirm_None;
                return(true);
            }
            if (!prompt){
                if (code == KeyCode_Return){
                    git_confirm_yes(panel);
                }
                else if (!control && !alt){
                    leave_current_input_unhandled(app);
                }
                return(true);
            }
            i32 f = panel->prompt_field;
            char *t = panel->prompt_text[f];
            i32 len = panel->prompt_len[f];
            i32 at = panel->prompt_cursor[f];
            if (control){
                if (code == KeyCode_Return){
                    git_prompt_submit(panel);
                }
                else if (code == KeyCode_V){
                    git_paste_into_prompt(app, panel);
                }
                return(true);
            }
            if (alt){
                return(true);
            }
            switch (code){
                case KeyCode_Return:
                {
                    if (f == 1){
                        git_prompt_insert(panel, string_u8_litexpr("\n"));
                    }
                    else{
                        git_prompt_submit(panel);
                    }
                }break;
                case KeyCode_Tab:
                {
                    if (panel->prompt_fields == 2){
                        panel->prompt_field = 1 - f;
                    }
                }break;
                case KeyCode_Backspace:
                {
                    if (at > 0){
                        git_prompt_delete_range(panel, git_prompt_step(t, len, at, -1), at);
                    }
                }break;
                case KeyCode_Delete:
                {
                    if (at < len){
                        git_prompt_delete_range(panel, at, git_prompt_step(t, len, at, 1));
                    }
                }break;
                case KeyCode_Left: panel->prompt_cursor[f] = git_prompt_step(t, len, at, -1); break;
                case KeyCode_Right: panel->prompt_cursor[f] = git_prompt_step(t, len, at, 1); break;
                case KeyCode_Home:
                {
                    while (at > 0 && t[at - 1] != '\n'){
                        at -= 1;
                    }
                    panel->prompt_cursor[f] = at;
                }break;
                case KeyCode_End:
                {
                    while (at < len && t[at] != '\n'){
                        at += 1;
                    }
                    panel->prompt_cursor[f] = at;
                }break;
                case KeyCode_Up: git_prompt_vertical(panel, -1); break;
                case KeyCode_Down: git_prompt_vertical(panel, 1); break;
                default:
                {
                    leave_current_input_unhandled(app);
                }break;
            }
            return(true);
        }break;

        case InputEventKind_TextInsert:
        {
            if (prompt){
                git_prompt_insert(panel, event->text.string);
            }
            else if (event->text.string.size == 1){
                u8 c = event->text.string.str[0];
                if (panel->confirm_kind == GitConfirm_Reset){
                    if (c == 's'){ git_do_reset(panel, GitReset_Soft); }
                    else if (c == 'm'){ git_do_reset(panel, GitReset_Mixed); }
                    else if (c == 'h'){ git_do_reset(panel, GitReset_Hard); }
                }
                else if (panel->confirm_kind == GitConfirm_Operation){
                    if (c == 'c'){ git_do_operation(panel, 0); }
                    else if (c == 'a'){ git_do_operation(panel, 1); }
                    else if (c == 's'){ git_do_operation(panel, 2); }
                }
                else if (c == 'y' || c == 'Y'){
                    git_confirm_yes(panel);
                }
                else if (c == 'n' || c == 'N'){
                    panel->confirm_kind = GitConfirm_None;
                }
            }
            return(true);
        }break;

        case InputEventKind_MouseWheel:
        {
            return(false);
        }break;

        default:
        break;
    }
    return(true);
}

function void
git_enter_commit(Git_Panel *panel){
    Git_State *git = &panel->git;
    i32 index = panel->cursor[3];
    if (panel->in_commit || index >= git->commit_count){
        return;
    }
    if (!panel->sub_ready){
        panel->sub_arena = make_arena_system(KB(16));
        panel->sub_ready = true;
    }
    linalloc_clear(&panel->sub_arena);
    Git_Commit *commit = &git->commits[index];
    panel->sub_files = git_commit_files(&panel->sub_arena, git, commit, &panel->sub_count);
    if (panel->sub_count == 0){
        git_say(panel, (char*)"That commit has no files to list");
        return;
    }
    i32 n = (i32)Min(commit->hash.size, sizeof(panel->sub_hash) - 1);
    block_copy(panel->sub_hash, commit->hash.str, n);
    panel->sub_hash[n] = 0;
    panel->sub_cursor = panel->cursor[3];
    panel->sub_scroll = panel->scroll[3];
    panel->cursor[3] = 0;
    panel->scroll[3] = 0;
    panel->in_commit = true;
    panel->main_dirty = true;
}

function void
git_leave_commit(Git_Panel *panel){
    if (!panel->in_commit){
        return;
    }
    panel->in_commit = false;
    panel->cursor[3] = panel->sub_cursor;
    panel->scroll[3] = panel->sub_scroll;
    panel->main_dirty = true;
    git_clamp_cursors(panel);
}

function void git_close(Application_Links *app, Git_Panel *panel);

function void
git_staging_close(Git_Panel *panel){
    git_diff_free(&panel->sdiff);
    free(panel->s_sel);
    panel->s_sel = 0;
    panel->staging = false;
    panel->main_dirty = true;
}

function b32
git_staging_load(Git_Panel *panel, b32 staged){
    Git_File *file = git_find_file_by_path(panel, panel->s_path);
    if (file == 0 || file->kind != GitFile_Tracked){
        return(false);
    }
    if (!git_diff_load(&panel->git, file, staged, &panel->sdiff) || panel->sdiff.hunk_count == 0){
        return(false);
    }
    free(panel->s_sel);
    panel->s_sel = (b32*)calloc((size_t)panel->sdiff.line_count + 1, sizeof(b32));
    return(true);
}

function i32
git_staging_first_change(Git_Diff *diff, i32 from){
    for (i32 i = from; i < diff->line_count; i += 1){
        if (git_diff_is_change(diff, i)){
            return(i);
        }
    }
    return(from);
}

function void
git_staging_clamp(Git_Panel *panel){
    Git_Diff *diff = &panel->sdiff;
    panel->s_cursor = clamp(diff->header_count, panel->s_cursor, Max(diff->header_count, diff->line_count - 1));
    if (panel->s_anchor >= diff->line_count){
        panel->s_anchor = -1;
    }
}

function void
git_staging_reload(Git_Panel *panel){
    b32 staged = panel->sdiff.staged;
    i32 cursor = panel->s_cursor;
    Git_File *file = git_find_file_by_path(panel, panel->s_path);
    if (file == 0){
        git_staging_close(panel);
        return;
    }
    if (!git_staging_load(panel, staged)){
        b32 other_has = staged ? git_file_has_unstaged(file) : git_file_has_staged(file);
        if (!other_has || !git_staging_load(panel, !staged)){
            git_staging_close(panel);
            return;
        }
    }
    panel->s_cursor = git_staging_first_change(&panel->sdiff, Min(cursor, panel->sdiff.line_count - 1));
    panel->s_anchor = -1;
    git_staging_clamp(panel);
}

function void
git_staging_open(Git_Panel *panel){
    if (panel->files_tab != 0){
        git_submodule_enter(panel);
        return;
    }
    Git_File *file = git_selected_file(panel);
    if (file == 0 || panel->in_commit){
        return;
    }
    if (file->kind == GitFile_Untracked){
        git_say(panel, (char*)"A new file has no hunks. Stage the whole file with space");
        return;
    }
    if (file->kind == GitFile_Conflict){
        git_say(panel, (char*)"Resolve the conflict in the editor (e), then stage the file");
        return;
    }
    snprintf(panel->s_path, sizeof(panel->s_path), "%s", (char*)file->path.str);
    b32 staged = !git_file_has_unstaged(file);
    if (!git_staging_load(panel, staged)){
        if (staged || !git_file_has_staged(file) || !git_staging_load(panel, true)){
            git_say(panel, (char*)"There is nothing to stage by hunk in this file (a mode change or a binary file?)");
            git_diff_free(&panel->sdiff);
            return;
        }
    }
    panel->staging = true;
    panel->s_anchor = -1;
    panel->s_hunk_mode = false;
    panel->s_scroll = 0;
    panel->s_cursor = git_staging_first_change(&panel->sdiff, panel->sdiff.header_count);
    panel->main_dirty = true;
}

function void
git_staging_select(Git_Panel *panel){
    Git_Diff *diff = &panel->sdiff;
    if (panel->s_sel == 0){
        return;
    }
    memset(panel->s_sel, 0, sizeof(b32)*(size_t)(diff->line_count + 1));
    i32 lo = panel->s_cursor;
    i32 hi = panel->s_cursor;
    if (panel->s_hunk_mode){
        i32 h = git_diff_hunk_of(diff, panel->s_cursor);
        if (h >= 0){
            lo = diff->hunks[h].first;
            hi = lo + diff->hunks[h].count - 1;
        }
    }
    else if (panel->s_anchor >= 0){
        lo = Min(panel->s_anchor, panel->s_cursor);
        hi = Max(panel->s_anchor, panel->s_cursor);
    }
    for (i32 i = lo; i <= hi && i < diff->line_count; i += 1){
        if (git_diff_is_change(diff, i)){
            panel->s_sel[i] = true;
        }
    }
}

function void
git_staging_move(Git_Panel *panel, i32 delta){
    Git_Diff *diff = &panel->sdiff;
    if (panel->s_hunk_mode){
        i32 h = Max(0, git_diff_hunk_of(diff, panel->s_cursor)) + ((delta > 0) ? 1 : (delta < 0) ? -1 : 0);
        h = clamp(0, h, diff->hunk_count - 1);
        panel->s_cursor = diff->hunks[h].first;
    }
    else{
        panel->s_cursor += delta;
    }
    git_staging_clamp(panel);
}

function void
git_staging_hunk_step(Git_Panel *panel, i32 dir){
    Git_Diff *diff = &panel->sdiff;
    i32 h = git_diff_hunk_of(diff, panel->s_cursor) + dir;
    h = clamp(0, h, diff->hunk_count - 1);
    panel->s_cursor = (panel->s_hunk_mode) ? diff->hunks[h].first : git_staging_first_change(diff, diff->hunks[h].first);
    git_staging_clamp(panel);
}

function void
git_staging_apply(Git_Panel *panel){
    git_staging_select(panel);
    Git_Result result;
    git_diff_apply(&panel->git, &panel->sdiff, panel->s_sel, &result);
    git_after_op(panel, &result);
    if (panel->staging){
        panel->s_anchor = -1;
    }
}

function void
git_staging_switch_side(Git_Panel *panel){
    Git_File *file = git_find_file_by_path(panel, panel->s_path);
    b32 staged = panel->sdiff.staged;
    if (file == 0 || !(staged ? git_file_has_unstaged(file) : git_file_has_staged(file))){
        git_say(panel, (char*)(staged ? "Nothing unstaged in this file" : "Nothing staged in this file"));
        return;
    }
    i32 cursor = panel->s_cursor;
    if (git_staging_load(panel, !staged)){
        panel->s_cursor = git_staging_first_change(&panel->sdiff, Min(cursor, panel->sdiff.line_count - 1));
        panel->s_anchor = -1;
        git_staging_clamp(panel);
    }
    else{
        git_staging_load(panel, staged);
    }
}

function b32
git_staging_key(Git_Panel *panel, i32 code, b32 shift){
    i32 page = Max(1, panel->s_page_rows - 1);
    switch (code){
        case KeyCode_Up: git_staging_move(panel, -1); return(true);
        case KeyCode_Down: git_staging_move(panel, 1); return(true);
        case KeyCode_PageUp: git_staging_move(panel, -page); return(true);
        case KeyCode_PageDown: git_staging_move(panel, page); return(true);
        case KeyCode_Home: panel->s_cursor = 0; git_staging_clamp(panel); return(true);
        case KeyCode_End: panel->s_cursor = panel->sdiff.line_count; git_staging_clamp(panel); return(true);
        case KeyCode_Tab: (void)shift; git_staging_switch_side(panel); return(true);
        case KeyCode_Escape:
        case KeyCode_Return: git_staging_close(panel); return(true);
        case KeyCode_Left:
        case KeyCode_Right: return(true);
    }
    return(false);
}

function void
git_staging_text(Git_Panel *panel, u8 key){
    switch (key){
        case 'j': git_staging_move(panel, 1); break;
        case 'k': git_staging_move(panel, -1); break;
        case '[': git_staging_hunk_step(panel, -1); break;
        case ']': git_staging_hunk_step(panel, 1); break;
        case 'a':
        {
            panel->s_hunk_mode = !panel->s_hunk_mode;
            panel->s_anchor = -1;
            if (panel->s_hunk_mode){
                i32 h = git_diff_hunk_of(&panel->sdiff, panel->s_cursor);
                if (h >= 0){
                    panel->s_cursor = panel->sdiff.hunks[h].first;
                }
            }
            else{
                panel->s_cursor = git_staging_first_change(&panel->sdiff, panel->s_cursor);
            }
        }break;
        case 'v':
        {
            if (!panel->s_hunk_mode){
                panel->s_anchor = (panel->s_anchor >= 0) ? -1 : panel->s_cursor;
            }
        }break;
        case ' ': git_staging_apply(panel); break;
        case 'q': git_staging_close(panel); break;
    }
}

function void
git_branch_text(Git_Branch *branch, char *out, i32 max){
    snprintf(out, (size_t)max, "%.*s %.*s", string_expand(branch->name), string_expand(branch->subject));
}

function void
git_commit_text(Git_Commit *commit, char *out, i32 max){
    snprintf(out, (size_t)max, "%.*s %.*s %.*s %.*s", string_expand(commit->short_hash), string_expand(commit->subject),
             string_expand(commit->refs), string_expand(commit->author));
}

function b32
git_filter_has(char *filter, char *text){
    char needle[128];
    char lowered[1200];
    i32 i = 0;
    for (; filter[i] != 0 && i < (i32)sizeof(needle) - 1; i += 1){
        needle[i] = (char)character_to_lower((u8)filter[i]);
    }
    needle[i] = 0;
    for (i = 0; text[i] != 0 && i < (i32)sizeof(lowered) - 1; i += 1){
        lowered[i] = (char)character_to_lower((u8)text[i]);
    }
    lowered[i] = 0;
    return(strstr(lowered, needle) != 0);
}

function void
git_apply_filters(Git_Panel *panel){
    Git_State *git = &panel->git;
    panel->all_staged = false;
    panel->all_unstaged = false;
    for (i32 i = 0; i < git->file_count; i += 1){
        panel->all_staged = panel->all_staged || git_file_has_staged(&git->files[i]);
        panel->all_unstaged = panel->all_unstaged || git_file_has_unstaged(&git->files[i]);
    }
    char text[1200];
    if (panel->filter[1][0] != 0){
        i32 w = 0;
        for (i32 r = 0; r < git->submodule_count; r += 1){
            git_branch_text(&git->submodules[r], text, sizeof(text));
            if (git_filter_has(panel->filter[1], text)){
                git->submodules[w++] = git->submodules[r];
            }
        }
        git->submodule_count = w;
        w = 0;
        for (i32 r = 0; r < git->file_count; r += 1){
            snprintf(text, sizeof(text), "%.*s", string_expand(git->files[r].path));
            if (git_filter_has(panel->filter[1], text)){
                git->files[w++] = git->files[r];
            }
        }
        git->file_count = w;
    }
    if (panel->filter[2][0] != 0){
        Git_Branch *lists[4] = { git->branches, git->remote_branches, git->tags, git->worktrees };
        i32 *counts[4] = { &git->branch_count, &git->remote_branch_count, &git->tag_count, &git->worktree_count };
        for (i32 k = 0; k < 4; k += 1){
            i32 w = 0;
            for (i32 r = 0; r < *counts[k]; r += 1){
                git_branch_text(&lists[k][r], text, sizeof(text));
                if (git_filter_has(panel->filter[2], text)){
                    lists[k][w++] = lists[k][r];
                }
            }
            *counts[k] = w;
        }
    }
    if (panel->filter[3][0] != 0){
        i32 w = 0;
        for (i32 r = 0; r < git->commit_count; r += 1){
            git_commit_text(&git->commits[r], text, sizeof(text));
            if (git_filter_has(panel->filter[3], text)){
                git->commits[w++] = git->commits[r];
            }
        }
        git->commit_count = w;
        for (i32 i = 0; i < w; i += 1){
            git->commits[i].graph = {};
        }
    }
    if (panel->filter[4][0] != 0){
        i32 w = 0;
        for (i32 r = 0; r < git->stash_count; r += 1){
            snprintf(text, sizeof(text), "%.*s %.*s", string_expand(git->stashes[r].name), string_expand(git->stashes[r].message));
            if (git_filter_has(panel->filter[4], text)){
                git->stashes[w++] = git->stashes[r];
            }
        }
        git->stash_count = w;
    }
}

function void
git_set_filter(Git_Panel *panel, i32 box){
    git_panel_refresh(panel);
    panel->show_help = false;
    git_panel_after |= GitAfter_Filter;
    git_panel_after_filter_box = box;
}

function void
git_set_filter_done(Git_Panel *panel, i32 box){
    panel->cursor[box] = 0;
    panel->scroll[box] = 0;
    panel->main_dirty = true;
    git_clamp_cursors(panel);
    if (panel->filter[box][0] != 0 && git_box_count(panel, box) == 0){
        git_say(panel, (char*)"No line has the text. Escape clears the filter");
    }
}

function void
git_open_filter_prompt(Git_Panel *panel){
    if (panel->focus < 1 || panel->staging){
        return;
    }
    if (panel->in_commit){
        git_say(panel, (char*)"Leave the files of the commit first (Escape)");
        return;
    }
    git_open_name_prompt(panel, GitPrompt_Filter, "Filter this box (empty: show all lines)", "", panel->filter[panel->focus]);
}

struct Git_Menu_Item{
    u8 key;
    const char *label;
};

function i32
git_menu_items(Git_Panel *panel, Git_Menu_Item *items){
    i32 n = 0;
    #define GIT_ITEM(k, text) items[n++] = {(u8)(k), text}
    if (panel->focus == 1 && panel->files_tab != 0){
        GIT_ITEM(' ', "Go into the submodule");
        GIT_ITEM('u', "Initialize and update it");
        GIT_ITEM('[', "Back to the changed files");
        GIT_ITEM('-', "Back to the repository above this one");
        GIT_ITEM('/', "Filter this box");
        GIT_ITEM('f', "Fetch");
        GIT_ITEM('p', "Pull");
        GIT_ITEM('P', "Push");
        return(n);
    }
    if (panel->focus == 2 && panel->branch_tab == GitTab_Worktrees){
        GIT_ITEM(' ', "Go into the worktree");
        GIT_ITEM('n', "New worktree");
        GIT_ITEM('d', "Remove the worktree");
        GIT_ITEM('D', "Remove it, with its changes");
        GIT_ITEM('[', "Previous list");
        GIT_ITEM(']', "Next list");
        GIT_ITEM('/', "Filter this box");
        GIT_ITEM('f', "Fetch");
        GIT_ITEM('p', "Pull");
        GIT_ITEM('P', "Push");
        return(n);
    }
    switch (panel->focus){
        case 1:
        {
            GIT_ITEM(' ', "Stage or unstage the file");
            GIT_ITEM('a', "Stage everything, or unstage everything");
            GIT_ITEM('\r', "Stage by hunk and by line");
            GIT_ITEM('c', "Commit what is staged");
            GIT_ITEM('A', "Amend the last commit");
            GIT_ITEM('d', "Discard the changes of the file");
            GIT_ITEM('i', "Add the file to .gitignore");
            GIT_ITEM('s', "Stash all changes");
            GIT_ITEM('e', "Open the file in the editor");
        }break;
        case 2:
        {
            GIT_ITEM(' ', "Check out");
            GIT_ITEM('n', "New branch");
            GIT_ITEM('R', "Rename the branch");
            GIT_ITEM('d', "Delete the branch or tag");
            GIT_ITEM('M', "Merge into the current branch");
            GIT_ITEM('r', "Rebase the current branch onto it");
            GIT_ITEM('[', "Previous list (branches, remotes, tags, worktrees)");
            GIT_ITEM(']', "Next list");
        }break;
        case 3:
        {
            if (!panel->in_commit){
                GIT_ITEM(' ', "Check out the commit");
                GIT_ITEM('n', "New branch from the commit");
                GIT_ITEM('r', "Reword");
                GIT_ITEM('d', "Drop");
                GIT_ITEM('s', "Squash into the commit before it");
                GIT_ITEM('f', "Fix up into the commit before it");
                GIT_ITEM('e', "Edit: stop the rebase at the commit");
                GIT_ITEM('g', "Reset the branch to the commit");
                GIT_ITEM('t', "Revert");
                GIT_ITEM('C', "Mark for a cherry-pick");
                GIT_ITEM('V', "Cherry-pick the marked commits here");
                GIT_ITEM('F', "Commit the staged changes as a fixup of it");
                GIT_ITEM('\r', "Show the files of the commit");
            }
        }break;
        case 4:
        {
            GIT_ITEM(' ', "Apply the stash");
            GIT_ITEM('g', "Pop the stash");
            GIT_ITEM('d', "Drop the stash");
        }break;
    }
    GIT_ITEM('/', "Filter this box");
    GIT_ITEM('f', "Fetch");
    GIT_ITEM('p', "Pull");
    GIT_ITEM('P', "Push");
    GIT_ITEM('m', "Continue or abort a merge or rebase");
    GIT_ITEM('z', "Undo the last move of the branch");
    #undef GIT_ITEM
    return(n);
}

function void
git_open_menu(Git_Panel *panel){
    if (panel->git.is_repo){
        panel->menu_open = true;
        panel->menu_cursor = 0;
    }
}

function void
git_draw_menu(Application_Links *app, Git_Panel *panel, Face_ID face, Rect_f32 region, f32 cell_w, f32 cell_h, i32 cols, i32 rows){
    Git_Menu_Item items[32];
    i32 count = git_menu_items(panel, items);
    Git_Cells c = git_draw_modal_frame(app, face, region, cell_w, cell_h, cols, rows, 64, count + 3, (char*)"Commands");
    i32 w = c.x1 - c.x0 - 2;
    i32 gutter = workspace_chrome_enabled() ? 1 : 0;
    Rect_f32 clip = draw_set_clip(app, git_cells_rect(region, cell_w, cell_h, c));
    for (i32 i = 0; i < count && c.y0 + 1 + i < c.y1 - 1; i += 1){
        f32 y = region.y0 + (c.y0 + 1 + i)*cell_h;
        f32 x = region.x0 + (c.x0 + 1)*cell_w;
        if (i == panel->menu_cursor){
            git_draw_row_background(app, Rf32(x - cell_w*0.5f, y, x + cell_w*(w + 0.5f), y + cell_h), true);
            if (gutter > 0){
                draw_selection_chevron(app, V2f32(x + cell_w*0.5f, y + cell_h*0.5f), fcolor_id(defcolor_pop1));
            }
        }
        x += gutter*cell_w;
        char key[8];
        if (items[i].key == ' '){ snprintf(key, sizeof(key), "space"); }
        else if (items[i].key == '\r'){ snprintf(key, sizeof(key), "Enter"); }
        else{ snprintf(key, sizeof(key), "%c", items[i].key); }
        git_draw_text(app, face, x, y, cell_w, 6, SCu8((u8*)key, cstring_length(key)), git_color_hash());
        git_draw_text(app, face, x + cell_w*6, y, cell_w, w - 6 - gutter, SCu8((u8*)items[i].label, cstring_length((char*)items[i].label)), git_color_text());
    }
    char *hint = (char*)"j k: move  Enter: do it  Esc: close";
    git_draw_text(app, face, region.x0 + (c.x0 + 1)*cell_w, region.y0 + (c.y1 - 1)*cell_h, cell_w, w,
                  SCu8((u8*)hint, cstring_length(hint)), git_color_dim());
    draw_set_clip(app, clip);
}

function void
git_switch_directory(Git_Panel *panel, char *path){
    if (panel->staging){
        git_staging_close(panel);
    }
    git_leave_commit(panel);
    free(panel->dir);
    panel->dir = strdup(path);
    for (i32 box = 0; box < GIT_BOX_COUNT; box += 1){
        panel->filter[box][0] = 0;
        panel->cursor[box] = 0;
        panel->scroll[box] = 0;
    }
    for (i32 tab = 0; tab < GIT_TAB_COUNT; tab += 1){
        panel->tab_cursor[tab] = 0;
        panel->tab_scroll[tab] = 0;
    }
    panel->copied_count = 0;
    panel->show_help = false;
    panel->main_dirty = true;
    git_panel_refresh(panel);
    git_panel_after |= GitAfter_HeadWorktree;
}

function void
git_panel_after_refresh(Git_Panel *panel, u32 after, i32 filter_box){
    if ((after & GitAfter_Filter) != 0){
        git_set_filter_done(panel, filter_box);
    }
    if ((after & GitAfter_HeadWorktree) != 0 && panel->branch_tab == GitTab_Worktrees){
        for (i32 i = 0; i < panel->git.worktree_count; i += 1){
            if (panel->git.worktrees[i].is_head){
                panel->cursor[2] = i;
            }
        }
    }
    if ((after & GitAfter_OpStopped) != 0 && panel->git.op != GitOp_None){
        char text[300];
        snprintf(text, sizeof(text), "The %s stopped. Fix the conflicts in the files, stage them, then press m", git_op_name(panel->git.op));
        git_say(panel, text);
    }
}

function void
git_worktree_switch(Git_Panel *panel){
    Git_Branch *worktree = git_selected_branch(panel);
    if (worktree == 0){
        return;
    }
    if (worktree->is_head){
        git_say(panel, (char*)"The panel is in that worktree already");
        return;
    }
    char path[1024];
    git_copy_name(worktree->name, path, sizeof(path));
    git_switch_directory(panel, path);
    git_say(panel, (char*)"Switched to the worktree");
}

function void
git_worktree_ask_remove(Git_Panel *panel, b32 force){
    Git_Branch *worktree = git_selected_branch(panel);
    if (worktree == 0){
        return;
    }
    if (worktree->is_head){
        git_say(panel, (char*)"The panel is in that worktree. Switch to another one first");
        return;
    }
    char path[1024];
    git_copy_name(worktree->name, path, sizeof(path));
    git_ask(panel, force ? GitConfirm_ForceRemoveWorktree : GitConfirm_RemoveWorktree,
            force ? "Remove the worktree and its folder, with changes that are not committed?" : "Remove the worktree and its folder?", path);
}

function void
git_worktree_new_prompt(Git_Panel *panel){
    git_open_name_prompt(panel, GitPrompt_NewWorktree, "New worktree: the folder (a new branch gets its name)", "", "../");
}

function b32
git_worktree_key(Git_Panel *panel, u8 key){
    switch (key){
        case ' ': case '\r': git_worktree_switch(panel); return(true);
        case 'n': git_worktree_new_prompt(panel); return(true);
        case 'd': git_worktree_ask_remove(panel, false); return(true);
        case 'D': git_worktree_ask_remove(panel, true); return(true);
        case 'M': case 'r': case 'R': return(true);
    }
    return(false);
}

function void
git_submodule_enter(Git_Panel *panel){
    Git_State *git = &panel->git;
    i32 index = panel->cursor[1];
    if (index < 0 || index >= git->submodule_count){
        return;
    }
    Git_Branch *module = &git->submodules[index];
    if (module->track.size > 0 && string_match(module->track, string_u8_litexpr("not initialized"))){
        git_say(panel, (char*)"Not initialized. Press u to fetch and check it out");
        return;
    }
    char path[1100];
    snprintf(path, sizeof(path), "%.*s/%.*s", string_expand(git->root), string_expand(module->name));
    git_switch_directory(panel, path);
    panel->files_tab = 0;
    git_panel_refresh(panel);
}

function void
git_submodule_update(Git_Panel *panel){
    Git_State *git = &panel->git;
    i32 index = panel->cursor[1];
    if (index < 0 || index >= git->submodule_count){
        return;
    }
    char path[1024];
    git_copy_name(git->submodules[index].name, path, sizeof(path));
    Git_Command c;
    git_cmd_submodule_update(&c, path);
    git_start_job(panel, &c, GitJob_Other);
}

function void
git_to_superproject(Git_Panel *panel){
    char path[1024];
    if (!panel->git.is_repo || !git_superproject(&panel->git, path, sizeof(path))){
        git_say(panel, (char*)"This repository is not a submodule");
        return;
    }
    git_switch_directory(panel, path);
    git_say(panel, (char*)"Back in the repository above");
}

function b32
git_submodule_key(Git_Panel *panel, u8 key){
    switch (key){
        case ' ': case '\r': git_submodule_enter(panel); return(true);
        case 'u': git_submodule_update(panel); return(true);
        case 'd': case 'e': case 'i': return(true);
    }
    return(false);
}

function void
git_text_key(Application_Links *app, View_ID view, Git_Panel *panel, u8 key){
    if (!panel->in_commit && !panel->staging){
        if (panel->focus == 2 && panel->branch_tab == GitTab_Worktrees && git_worktree_key(panel, key)){
            return;
        }
        if (panel->focus == 1 && panel->files_tab != 0 && git_submodule_key(panel, key)){
            return;
        }
    }
    switch (key){
        case '-': git_to_superproject(panel); break;
        case 'j': git_move_cursor(panel, 1); break;
        case 'k': git_move_cursor(panel, -1); break;
        case 'h': git_focus(panel, panel->focus - 1); break;
        case 'l': git_focus(panel, panel->focus + 1); break;
        case '[': if (panel->focus == 2){ git_set_tab(panel, panel->branch_tab - 1); } else if (panel->focus == 1){ git_set_files_tab(panel, panel->files_tab - 1); } else{ git_focus(panel, panel->focus - 1); } break;
        case ']': if (panel->focus == 2){ git_set_tab(panel, panel->branch_tab + 1); } else if (panel->focus == 1){ git_set_files_tab(panel, panel->files_tab + 1); } else{ git_focus(panel, panel->focus + 1); } break;
        case '1': case '2': case '3': case '4': case '5': git_focus(panel, key - '1'); break;
        case '<': git_move_cursor(panel, -1000000); break;
        case '>': git_move_cursor(panel, 1000000); break;
        case ' ':
        {
            if (panel->focus == 1){ git_toggle_stage(panel); }
            else if (panel->focus == 2){ git_checkout_selected(panel); }
            else if (panel->focus == 3 && !panel->in_commit){ git_checkout_commit(panel); }
            else if (panel->focus == 4){ git_stash_apply_selected(panel, false); }
        }break;
        case 'n':
        {
            if (panel->focus == 2){ git_new_branch_prompt(panel); }
            else if (panel->focus == 3 && !panel->in_commit){ git_new_branch_from_commit(panel); }
        }break;
        case 'M': if (panel->focus == 2){ git_ask_merge_or_rebase(panel, false); } break;
        case 'r':
        {
            if (panel->focus == 2){ git_ask_merge_or_rebase(panel, true); }
            else if (panel->focus == 3 && !panel->in_commit){ git_open_reword_prompt(panel); }
        }break;
        case 'f':
        {
            if (panel->focus == 3 && !panel->in_commit){ git_ask_history_edit(panel, GitConfirm_Fixup, "Fix up into the commit before it (its message stays)?"); }
            else{ git_fetch(panel); }
        }break;
        case 's':
        {
            if (panel->focus == 1){ git_open_stash_prompt(panel); }
            else if (panel->focus == 3 && !panel->in_commit){ git_ask_history_edit(panel, GitConfirm_Squash, "Squash into the commit before it?"); }
        }break;
        case 'g':
        {
            if (panel->focus == 3 && !panel->in_commit){ git_ask_reset(panel); }
            else if (panel->focus == 4){ git_stash_apply_selected(panel, true); }
        }break;
        case 't': if (panel->focus == 3 && !panel->in_commit){ Git_Commit *commit = git_selected_commit(panel); if (commit != 0){ git_ask_commit(panel, GitConfirm_Revert, "Revert the commit (a new commit that undoes it)?", commit); } } break;
        case 'C': if (panel->focus == 3 && !panel->in_commit){ git_toggle_copy(panel); } break;
        case 'V': if (panel->focus == 3 && !panel->in_commit){ git_paste_commits(panel); } break;
        case 'F': if (panel->focus == 3 && !panel->in_commit){ git_fixup_commit_prompt(panel); } break;
        case 'z': git_ask_undo(panel); break;
        case '/': git_open_filter_prompt(panel); break;
        case 'x': git_open_menu(panel); break;
        case '\r':
        {
            if (panel->focus == 1){ git_staging_open(panel); }
            else if (panel->focus == 3){ git_enter_commit(panel); }
        }break;
        case 'p': git_pull(panel); break;
        case 'P': git_push(panel); break;
        case 'm': git_ask_operation(panel); break;
        case 'a': if (panel->focus == 1){ git_toggle_stage_all(panel); } break;
        case 'd':
        {
            if (panel->focus == 1){ git_ask_discard(panel); }
            else if (panel->focus == 2){ git_ask_delete_branch(panel); }
            else if (panel->focus == 3 && !panel->in_commit){ git_ask_history_edit(panel, GitConfirm_Drop, "Drop the commit? Its changes are lost from the branch."); }
            else if (panel->focus == 4){ git_ask_stash_drop(panel); }
        }break;
        case 'c': if (panel->focus == 1){ git_open_commit_prompt(panel); } break;
        case 'A': if (panel->focus == 1){ git_ask_amend(panel); } break;
        case 'e':
        {
            if (panel->focus == 1){ git_open_selected_file(app, panel, view); }
            else if (panel->focus == 3 && !panel->in_commit){ git_edit_selected(panel); }
        }break;
        case 'i':
        {
            Git_File *file = (panel->focus == 1) ? git_selected_file(panel) : 0;
            if (file != 0){
                Git_Result result;
                git_op_ignore(&panel->git, file, &result);
                git_after_op(panel, &result);
            }
        }break;
        case 'R':
        {
            if (panel->focus == 2){
                git_rename_branch_prompt(panel);
            }
            else{
                git_panel_refresh(panel);
                git_say(panel, (char*)"Read the repository again");
            }
        }break;
        case '?':
        {
            panel->show_help = !panel->show_help;
            panel->main_dirty = true;
        }break;
        case 'q': git_close(app, panel); break;
    }
}

function b32
git_menu_input(Application_Links *app, View_ID view, Git_Panel *panel, User_Input *input){
    Input_Event *event = &input->event;
    Git_Menu_Item items[32];
    i32 count = git_menu_items(panel, items);
    switch (event->kind){
        case InputEventKind_KeyStroke:
        {
            Command_Map *map = mapping_get_map(&framework_mapping, vars_save_string_lit("keys_git"));
            if (map != 0){
                Command_Binding binding = map_get_binding_non_recursive(map, event);
                if (binding.custom != 0){
                    binding.custom(app);
                    return(true);
                }
            }
            if (has_modifier(&event->key.modifiers, KeyCode_Control) || has_modifier(&event->key.modifiers, KeyCode_Alt)){
                return(true);
            }
            switch (event->key.code){
                case KeyCode_Escape: panel->menu_open = false; break;
                case KeyCode_Up: panel->menu_cursor = Max(0, panel->menu_cursor - 1); break;
                case KeyCode_Down: panel->menu_cursor = Min(count - 1, panel->menu_cursor + 1); break;
                case KeyCode_Return:
                {
                    u8 key = items[clamp(0, panel->menu_cursor, count - 1)].key;
                    panel->menu_open = false;
                    git_text_key(app, view, panel, key);
                }break;
                default: leave_current_input_unhandled(app); break;
            }
            return(true);
        }break;
        case InputEventKind_TextInsert:
        {
            String_Const_u8 text = event->text.string;
            if (text.size == 1){
                switch (text.str[0]){
                    case 'j': panel->menu_cursor = Min(count - 1, panel->menu_cursor + 1); break;
                    case 'k': panel->menu_cursor = Max(0, panel->menu_cursor - 1); break;
                    case 'x': case 'q': panel->menu_open = false; break;
                }
            }
            return(true);
        }break;
        case InputEventKind_MouseWheel:
        {
            return(false);
        }break;
        default:
        break;
    }
    return(true);
}

function b32
git_handle_input(Application_Links *app, View_ID view, Git_Panel *panel, User_Input *input){
    Input_Event *event = &input->event;
    if (event->kind == InputEventKind_KeyStroke || event->kind == InputEventKind_TextInsert ||
        event->kind == InputEventKind_MouseButton){
        git_panel_refresh_finish(panel, true);
    }
    if (panel->prompt_kind != GitPrompt_None || panel->confirm_kind != GitConfirm_None){
        if (git_modal_input(app, panel, input)){
            return(true);
        }
    }
    if (panel->menu_open){
        if (git_menu_input(app, view, panel, input)){
            return(true);
        }
    }
    switch (event->kind){
        case InputEventKind_KeyStroke:
        {
            Command_Map *map = mapping_get_map(&framework_mapping, vars_save_string_lit("keys_git"));
            if (map != 0){
                Command_Binding binding = map_get_binding_non_recursive(map, event);
                if (binding.custom != 0){
                    binding.custom(app);
                    return(true);
                }
            }
            panel->message = SCu8();
            b32 control = has_modifier(&event->key.modifiers, KeyCode_Control);
            b32 alt = has_modifier(&event->key.modifiers, KeyCode_Alt);
            b32 shift = has_modifier(&event->key.modifiers, KeyCode_Shift);
            if (control && !alt && event->key.code == KeyCode_R){
                git_panel_refresh(panel);
                git_say(panel, (char*)"Read the repository again");
                return(true);
            }
            if (control && !alt && panel->focus == 3 && !panel->in_commit &&
                (event->key.code == KeyCode_J || event->key.code == KeyCode_K)){
                git_move_commit(panel, event->key.code == KeyCode_K);
                return(true);
            }
            if (control || alt){
                return(true);
            }
            if (panel->staging && git_staging_key(panel, event->key.code, shift)){
                return(true);
            }
            switch (event->key.code){
                case KeyCode_Up: git_move_cursor(panel, -1); return(true);
                case KeyCode_Down: git_move_cursor(panel, 1); return(true);
                case KeyCode_Left: git_focus(panel, panel->focus - 1); return(true);
                case KeyCode_Right: git_focus(panel, panel->focus + 1); return(true);
                case KeyCode_Tab:
                {
                    git_focus(panel, (panel->focus + (shift ? GIT_BOX_COUNT - 1 : 1)) % GIT_BOX_COUNT);
                    return(true);
                }break;
                case KeyCode_PageUp: git_scroll_main(panel, -Max(1, panel->main_page_rows - 1)); return(true);
                case KeyCode_PageDown: git_scroll_main(panel, Max(1, panel->main_page_rows - 1)); return(true);
                case KeyCode_Home: git_move_cursor(panel, -1000000); return(true);
                case KeyCode_End: git_move_cursor(panel, 1000000); return(true);
                case KeyCode_Return:
                {
                    if (panel->focus == 1){
                        git_staging_open(panel);
                    }
                    else if (panel->focus == 2 && panel->branch_tab == GitTab_Worktrees){
                        git_worktree_switch(panel);
                    }
                    else if (panel->focus == 3){
                        git_enter_commit(panel);
                    }
                    return(true);
                }break;
                case KeyCode_Escape:
                {
                    if (panel->in_commit){
                        git_leave_commit(panel);
                    }
                    else if (panel->focus >= 1 && panel->filter[panel->focus][0] != 0){
                        panel->filter[panel->focus][0] = 0;
                        git_set_filter(panel, panel->focus);
                    }
                    return(true);
                }break;
            }
            leave_current_input_unhandled(app);
            return(true);
        }break;

        case InputEventKind_TextInsert:
        {
            String_Const_u8 text = event->text.string;
            if (text.size != 1){
                return(true);
            }
            if (panel->staging){
                git_staging_text(panel, text.str[0]);
            }
            else{
                git_text_key(app, view, panel, text.str[0]);
            }
            return(true);
        }break;

        case InputEventKind_MouseWheel:
        {
            Mouse_State mouse = get_mouse_state(app);
            if (mouse.wheel == 0 || has_modifier(&event->mouse_wheel.modifiers, KeyCode_Control)){
                return(mouse.wheel == 0);
            }
            i32 row = 0;
            i32 box = git_box_at(panel, event->mouse_wheel.p, &row);
            i32 lines = (mouse.wheel > 0) ? 3 : -3;
            if (box == GIT_BOX_MAIN && panel->staging){
                git_staging_move(panel, lines);
            }
            else if (box == GIT_BOX_MAIN){
                git_scroll_main(panel, lines);
            }
            else if (panel->staging){
            }
            else if (box >= 1){
                if (box != panel->focus){
                    git_focus(panel, box);
                }
                git_move_cursor(panel, lines);
            }
            return(true);
        }break;

        case InputEventKind_MouseButton:
        {
            if (event->mouse.code == MouseCode_Left){
                i32 row = 0;
                i32 box = git_box_at(panel, event->mouse.p, &row);
                if (box >= 0 && box < GIT_BOX_COUNT){
                    git_focus(panel, box);
                    if (box >= 1 && row >= 0){
                        i32 index = panel->scroll[box] + row;
                        i32 count = git_box_count(panel, box);
                        if (index < count){
                            panel->cursor[box] = index;
                            panel->main_dirty = true;
                        }
                    }
                }
            }
            return(true);
        }break;

        case InputEventKind_MouseButtonRelease:
        case InputEventKind_MouseMove:
        {
            return(true);
        }break;

        default:
        break;
    }
    return(false);
}

function void
git_close(Application_Links *app, Git_Panel *panel){
    Buffer_ID buffer = panel->buffer;
    close_panel(app);
    buffer_kill(app, buffer, BufferKill_AlwaysKill);
}

function char*
git_directory_for_panel(Application_Links *app, Arena *arena){
    String_Const_u8 dir = {};
    View_ID view = get_active_view(app, Access_Always);
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
    String_Const_u8 file = push_buffer_file_name(app, arena, buffer);
    if (file.size > 0){
        dir = string_remove_front_of_path(file);
        if (dir.size > 1 && dir.str[dir.size - 1] == '/'){
            dir.size -= 1;
        }
    }
    if (dir.size == 0){
        dir = push_hot_directory(app, arena);
    }
    return((char*)push_string_copy(arena, dir).str);
}

function void
git_give_room(Application_Links *app, View_ID view){
    u64 percent = def_get_config_u64(app, vars_save_string_lit("git_panel_width_percent"));
    f32 ratio = (percent >= 30 && percent <= 95) ? (f32)percent*0.01f : 0.85f;
    Panel_ID panel = view_get_panel(app, view);
    for (i32 depth = 0; depth < 8 && panel != 0; depth += 1){
        Panel_ID parent = panel_get_parent(app, panel);
        if (parent == 0){
            break;
        }
        b32 is_min = (panel_get_child(app, parent, Side_Min) == panel);
        panel_set_split(app, parent, is_min ? PanelSplitKind_Ratio_Min : PanelSplitKind_Ratio_Max, ratio);
        panel = parent;
    }
}

CUSTOM_UI_COMMAND_SIG(git_open)
{
    Git_Panel *panel = &git_panel;
    View_ID active = get_active_view(app, Access_Always);
    if (git_panel_from_view(app, active) != 0){
        git_close(app, panel);
        return;
    }
    Scratch_Block scratch(app);
    if (!panel->in_use){
        Buffer_ID buffer = create_buffer(app, string_u8_litexpr("*git*"), BufferCreate_AlwaysNew);
        if (buffer == 0){
            print_message(app, str8_lit("git: could not make the buffer\n"));
            return;
        }
        buffer_set_setting(app, buffer, BufferSetting_ReadOnly, true);
        buffer_set_setting(app, buffer, BufferSetting_Unimportant, true);
        Managed_Scope scope = buffer_get_managed_scope(app, buffer);
        Command_Map_ID *map_id = scope_attachment(app, scope, buffer_map_id, Command_Map_ID);
        if (map_id != 0){
            *map_id = vars_save_string_lit("keys_git");
        }
        block_zero_struct(panel);
        panel->in_use = true;
        panel->buffer = buffer;
        panel->focus = 1;
    }
    free(panel->dir);
    panel->dir = strdup(git_directory_for_panel(app, scratch));
    git_read_config(app);
    git_panel_refresh(panel);
    panel->was_active = true;

    View_ID view = get_first_view_with_buffer(app, panel->buffer);
    if (view == 0){
        View_ID from = get_active_view(app, Access_Always);
        view = open_view(app, from, ViewSplit_Right);
        new_view_settings(app, view);
        view_set_buffer(app, view, panel->buffer, 0);
        git_give_room(app, view);
    }
    view_set_active(app, view);
    animate_in_n_milliseconds(app, 0);
}
