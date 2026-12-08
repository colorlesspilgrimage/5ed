// The git panel: drawing and keys. See 5ed_git.h and ROADMAP item 12. The pane is a buffer
// named *git* with no text; default_render_caller draws the boxes in its place and
// default_view_input_handler sends the keys here.

global char *git_box_names[GIT_BOX_COUNT] = { (char*)"Status", (char*)"Files", (char*)"Branches", (char*)"Commits", (char*)"Stash" };

////////////////////////////////
// Panel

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
    git_free(&panel->git);
    if (panel->text_ready){
        linalloc_clear(&panel->text_arena);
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
        case 1: return(git->file_count);
        case 2: return(git->branch_count);
        case 3: return(git->commit_count);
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

// Keeps the lines of the main box and the cursor of each box where they were after a refresh:
// a file is found again by its path.
function void
git_panel_refresh(Git_Panel *panel){
    String_Const_u8 file_path = {};
    char *kept_path = 0;
    if (panel->git.file_count > 0 && panel->cursor[1] < panel->git.file_count){
        file_path = panel->git.files[panel->cursor[1]].path;
        kept_path = strdup((char*)file_path.str);
    }
    char *kept_branch = 0;
    if (panel->cursor[2] < panel->git.branch_count){
        kept_branch = strdup((char*)panel->git.branches[panel->cursor[2]].name.str);
    }
    git_refresh(&panel->git, panel->dir);
    if (kept_path != 0){
        for (i32 i = 0; i < panel->git.file_count; i += 1){
            if (strcmp((char*)panel->git.files[i].path.str, kept_path) == 0){
                panel->cursor[1] = i;
                break;
            }
        }
    }
    if (kept_branch != 0){
        for (i32 i = 0; i < panel->git.branch_count; i += 1){
            if (strcmp((char*)panel->git.branches[i].name.str, kept_branch) == 0){
                panel->cursor[2] = i;
                break;
            }
        }
    }
    free(kept_path);
    free(kept_branch);
    git_clamp_cursors(panel);
    panel->main_dirty = true;
}

////////////////////////////////
// The main box text

function void
git_help_text(Arena *arena, String_Const_u8 *out){
    *out = push_u8_stringf(arena,
        "Keys of the git panel\n"
        "\n"
        "  j k, Down Up      move in the box\n"
        "  Tab, l, ], Right  next box      Shift+Tab, h, [, Left  previous box\n"
        "  1 2 3 4 5         go to Status, Files, Branches, Commits, Stash\n"
        "  PageDown PageUp   scroll the box on the right\n"
        "  < >, Home End     first and last line\n"
        "  Enter             open the selected file in the editor\n"
        "  R                 read the repository again\n"
        "  ?                 this text\n"
        "  q                 close the panel\n"
        "\n"
        "Alt+G opens the panel, and closes it when it is active.\n"
        "The panel reads the repository again each time you come back to it.\n");
}

// Cuts text into lines: tabs become spaces (stops of 4), carriage returns go, other control
// characters show as '?', so a line is drawn one column per character.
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
                break; // no line after the last new line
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

// Reads the text for the selected line of the focused box.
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
            }break;
            case 1:
            {
                if (index < git->file_count){
                    text = git_text_file(&scratch, git, &git->files[index]);
                }
                else{
                    text = string_u8_litexpr("Nothing to commit, the work tree is clean.\n");
                }
            }break;
            case 2:
            {
                if (index < git->branch_count){
                    text = git_text_branch(&scratch, git, &git->branches[index]);
                }
            }break;
            case 3:
            {
                if (index < git->commit_count){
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
    if (git_panel.in_use && git_panel.main_dirty){
        git_update_main(&git_panel);
        animate_in_n_milliseconds(app, 0);
    }
}

////////////////////////////////
// Layout

// The boxes in cells. Wide panels have a column of boxes on the left and the main box on the
// right. A narrow panel has the selected box on top and the main box under it.
function void
git_layout(Git_Panel *panel, i32 cols, i32 rows, Git_Cells *boxes){
    for (i32 b = 0; b <= GIT_BOX_COUNT; b += 1){
        boxes[b] = {0, 0, 0, 0};
    }
    i32 body = Max(1, rows - 1); // the last row is the key bar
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
    // Status is one line. The four lists share the rest, the selected one gets twice a share.
    i32 y = 0;
    boxes[0] = {0, 0, left, Min(2, body)};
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
    // The rest of the division goes to the last box, so the column is filled.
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

////////////////////////////////
// Colors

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

////////////////////////////////
// Drawing

// Draws as much of `text` as fits in max_cols columns, one column per character. Returns the
// columns used.
function i32
git_draw_text(Application_Links *app, Face_ID face, f32 x, f32 y, f32 cell_w, i32 max_cols,
              String_Const_u8 text, ARGB_Color color){
    if (max_cols <= 0 || text.size == 0){
        return(0);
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
git_draw_row_background(Application_Links *app, Rect_f32 rect, b32 focused_box){
    ARGB_Color color = fcolor_resolve(fcolor_id(focused_box ? defcolor_list_item_active : defcolor_list_item_hover));
    draw_rectangle(app, rect, 0.f, color);
}

// The text of one row of a box, drawn in pieces of different colors.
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
            Git_Piece pieces[4];
            i32 n = 0;
            pieces[n++] = {repo, text};
            pieces[n++] = {string_u8_litexpr(" -> "), dim};
            pieces[n++] = {head, git_color_staged()};
            if (git->has_ab && (git->ahead > 0 || git->behind > 0)){
                pieces[n++] = {push_u8_stringf(scratch, " (ahead %d, behind %d)", git->ahead, git->behind), git_color_hash()};
            }
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
        }break;
        case 1:
        {
            Git_File *file = &git->files[index];
            ARGB_Color x_color = (file->x != '.' && file->kind == GitFile_Tracked) ? git_color_staged() : git_color_unstaged();
            ARGB_Color y_color = git_color_unstaged();
            if (file->kind == GitFile_Conflict){
                x_color = git_color_hash();
                y_color = git_color_hash();
            }
            u8 xy[3] = { (u8)((file->x == '.') ? ' ' : file->x), (u8)((file->y == '.') ? ' ' : file->y), ' ' };
            String_Const_u8 path = file->path;
            if (file->orig.size > 0){
                path = push_u8_stringf(scratch, "%.*s -> %.*s", string_expand(file->orig), string_expand(file->path));
            }
            Git_Piece pieces[3] = {
                {SCu8(xy, 1), x_color},
                {SCu8(xy + 1, 2), y_color},
                {path, (file->kind == GitFile_Untracked) ? y_color : (git_file_has_unstaged(file) ? text : x_color)},
            };
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, 3);
        }break;
        case 2:
        {
            Git_Branch *branch = &git->branches[index];
            Git_Piece pieces[3];
            i32 n = 0;
            pieces[n++] = {branch->name, branch->is_head ? git_color_staged() : text};
            if (branch->track.size > 0){
                pieces[n++] = {push_u8_stringf(scratch, " (%.*s)", string_expand(branch->track)), git_color_hash()};
            }
            git_draw_pieces(app, face, x, y, cell_w, cols, pieces, n);
        }break;
        case 3:
        {
            Git_Commit *commit = &git->commits[index];
            Git_Piece pieces[4];
            i32 n = 0;
            pieces[n++] = {commit->short_hash, (commit->parent_count > 1) ? git_color_unstaged() : git_color_hash()};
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

    // The frame, with the title on its top line.
    Rect_f32 frame = Rf32(rect.x0 + 1.f, rect.y0 + cell_h*0.5f, rect.x1 - 1.f, rect.y1 - 1.f);
    if (rows > 1){
        // Four thin rectangles: the outline primitive draws only the corners of a large rectangle.
        draw_rectangle(app, Rf32(frame.x0, frame.y0, frame.x1, frame.y0 + 1.f), 0.f, line_color);
        draw_rectangle(app, Rf32(frame.x0, frame.y1 - 1.f, frame.x1, frame.y1), 0.f, line_color);
        draw_rectangle(app, Rf32(frame.x0, frame.y0, frame.x0 + 1.f, frame.y1), 0.f, line_color);
        draw_rectangle(app, Rf32(frame.x1 - 1.f, frame.y0, frame.x1, frame.y1), 0.f, line_color);
    }
    Scratch_Block scratch(app);
    String_Const_u8 title;
    if (box == GIT_BOX_MAIN){
        title = panel->show_help ? string_u8_litexpr("Help") : string_u8_litexpr("Main");
        if (!panel->show_help){
            switch (panel->focus){
                case 0: title = string_u8_litexpr("Status"); break;
                case 1: title = string_u8_litexpr("Diff"); break;
                case 2: title = string_u8_litexpr("Log"); break;
                case 3: title = string_u8_litexpr("Commit"); break;
                case 4: title = string_u8_litexpr("Stash"); break;
            }
        }
    }
    else{
        i32 count = git_box_count(panel, box);
        if (box >= 1 && count > 0){
            title = push_u8_stringf(scratch, "[%d]-%s %d of %d", box + 1, git_box_names[box], panel->cursor[box] + 1, count);
        }
        else{
            title = push_u8_stringf(scratch, "[%d]-%s", box + 1, git_box_names[box]);
        }
    }
    {
        String_Const_u8 label = push_u8_stringf(scratch, " %.*s ", string_expand(title));
        i32 label_cols = (i32)label.size;
        label_cols = Min(label_cols, cols - 2);
        Rect_f32 label_rect = Rf32(rect.x0 + cell_w, rect.y0, rect.x0 + cell_w*(1 + label_cols), rect.y0 + cell_h);
        draw_rectangle(app, label_rect, 0.f, fcolor_resolve(fcolor_id(defcolor_back)));
        git_draw_text(app, face, label_rect.x0, rect.y0, cell_w, label_cols, label,
                      focused ? git_color_title() : git_color_dim());
    }

    // The lines, below the title.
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
            git_draw_text(app, face, x, y0 + r*cell_h, cell_w, text_cols, line, color);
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
    for (i32 r = 0; r < content_rows; r += 1){
        i32 index = scroll + r;
        if (index >= count){
            break;
        }
        f32 y = y0 + r*cell_h;
        if (index == cursor){
            git_draw_row_background(app, Rf32(rect.x0 + 2.f, y, rect.x1 - 2.f, y + cell_h), focused);
        }
        git_draw_box_row(app, panel, face, box, index, x, y, cell_w, text_cols);
    }
    draw_set_clip(app, clip_prev);
}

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

    // Coming back to the panel: the repository may have changed while the user was elsewhere.
    if (is_active_view && !panel->was_active){
        git_panel_refresh(panel);
    }
    panel->was_active = is_active_view;

    Rect_f32 prev_clip = draw_set_clip(app, region);
    draw_rectangle(app, region, 0.f, fcolor_resolve(fcolor_id(defcolor_back)));

    git_layout(panel, cols, rows, panel->boxes);
    for (i32 box = 0; box < GIT_BOX_COUNT; box += 1){
        git_draw_box(app, panel, face_id, metrics, region, box, box == panel->focus && is_active_view);
    }
    git_draw_box(app, panel, face_id, metrics, region, GIT_BOX_MAIN, false);

    // The bar at the bottom: the keys, or the message.
    {
        Rect_f32 bar = Rf32(region.x0, region.y0 + (rows - 1)*cell_h, region.x1, region.y0 + rows*cell_h);
        draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
        Scratch_Block scratch(app);
        String_Const_u8 text;
        if (panel->message.size > 0){
            text = panel->message;
        }
        else if (!panel->git.is_repo){
            text = string_u8_litexpr("q: close  R: read again");
        }
        else if (panel->focus == 1){
            text = string_u8_litexpr("j k: move  Enter: open file  Tab: next box  PgUp PgDn: scroll  R: refresh  ?: keys  q: close");
        }
        else{
            text = string_u8_litexpr("j k: move  Tab: next box  1-5: go to box  PgUp PgDn: scroll  R: refresh  ?: keys  q: close");
        }
        git_draw_text(app, face_id, bar.x0 + cell_w*0.5f, bar.y0, cell_w, cols - 1, text, fcolor_resolve(fcolor_id(defcolor_base)));
    }
    draw_set_clip(app, prev_clip);
}

////////////////////////////////
// Input

function void
git_focus(Git_Panel *panel, i32 box){
    box = clamp(0, box, GIT_BOX_COUNT - 1);
    if (box != panel->focus || panel->show_help){
        panel->focus = box;
        panel->show_help = false;
        panel->main_dirty = true;
    }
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
    if (panel->focus != 1 || index >= git->file_count){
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
                *row = cy - c.y0 - 1; // the title is row -1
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

function void git_close(Application_Links *app, Git_Panel *panel);

function b32
git_handle_input(Application_Links *app, View_ID view, Git_Panel *panel, User_Input *input){
    Input_Event *event = &input->event;
    switch (event->kind){
        case InputEventKind_KeyStroke:
        {
            // The chords of the git map are for 5ed.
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
            if (control || alt){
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
                case KeyCode_Return: git_open_selected_file(app, panel, view); return(true);
                case KeyCode_Escape: return(true);
            }
            // A printable key: the text comes next, as a text event.
            leave_current_input_unhandled(app);
            return(true);
        }break;

        case InputEventKind_TextInsert:
        {
            String_Const_u8 text = event->text.string;
            if (text.size != 1){
                return(true);
            }
            switch (text.str[0]){
                case 'j': git_move_cursor(panel, 1); break;
                case 'k': git_move_cursor(panel, -1); break;
                case 'h': case '[': git_focus(panel, panel->focus - 1); break;
                case 'l': case ']': git_focus(panel, panel->focus + 1); break;
                case '1': case '2': case '3': case '4': case '5': git_focus(panel, text.str[0] - '1'); break;
                case '<': git_move_cursor(panel, -1000000); break;
                case '>': git_move_cursor(panel, 1000000); break;
                case 'R':
                {
                    git_panel_refresh(panel);
                    git_say(panel, (char*)"Read the repository again");
                }break;
                case '?':
                {
                    panel->show_help = !panel->show_help;
                    panel->main_dirty = true;
                }break;
                case 'q': git_close(app, panel); break;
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
            if (box == GIT_BOX_MAIN){
                git_scroll_main(panel, lines);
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

////////////////////////////////
// Commands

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

// The panel needs room for its boxes: each split from the panel up to the window gives it most
// of the space.
function void
git_give_room(Application_Links *app, View_ID view){
    Panel_ID panel = view_get_panel(app, view);
    for (i32 depth = 0; depth < 8 && panel != 0; depth += 1){
        Panel_ID parent = panel_get_parent(app, panel);
        if (parent == 0){
            break;
        }
        b32 is_min = (panel_get_child(app, parent, Side_Min) == panel);
        panel_set_split(app, parent, is_min ? PanelSplitKind_Ratio_Min : PanelSplitKind_Ratio_Max, 0.85f);
        panel = parent;
    }
}

CUSTOM_UI_COMMAND_SIG(git_open)
{
    Git_Panel *panel = &git_panel;
    // Active already: close it. Alt+G opens and closes the panel.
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
