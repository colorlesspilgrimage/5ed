function Agent_Session*
agent_session_from_buffer(Buffer_ID buffer){
    Agent_Session *result = 0;
    if (buffer != 0){
        for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
            if (agent_sessions[i].in_use && agent_sessions[i].buffer == buffer){
                result = &agent_sessions[i];
                break;
            }
        }
    }
    return(result);
}

function Agent_Session*
agent_session_from_view(Application_Links *app, View_ID view){
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
    return(agent_session_from_buffer(buffer));
}

function Agent_Session*
agent_session_from_name(String_Const_u8 name){
    Agent_Session *result = 0;
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        Agent_Session *session = &agent_sessions[i];
        if (session->in_use && string_match(SCu8(session->name), name)){
            result = session;
            break;
        }
    }
    return(result);
}

function char*
agent_copy_cstring(String_Const_u8 string){
    char *result = (char*)malloc(string.size + 1);
    block_copy(result, string.str, string.size);
    result[string.size] = 0;
    return(result);
}

function void
agent_free_string_list(char **list){
    if (list != 0){
        for (i32 i = 0; list[i] != 0; i += 1){
            free(list[i]);
        }
        free(list);
    }
}

function void
agent_stop_program(Agent_Session *session){
    system_dirwatch_close(&session->watch);
    session->watch_tried = false;
    session->mouse_button = 0;
    if (session->started){
        system_pty_close(&session->pty);
        session->started = false;
    }
}

function void
agent_release_session(Agent_Session *session){
    agent_stop_program(session);
    if (session->term_ready){
        term_free(&session->term);
    }
    free(session->command);
    agent_free_string_list(session->args);
    agent_free_string_list(session->env);
    free(session->cwd);
    free(session->queue);
    for (i32 i = 0; i < session->touched_count; i += 1){
        free(session->touched[i]);
    }
    block_zero_struct(session);
}

function void
agent_buffer_ended(Buffer_ID buffer){
    Agent_Session *session = agent_session_from_buffer(buffer);
    if (session != 0){
        agent_release_session(session);
    }
}

function Variable_Handle
agent_config_list(void){
    Variable_Handle def_config = vars_read_key(vars_get_root(), vars_save_string_lit("def_config"));
    return(vars_read_key(def_config, vars_save_string_lit("agents")));
}

function i32
agent_config_count(void){
    i32 count = 0;
    Variable_Handle list = agent_config_list();
    for (Variable_Handle node = vars_first_child(list);
         !vars_is_nil(node);
         node = vars_next_sibling(node)){
        count += 1;
    }
    return(count);
}

function Variable_Handle
agent_config_by_index(i32 index){
    Variable_Handle list = agent_config_list();
    Variable_Handle node = vars_first_child(list);
    for (i32 i = 0; i < index && !vars_is_nil(node); i += 1){
        node = vars_next_sibling(node);
    }
    return(node);
}

function Variable_Handle
agent_config_by_name(Arena *scratch, String_Const_u8 name){
    Variable_Handle list = agent_config_list();
    for (Variable_Handle node = vars_first_child(list);
         !vars_is_nil(node);
         node = vars_next_sibling(node)){
        if (string_match(vars_key_from_var(scratch, node), name)){
            return(node);
        }
    }
    return(vars_get_nil());
}

function String_Const_u8
agent_config_string(Arena *arena, Variable_Handle agent, const char *key){
    Variable_Handle var = vars_read_key(agent, vars_save_string(SCu8(key)));
    String_Const_u8 result = {};
    if (!vars_is_nil(var)){
        result = vars_string_from_var(arena, var);
    }
    return(result);
}

function String_Const_u8
agent_working_directory(Application_Links *app, Arena *arena, String_Const_u8 cwd){
    String_Const_u8 base = {};
    Variable_Handle prj_var = vars_read_key(vars_get_root(), vars_save_string_lit("prj_config"));
    if (!vars_is_nil(prj_var)){
        base = prj_path_from_project(arena, prj_var);
    }
    if (base.size == 0){
        base = push_hot_directory(app, arena);
    }
    String_Const_u8 result = base;
    if (cwd.size > 0){
        if (cwd.str[0] == '/'){
            result = cwd;
        }
        else{
            result = push_u8_stringf(arena, "%.*s/%.*s", string_expand(base), string_expand(cwd));
        }
    }
    return(result);
}

function b32
agent_fill_from_config(Application_Links *app, Agent_Session *session, Variable_Handle agent){
    Scratch_Block scratch(app);
    String_Const_u8 command = agent_config_string(scratch, agent, "command");
    if (command.size == 0){
        return(false);
    }
    session->command = agent_copy_cstring(command);

    i32 arg_count = 0;
    Variable_Handle args_var = vars_read_key(agent, vars_save_string_lit("args"));
    for (Variable_Handle node = vars_first_child(args_var); !vars_is_nil(node); node = vars_next_sibling(node)){
        arg_count += 1;
    }
    session->args = (char**)calloc(arg_count + 2, sizeof(char*));
    session->args[0] = agent_copy_cstring(command);
    i32 at = 1;
    for (Variable_Handle node = vars_first_child(args_var); !vars_is_nil(node); node = vars_next_sibling(node)){
        session->args[at] = agent_copy_cstring(vars_string_from_var(scratch, node));
        at += 1;
    }

    i32 env_count = 0;
    Variable_Handle env_var = vars_read_key(agent, vars_save_string_lit("env"));
    for (Variable_Handle node = vars_first_child(env_var); !vars_is_nil(node); node = vars_next_sibling(node)){
        env_count += 1;
    }
    session->env = (char**)calloc(env_count + 1, sizeof(char*));
    at = 0;
    for (Variable_Handle node = vars_first_child(env_var); !vars_is_nil(node); node = vars_next_sibling(node)){
        String_Const_u8 line = push_u8_stringf(scratch, "%.*s=%.*s",
                                               string_expand(vars_key_from_var(scratch, node)),
                                               string_expand(vars_string_from_var(scratch, node)));
        session->env[at] = agent_copy_cstring(line);
        at += 1;
    }

    String_Const_u8 cwd = agent_config_string(scratch, agent, "cwd");
    session->cwd = agent_copy_cstring(agent_working_directory(app, scratch, cwd));
    return(true);
}

global b32 agent_follow = false;
global b32 agent_follow_ready = false;
global View_ID agent_editor_view = 0;

function b32
agent_any_running(void){
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        if (agent_sessions[i].in_use && agent_sessions[i].started){
            return(true);
        }
    }
    return(false);
}

function b32
agent_is_special_pane(Application_Links *app, View_ID view){
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
    return(agent_session_from_buffer(buffer) != 0 || (git_panel.in_use && git_panel.buffer == buffer));
}

function void
agent_follow_init(void){
    if (!agent_follow_ready){
        agent_follow = def_get_config_b32(vars_save_string_lit("agent_follow_edits"));
        agent_follow_ready = true;
    }
}

function b32
agent_follow_is_on(void){
    agent_follow_init();
    return(agent_follow != 0);
}

function void
agent_track_editor_view(Application_Links *app){
    agent_follow_init();
    View_ID active = get_active_view(app, Access_Always);
    if (active != 0 && !view_get_is_passive(app, active) && !agent_is_special_pane(app, active)){
        agent_editor_view = active;
    }
}

function View_ID
agent_find_editor_view(Application_Links *app){
    View_ID view = agent_editor_view;
    if (view == 0 || api_view(app, view) == 0 || agent_is_special_pane(app, view)){
        view = 0;
        for (View_ID it = get_view_next(app, 0, Access_Always); it != 0; it = get_view_next(app, it, Access_Always)){
            if (!view_get_is_passive(app, it) && !agent_is_special_pane(app, it)){
                view = it;
                break;
            }
        }
    }
    return(view);
}

function i32
agent_cursor_kind_of(String_Const_u8 text){
    i32 kind = AgentCursor_Other;
    if (string_find_first(text, string_u8_litexpr("claude"), StringMatch_CaseInsensitive) < text.size){
        kind = AgentCursor_Claude;
    }
    else if (string_find_first(text, string_u8_litexpr("codex"), StringMatch_CaseInsensitive) < text.size){
        kind = AgentCursor_Codex;
    }
    return(kind);
}

// The name of the agent decides; its command only when the name says nothing.
function i32
agent_session_cursor_kind(Agent_Session *session){
    i32 kind = agent_cursor_kind_of(SCu8((u8*)session->name, cstring_length(session->name)));
    if (kind == AgentCursor_Other && session->command != 0){
        kind = agent_cursor_kind_of(SCu8((u8*)session->command, cstring_length(session->command)));
    }
    return(kind);
}

// An agent is working while its pane has printed something in the last 1.5 seconds.
function b32
agent_session_is_working(Agent_Session *session){
    return(session->in_use && session->started &&
           system_now_time() - session->last_output_us < AGENT_WORKING_US);
}

// Whether the screen of the pane shows name, as Claude Code's "Update(demo.c)"
// or a patch from Codex does when the agent edits a file.
function b32
agent_session_mentions(Agent_Session *session, String_Const_u8 name){
    if (!session->term_ready || name.size == 0){
        return(false);
    }
    Term *term = &session->term;
    Term_Screen *screen = term->using_alt ? &term->alt_screen : &term->main_screen;
    if (screen->rows == 0 || term->cols <= 0){
        return(false);
    }
    u8 line[1024];
    i32 cols = Min(term->cols, (i32)sizeof(line));
    for (i32 y = 0; y < term->rows; y += 1){
        Term_Cell *row = screen->rows[y];
        if (row == 0){
            continue;
        }
        for (i32 x = 0; x < cols; x += 1){
            u32 ch = row[x].ch;
            line[x] = (ch >= 32 && ch < 127) ? (u8)ch : (u8)' ';
        }
        if (string_find_first(SCu8(line, cols), name) < (u64)cols){
            return(true);
        }
    }
    return(false);
}

// Which agent made an edit to file_name: one whose pane shows the name of the
// file, then one whose directory holds the file, then the one that printed last.
function Agent_Session*
agent_typing_pick(String_Const_u8 file_name){
    String_Const_u8 base = string_front_of_path(file_name);
    Agent_Session *best = 0;
    i32 best_score = -1;
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        Agent_Session *session = &agent_sessions[i];
        if (!session->in_use || !session->started){
            continue;
        }
        i32 score = 0;
        if (agent_session_mentions(session, base)){
            score += 2;
        }
        if (session->cwd != 0 && file_name.size > 0){
            String_Const_u8 cwd = SCu8((u8*)session->cwd, cstring_length(session->cwd));
            if (cwd.size > 0 && string_match(string_prefix(file_name, cwd.size), cwd)){
                score += 1;
            }
        }
        if (score > best_score || (score == best_score && session->last_output_us > best->last_output_us)){
            best = session;
            best_score = score;
        }
    }
    return(best);
}

function void
agent_typing_move_cursor(Application_Links *app, i64 pos){
    if (api_view(app, agent_typing.view) == 0){
        return;
    }
    i64 size = buffer_get_size(app, agent_typing.buffer);
    pos = clamp(0, pos, size);
    view_set_cursor_and_preferred_x(app, agent_typing.view, seek_pos(pos));
    Buffer_Scroll scroll = view_get_buffer_scroll(app, agent_typing.view);
    view_set_buffer_scroll(app, agent_typing.view, scroll, SetBufferScroll_SnapCursorIntoView);
}

function void
agent_typing_finish(Application_Links *app){
    if (agent_typing.active){
        agent_typing.active = false;
        agent_typing.erasing = false;
        free(agent_typing.deleted);
        agent_typing.deleted = 0;
        agent_typing.deleted_len = 0;
        agent_typing_move_cursor(app, agent_typing.end);
    }
}

function b32
agent_typing_hides(Buffer_ID buffer, Range_i64 *range_out){
    if (agent_typing.active && agent_typing.buffer == buffer){
        i64 at = agent_typing.erasing ? agent_typing.start : (i64)agent_typing.reveal;
        if (at < agent_typing.end){
            *range_out = Ii64(at, agent_typing.end);
            return(true);
        }
    }
    return(false);
}

function b32
agent_typing_ghost(Buffer_ID buffer, String_Const_u8 *text_out, i64 *pos_out){
    if (agent_typing.active && agent_typing.erasing && agent_typing.buffer == buffer){
        i64 left = agent_typing.deleted_len - (i64)agent_typing.erase;
        left = clamp(0, left, agent_typing.deleted_len);
        // Do not cut a UTF-8 character in half.
        while (left > 0 && left < agent_typing.deleted_len &&
               (((u8)agent_typing.deleted[left]) & 0xc0) == 0x80){
            left -= 1;
        }
        *text_out = SCu8((u8*)agent_typing.deleted, left);
        *pos_out = agent_typing.start;
        return(true);
    }
    return(false);
}

// Follow mode plays an edit at a pace you can read: new text at 80 characters
// a second, removed text at 120, faster for a long edit so that new text never
// takes more than 3 seconds and removed text never more than 2.
#define AGENT_TYPE_CPS 80.f
#define AGENT_TYPE_MAX_S 3.f
#define AGENT_ERASE_CPS 120.f
#define AGENT_ERASE_MAX_S 2.f
// Each new character fades in over this many seconds.
#define AGENT_TYPE_FADE_S 0.15f

function f32
agent_typing_speed(i64 len){
    return(Max(AGENT_TYPE_CPS, (f32)len/AGENT_TYPE_MAX_S));
}

function f32
agent_erase_speed(i64 len){
    return(Max(AGENT_ERASE_CPS, (f32)len/AGENT_ERASE_MAX_S));
}

// How far character offset in the new text has faded in, from 0 to 1.
function f32
agent_typing_alpha(i64 offset){
    f32 shown_at = (f32)offset/agent_typing.speed;
    f32 t = (agent_typing.elapsed - shown_at)/AGENT_TYPE_FADE_S;
    t = clamp(0.f, t, 1.f);
    return(t*t*(3.f - 2.f*t));
}

function void
agent_typing_paint(Application_Links *app, Text_Layout_ID layout, Buffer_ID buffer){
    Range_i64 hidden = {};
    if (agent_typing_hides(buffer, &hidden)){
        paint_text_color(app, layout, hidden, 0x00000000);
    }
    if (!agent_typing.active || agent_typing.erasing || agent_typing.buffer != buffer){
        return;
    }
    ARGB_Color clear = finalize_color(defcolor_back, 0) & 0x00FFFFFF;
    i64 reveal = Min((i64)agent_typing.reveal, agent_typing.end);
    f32 fading_from = (agent_typing.elapsed - AGENT_TYPE_FADE_S)*agent_typing.speed;
    i64 first = Max(agent_typing.start, agent_typing.start + (i64)fading_from);
    Range_i64 visible = text_layout_get_visible_range(app, layout);
    first = Max(first, visible.min);
    i64 last = Min(reveal, visible.max);
    for (i64 pos = first; pos < last; pos += 1){
        f32 alpha = agent_typing_alpha(pos - agent_typing.start);
        if (alpha < 1.f){
            paint_text_color_blend(app, layout, Ii64(pos, pos + 1), clear, 1.f - alpha);
        }
    }
}

function void
agent_typing_step(Application_Links *app, f32 dt){
    if (!agent_typing.active){
        return;
    }
    if (agent_typing.erasing){
        agent_typing.erase += agent_erase_speed(agent_typing.deleted_len)*dt;
        if ((i64)agent_typing.erase >= agent_typing.deleted_len){
            agent_typing.erasing = false;
            if (agent_typing.end <= agent_typing.start){
                agent_typing_finish(app);
            }
        }
        if (agent_typing.active){
            agent_typing_move_cursor(app, agent_typing.start);
            animate_in_n_milliseconds(app, 0);
        }
        return;
    }
    if (agent_typing.speed <= 0.f){
        agent_typing.speed = agent_typing_speed(agent_typing.end - agent_typing.start);
    }
    agent_typing.elapsed += dt;
    f32 len = (f32)(agent_typing.end - agent_typing.start);
    agent_typing.reveal = Min((f32)agent_typing.start + agent_typing.elapsed*agent_typing.speed,
                              (f32)agent_typing.end);
    // Keep going until the last character has faded in.
    if (agent_typing.elapsed >= len/agent_typing.speed + AGENT_TYPE_FADE_S){
        agent_typing_finish(app);
    }
    else{
        agent_typing_move_cursor(app, (i64)agent_typing.reveal);
        animate_in_n_milliseconds(app, 0);
    }
}

#define AGENT_SNAPSHOT_MAX KB(4096)
global u8 *agent_snapshot = 0;
global i64 agent_snapshot_size = 0;
global Buffer_ID agent_snapshot_buffer = 0;

// Called before a reload, so that follow mode can show the text the reload removes.
function void
agent_follow_snapshot(Application_Links *app, Buffer_ID buffer){
    free(agent_snapshot);
    agent_snapshot = 0;
    agent_snapshot_size = 0;
    agent_snapshot_buffer = 0;
    agent_follow_init();
    if (agent_follow && agent_any_running()){
        i64 size = buffer_get_size(app, buffer);
        if (size > 0 && size <= AGENT_SNAPSHOT_MAX){
            agent_snapshot = (u8*)malloc((size_t)size);
            if (agent_snapshot != 0 && buffer_read_range(app, buffer, Ii64(0, size), agent_snapshot)){
                agent_snapshot_size = size;
                agent_snapshot_buffer = buffer;
            }
            else{
                free(agent_snapshot);
                agent_snapshot = 0;
            }
        }
    }
}

// A pure insertion or deletion of len bytes at pos in text can slide while the
// byte it gives up equals the byte it takes on, and the result is the same text.
// Slide it to start a line when that is in reach, so the edit plays line by line
// rather than from the middle of a word.
function i64
agent_align_edit(u8 *text, i64 size, i64 pos, i64 len){
    if (len <= 0 || (pos == 0 || text[pos - 1] == '\n')){
        return(pos);
    }
    i64 best = pos;
    i64 best_distance = max_i64;
    for (i64 p = pos; p > 0 && text[p - 1] == text[p + len - 1]; p -= 1){
        i64 q = p - 1;
        if ((q == 0 || text[q - 1] == '\n') && pos - q < best_distance){
            best = q;
            best_distance = pos - q;
            break;
        }
    }
    for (i64 p = pos; p + len < size && text[p] == text[p + len]; p += 1){
        i64 q = p + 1;
        if (text[q - 1] == '\n' && q - pos < best_distance){
            best = q;
            best_distance = q - pos;
            break;
        }
    }
    return(best);
}

function void
agent_follow_to(Application_Links *app, Buffer_ID buffer, Range_i64 changed){
    b32 have_snapshot = (agent_snapshot != 0 && agent_snapshot_buffer == buffer);
    if (agent_follow && agent_any_running()){
        agent_typing_finish(app);
        View_ID view = agent_find_editor_view(app);
        if (view != 0){
            if (view_get_buffer(app, view, Access_Always) != buffer){
                view_set_buffer(app, view, buffer, 0);
            }
            i64 size = buffer_get_size(app, buffer);
            i64 lo = clamp(0, Min(changed.min, changed.max), size);
            i64 hi = clamp(0, Max(changed.min, changed.max), size);
            // The reload kept everything before lo and after hi, so the old text it
            // replaced runs from lo for (hi - lo) + (old size - new size) bytes.
            i64 deleted_len = 0;
            if (have_snapshot){
                deleted_len = (hi - lo) + (agent_snapshot_size - size);
                if (deleted_len < 0 || lo + deleted_len > agent_snapshot_size){
                    deleted_len = 0;
                }
            }
            if (deleted_len > 0 && hi == lo){
                lo = agent_align_edit(agent_snapshot, agent_snapshot_size, lo, deleted_len);
                hi = lo;
            }
            else if (deleted_len == 0 && hi > lo && size <= AGENT_SNAPSHOT_MAX){
                Scratch_Block scratch(app);
                u8 *text = push_array(scratch, u8, size);
                if (buffer_read_range(app, buffer, Ii64(0, size), text)){
                    i64 len = hi - lo;
                    lo = agent_align_edit(text, size, lo, len);
                    hi = lo + len;
                }
            }
            Scratch_Block scratch(app);
            Agent_Session *who = agent_typing_pick(push_buffer_file_name(app, scratch, buffer));
            if ((hi > lo || deleted_len > 0) && who != 0){
                block_zero_struct(&agent_typing);
                agent_typing.active = true;
                agent_typing.buffer = buffer;
                agent_typing.view = view;
                agent_typing.start = lo;
                agent_typing.end = hi;
                agent_typing.reveal = (f32)lo;
                agent_typing.kind = agent_session_cursor_kind(who);
                snprintf(agent_typing.agent_name, sizeof(agent_typing.agent_name), "%s", who->name);
                if (deleted_len > 0){
                    agent_typing.deleted = (char*)malloc((size_t)deleted_len);
                    if (agent_typing.deleted != 0){
                        block_copy(agent_typing.deleted, agent_snapshot + lo, deleted_len);
                        agent_typing.deleted_len = deleted_len;
                        agent_typing.erasing = true;
                    }
                }
                if (!agent_typing.erasing && hi <= lo){
                    agent_typing.active = false;
                }
                agent_typing_move_cursor(app, agent_typing.active ? lo : hi);
                animate_in_n_milliseconds(app, 0);
            }
            else{
                view_set_cursor_and_preferred_x(app, view, seek_pos(hi));
                Buffer_Scroll scroll = view_get_buffer_scroll(app, view);
                view_set_buffer_scroll(app, view, scroll, SetBufferScroll_SnapCursorIntoView);
            }
        }
    }
    if (have_snapshot){
        free(agent_snapshot);
        agent_snapshot = 0;
        agent_snapshot_size = 0;
        agent_snapshot_buffer = 0;
    }
}

function void
agent_editor_input(Application_Links *app, User_Input *input){
    if (agent_follow && agent_any_running()){
        Input_Event_Kind kind = input->event.kind;
        if (kind == InputEventKind_KeyStroke || kind == InputEventKind_TextInsert ||
            kind == InputEventKind_MouseButton){
            agent_typing_finish(app);
            agent_follow = false;
            print_message(app, str8_lit("agent: follow is off because you used the editor panel. agent_follow_toggle turns it on again.\n"));
        }
    }
}

CUSTOM_COMMAND_SIG(agent_follow_toggle)
{
    agent_track_editor_view(app);
    agent_follow = !agent_follow;
    if (agent_follow){
        print_message(app, string_u8_litexpr("agent: follow is on. The editor panel shows the file the agent changed last.\n"));
    }
    else{
        print_message(app, string_u8_litexpr("agent: follow is off.\n"));
    }
}

function void
agent_send(Agent_Session *session, u8 *data, u64 size){
    if (size == 0 || !session->started || session->exited){
        return;
    }
    u64 taken = 0;
    if (session->queue_size == 0){
        taken = system_pty_write(&session->pty, data, (u32)Min(size, (u64)max_u32));
    }
    if (taken < size){
        u64 rest = size - taken;
        if (session->queue_size + rest > session->queue_cap){
            u64 cap = Max(session->queue_cap*2, session->queue_size + rest + 4096);
            session->queue = (u8*)realloc(session->queue, cap);
            session->queue_cap = cap;
        }
        block_copy(session->queue + session->queue_size, data + taken, rest);
        session->queue_size += rest;
    }
}

function void
agent_send_text(Agent_Session *session, String_Const_u8 text){
    agent_send(session, text.str, text.size);
}

function void
agent_flush_queue(Agent_Session *session){
    if (session->queue_size > 0 && session->started && !session->exited){
        u64 taken = system_pty_write(&session->pty, session->queue, (u32)Min(session->queue_size, (u64)max_u32));
        if (taken > 0){
            session->queue_size -= taken;
            block_copy(session->queue, session->queue + taken, session->queue_size);
        }
    }
}

function void
agent_note(Agent_Session *session, const char *text){
    term_feed(&session->term, (u8*)text, cstring_length(text));
}

function void
agent_start_program(Agent_Session *session, i32 cols, i32 rows){
    if (session->term_ready){
        term_free(&session->term);
    }
    term_init(&session->term, cols, rows, AGENT_SCROLLBACK_LINES);
    session->term_ready = true;
    session->scroll = 0;
    session->queue_size = 0;
    session->exited = false;
    session->watch_tried = false;
    session->watch_told = false;
    session->sel_active = false;
    session->sel_dragging = false;
    session->mouse_button = 0;
    if (system_pty_open(session->cwd, session->args, session->env, cols, rows, &session->pty)){
        session->started = true;
    }
    else{
        session->started = false;
        session->exited = true;
        agent_note(session, "5ed: could not open a pseudo terminal\r\n");
    }
}

function void
agent_open_touched(Application_Links *app, Agent_Session *session){
    if (!session->watch.active){
        if (session->watch_tried || session->cwd == 0 ||
            !def_get_config_b32(vars_save_string_lit("agent_open_touched_files"))){
            return;
        }
        session->watch_tried = true;
        if (!system_dirwatch_open(session->cwd, &session->watch)){
            return;
        }
    }
    i32 handled = 0;
    char path[4096];
    while (handled < 32 && system_dirwatch_next(&session->watch, path, sizeof(path))){
        handled += 1;
        String_Const_u8 name = SCu8((u8*)path);
        if (get_buffer_by_file_name(app, name, Access_Always) != 0){
            continue;
        }
        b32 seen = false;
        for (i32 i = 0; i < session->touched_count; i += 1){
            if (strcmp(session->touched[i], path) == 0){
                seen = true;
                break;
            }
        }
        if (seen){
            continue;
        }
        if (session->touched_count >= AGENT_MAX_TOUCHED_FILES){
            if (!session->watch_told){
                session->watch_told = true;
                print_message(app, string_u8_litexpr("agent: it wrote more files than the pane opens (32). The rest are not opened.\n"));
            }
            continue;
        }
        Buffer_ID buffer = create_buffer(app, name, BufferCreate_NeverNew|BufferCreate_JustChangedFile);
        if (buffer == 0){
            continue;
        }
        session->touched[session->touched_count] = strdup(path);
        session->touched_count += 1;
        Scratch_Block scratch(app);
        print_message(app, push_u8_stringf(scratch, "agent %s: opened %s\n", session->name, path));
        agent_follow_to(app, buffer, Ii64((i64)0, (i64)0));
    }
    if (handled == 32){
        animate_in_n_milliseconds(app, 0);
    }
    if (session->watch.truncated && !session->watch_told){
        session->watch_told = true;
        print_message(app, string_u8_litexpr("agent: there are too many directories to watch. Files in some of them are not opened.\n"));
    }
}

function void
agent_pump(Application_Links *app, Agent_Session *session){
    if (!session->started){
        return;
    }
    Scratch_Block scratch(app);
    agent_open_touched(app, session);
    u8 *buffer = push_array(scratch, u8, AGENT_READ_PER_TICK);
    u32 got = system_pty_read(&session->pty, buffer, AGENT_READ_PER_TICK);
    if (got > 0){
        term_feed(&session->term, buffer, got);
        session->last_output_us = system_now_time();
    }
    b32 more_to_read = false;
    if (got > 0){
        u64 start = system_now_time();
        for (;;){
            u32 more = system_pty_read(&session->pty, buffer, AGENT_READ_PER_TICK);
            if (more == 0){
                break;
            }
            term_feed(&session->term, buffer, more);
            if (system_now_time() - start >= AGENT_READ_BUDGET_US){
                more_to_read = true;
                break;
            }
        }
    }

    u8 reply[TERM_REPLY_MAX];
    u32 reply_size = term_take_reply(&session->term, reply, sizeof(reply));
    if (reply_size > 0){
        agent_send(session, reply, reply_size);
    }
    agent_flush_queue(session);

    if (!session->exited && system_pty_poll_exit(&session->pty)){
        u32 rest = system_pty_read(&session->pty, buffer, AGENT_READ_PER_TICK);
        if (rest > 0){
            term_feed(&session->term, buffer, rest);
        }
        session->exited = true;
        agent_open_touched(app, session);
        system_dirwatch_close(&session->watch);
        char message[160];
        snprintf(message, sizeof(message),
                 "\r\n\x1b[2m[%s exited with code %d. Enter starts it again, Control+Shift+W closes the pane.]\x1b[0m\r\n",
                 session->name, session->pty.exit_code);
        agent_note(session, message);
        system_pty_close(&session->pty);
        session->started = false;
        session->queue_size = 0;
        got = 1;
    }

    if (got == AGENT_READ_PER_TICK || more_to_read){
        animate_in_n_milliseconds(app, 0);
    }
    if (session->queue_size > 0){
        animate_in_n_milliseconds(app, 10);
    }
}

function void
agent_tick(Application_Links *app){
    agent_track_editor_view(app);
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        if (agent_sessions[i].in_use){
            agent_pump(app, &agent_sessions[i]);
        }
    }
    // The status bar shows an agent as working until it has been quiet for
    // AGENT_WORKING_US. Ask for a frame then, so the dot dims even when nothing
    // else draws. The core forgets a delay after each frame, so ask every tick.
    u64 now = system_now_time();
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        Agent_Session *session = &agent_sessions[i];
        if (agent_session_is_working(session)){
            u64 quiet = now - session->last_output_us;
            u32 ms = (u32)((AGENT_WORKING_US - quiet)/1000) + 20;
            animate_in_n_milliseconds(app, ms);
        }
    }
}

function ARGB_Color
agent_palette_color(u32 index, b32 bold){
    local_persist u32 base16[16] = {
        0xff2e3436, 0xffcc0000, 0xff4e9a06, 0xffc4a000, 0xff3465a4, 0xff75507b, 0xff06989a, 0xffd3d7cf,
        0xff555753, 0xffef2929, 0xff8ae234, 0xfffce94f, 0xff729fcf, 0xffad7fa8, 0xff34e2e2, 0xffeeeeec,
    };
    if (index < 16){
        if (bold && index < 8){
            index += 8;
        }
        return(base16[index]);
    }
    if (index < 232){
        u32 n = index - 16;
        u32 steps[6] = {0, 95, 135, 175, 215, 255};
        u32 r = steps[n/36];
        u32 g = steps[(n/6)%6];
        u32 b = steps[n%6];
        return(0xff000000 | (r << 16) | (g << 8) | b);
    }
    u32 v = 8 + (index - 232)*10;
    return(0xff000000 | (v << 16) | (v << 8) | v);
}

function ARGB_Color
agent_resolve_color(u32 color, ARGB_Color default_color, b32 bold){
    ARGB_Color result = default_color;
    if ((color & 0xff000000) == 0x01000000){
        result = agent_palette_color(color & 0xff, bold);
    }
    else if ((color & 0xff000000) == 0x02000000){
        result = 0xff000000 | (color & 0x00ffffff);
    }
    return(result);
}

function ARGB_Color
agent_blend(ARGB_Color a, ARGB_Color b){
    u32 r = (((a >> 16) & 0xff) + ((b >> 16) & 0xff))/2;
    u32 g = (((a >> 8) & 0xff) + ((b >> 8) & 0xff))/2;
    u32 bl = ((a & 0xff) + (b & 0xff))/2;
    return(0xff000000 | (r << 16) | (g << 8) | bl);
}

function u32
agent_utf8_from_code(u32 code, u8 *out){
    if (code < 0x80){
        out[0] = (u8)code;
        return(1);
    }
    if (code < 0x800){
        out[0] = (u8)(0xc0 | (code >> 6));
        out[1] = (u8)(0x80 | (code & 0x3f));
        return(2);
    }
    if (code < 0x10000){
        out[0] = (u8)(0xe0 | (code >> 12));
        out[1] = (u8)(0x80 | ((code >> 6) & 0x3f));
        out[2] = (u8)(0x80 | (code & 0x3f));
        return(3);
    }
    out[0] = (u8)(0xf0 | (code >> 18));
    out[1] = (u8)(0x80 | ((code >> 12) & 0x3f));
    out[2] = (u8)(0x80 | ((code >> 6) & 0x3f));
    out[3] = (u8)(0x80 | (code & 0x3f));
    return(4);
}

function void
agent_selection_ends(Agent_Session *session, i64 *lo_id, i32 *lo_col, i64 *hi_id, i32 *hi_col){
    b32 a_first = (session->sel_a_id < session->sel_b_id ||
                   (session->sel_a_id == session->sel_b_id && session->sel_a_col <= session->sel_b_col));
    *lo_id = a_first ? session->sel_a_id : session->sel_b_id;
    *lo_col = a_first ? session->sel_a_col : session->sel_b_col;
    *hi_id = a_first ? session->sel_b_id : session->sel_a_id;
    *hi_col = a_first ? session->sel_b_col : session->sel_a_col;
}

function void
agent_render(Application_Links *app, Agent_Session *session, View_ID view_id, Face_ID face_id,
             Rect_f32 region, b32 is_active_view){
    Face_Metrics metrics = get_face_metrics(app, face_id);
    f32 cell_w = metrics.space_advance;
    f32 cell_h = metrics.line_height;
    if (cell_w < 1.f || cell_h < 1.f){
        return;
    }

    i32 cols = Max(2, (i32)(rect_width(region)/cell_w));
    i32 rows = Max(1, (i32)(rect_height(region)/cell_h));

    if (session->size_view == 0 || api_view(app, session->size_view) == 0 ||
        session->size_view == view_id || is_active_view){
        session->size_view = view_id;
    }
    if (session->size_view == view_id){
        if (!session->term_ready){
            agent_start_program(session, cols, rows);
        }
        else if (session->term.cols != cols || session->term.rows != rows){
            if (session->term.cols != cols){
                session->sel_active = false;
                session->sel_dragging = false;
            }
            term_resize(&session->term, cols, rows);
            if (session->started){
                system_pty_resize(&session->pty, cols, rows);
            }
        }
    }
    if (!session->term_ready){
        return;
    }
    Term *term = &session->term;

    session->scroll = clamp(0, session->scroll, term_scrollback_count(term));
    if (session->size_view == view_id){
        session->draw_view = view_id;
        session->draw_region = region;
        session->cell_w = cell_w;
        session->cell_h = cell_h;
    }
    if (session->sel_active && session->sel_alt != (term->using_alt != 0)){
        session->sel_active = false;
        session->sel_dragging = false;
    }
    i64 sel_lo_id = 0;
    i64 sel_hi_id = 0;
    i32 sel_lo_col = 0;
    i32 sel_hi_col = 0;
    if (session->sel_active){
        agent_selection_ends(session, &sel_lo_id, &sel_lo_col, &sel_hi_id, &sel_hi_col);
    }
    ARGB_Color select_bg = fcolor_resolve(fcolor_id(defcolor_highlight));
    ARGB_Color select_fg = fcolor_resolve(fcolor_id(defcolor_at_highlight));

    ARGB_Color default_fg = fcolor_resolve(fcolor_id(defcolor_text_default));
    ARGB_Color default_bg = fcolor_resolve(fcolor_id(defcolor_back));

    Rect_f32 prev_clip = draw_set_clip(app, region);

    i32 draw_rows = Min(rows, term->rows);
    i32 draw_cols = Min(cols, term->cols);
    for (i32 r = 0; r < draw_rows; r += 1){
        i32 width = 0;
        Term_Cell *cells = term_view_line(term, r, session->scroll, &width);
        if (cells == 0){
            continue;
        }
        width = Min(width, draw_cols);
        f32 y = region.y0 + r*cell_h;

        i32 sel_first = 0;
        i32 sel_last = -1;
        if (session->sel_active){
            i64 id = term_line_id(term, r, session->scroll);
            if (id >= sel_lo_id && id <= sel_hi_id){
                sel_first = (id == sel_lo_id) ? sel_lo_col : 0;
                sel_last = (id == sel_hi_id) ? sel_hi_col : width - 1;
                sel_first = clamp(0, sel_first, width - 1);
                sel_last = clamp(0, sel_last, width - 1);
                if (sel_first > 0 && (cells[sel_first].attr & TermAttr_WideTail) != 0){
                    sel_first -= 1;
                }
                if (sel_last + 1 < width && (cells[sel_last + 1].attr & TermAttr_WideTail) != 0){
                    sel_last += 1;
                }
            }
        }

        for (i32 c = 0; c < width; ){
            Term_Cell *cell = &cells[c];
            b32 inverse = (cell->attr & TermAttr_Inverse) != 0;
            u32 bg_code = inverse ? cell->fg : cell->bg;
            ARGB_Color bg = inverse ? agent_resolve_color(bg_code, default_fg, false) : agent_resolve_color(bg_code, default_bg, false);
            b32 visible = inverse || bg_code != TERM_COLOR_DEFAULT;
            i32 end = c + 1;
            while (end < width){
                Term_Cell *next = &cells[end];
                b32 next_inverse = (next->attr & TermAttr_Inverse) != 0;
                u32 next_code = next_inverse ? next->fg : next->bg;
                if (next_inverse != inverse || next_code != bg_code){
                    break;
                }
                end += 1;
            }
            if (visible){
                draw_rectangle(app, Rf32(region.x0 + c*cell_w, y, region.x0 + end*cell_w, y + cell_h), 0.f, bg);
            }
            c = end;
        }

        if (sel_first <= sel_last){
            draw_rectangle(app, Rf32(region.x0 + sel_first*cell_w, y, region.x0 + (sel_last + 1)*cell_w, y + cell_h), 0.f, select_bg);
        }

        for (i32 c = 0; c < width; c += 1){
            Term_Cell *cell = &cells[c];
            if ((cell->attr & TermAttr_WideTail) != 0 || cell->ch == 0 || cell->ch == ' ' ||
                (cell->attr & TermAttr_Hidden) != 0){
                if ((cell->attr & TermAttr_Underline) == 0 || (cell->attr & TermAttr_WideTail) != 0){
                    continue;
                }
            }
            b32 inverse = (cell->attr & TermAttr_Inverse) != 0;
            b32 bold = (cell->attr & TermAttr_Bold) != 0;
            ARGB_Color fg = inverse ? agent_resolve_color(cell->bg, default_bg, false) : agent_resolve_color(cell->fg, default_fg, bold);
            ARGB_Color bg = inverse ? agent_resolve_color(cell->fg, default_fg, false) : agent_resolve_color(cell->bg, default_bg, false);
            if ((cell->attr & TermAttr_Dim) != 0){
                fg = agent_blend(fg, bg);
            }
            if (c >= sel_first && c <= sel_last){
                fg = select_fg;
            }
            f32 x = region.x0 + c*cell_w;
            if (cell->ch != 0 && cell->ch != ' ' && (cell->attr & TermAttr_Hidden) == 0){
                u8 text[4];
                u32 n = agent_utf8_from_code(cell->ch, text);
                draw_string_oriented(app, face_id, fg, SCu8(text, n), V2f32(x, y), 0, V2f32(1.f, 0.f));
            }
            if ((cell->attr & TermAttr_Underline) != 0){
                f32 cells_wide = (c + 1 < width && (cells[c + 1].attr & TermAttr_WideTail) != 0) ? 2.f : 1.f;
                f32 uy = y + metrics.ascent + 2.f;
                draw_rectangle(app, Rf32(x, uy, x + cells_wide*cell_w, uy + 1.f), 0.f, fg);
            }
            if ((cell->attr & TermAttr_Strike) != 0){
                f32 sy = y + cell_h*0.5f;
                draw_rectangle(app, Rf32(x, sy, x + cell_w, sy + 1.f), 0.f, fg);
            }
        }
    }

    if (session->scroll == 0 && term->cursor_visible && !session->exited &&
        term->cur_x < draw_cols && term->cur_y < draw_rows){
        f32 x = region.x0 + term->cur_x*cell_w;
        f32 y = region.y0 + term->cur_y*cell_h;
        Rect_f32 box = Rf32(x, y, x + cell_w, y + cell_h);
        ARGB_Color cursor_color = fcolor_resolve(fcolor_id(defcolor_cursor, 0));
        f32 roundness = metrics.normal_advance*theme_style(style_cursor_roundness, 0, 100, (i32)def_get_config_u64(app, vars_save_string_lit("cursor_roundness")))*0.01f;
        f32 thickness = (f32)theme_style(style_mark_thickness, 0, 16, (i32)def_get_config_u64(app, vars_save_string_lit("mark_thickness")));
        if (is_active_view){
            draw_rectangle(app, box, roundness, cursor_color);
            i32 width = 0;
            Term_Cell *cells = term_view_line(term, term->cur_y, 0, &width);
            if (cells != 0 && term->cur_x < width){
                u32 ch = cells[term->cur_x].ch;
                if (ch != 0 && ch != ' '){
                    u8 text[4];
                    u32 n = agent_utf8_from_code(ch, text);
                    ARGB_Color at_cursor = fcolor_resolve(fcolor_id(defcolor_at_cursor));
                    draw_string_oriented(app, face_id, at_cursor, SCu8(text, n), V2f32(x, y), 0, V2f32(1.f, 0.f));
                }
            }
        }
        else{
            draw_rectangle_outline(app, box, roundness, thickness, cursor_color);
        }
    }

    if (session->scroll > 0){
        Scratch_Block scratch(app);
        String_Const_u8 label = push_u8_stringf(scratch, " %d lines back ", session->scroll);
        f32 width = get_string_advance(app, face_id, label);
        Rect_f32 box = Rf32(region.x1 - width, region.y0, region.x1, region.y0 + cell_h);
        draw_rectangle_fcolor(app, box, 0.f, fcolor_id(defcolor_bar));
        draw_string_oriented(app, face_id, fcolor_resolve(fcolor_id(defcolor_base)), label,
                             V2f32(box.x0, box.y0), 0, V2f32(1.f, 0.f));
    }

    draw_set_clip(app, prev_clip);
}

function u32
agent_mods_from_event(Input_Event *event){
    u32 mods = 0;
    Input_Modifier_Set *set = 0;
    switch (event->kind){
        case InputEventKind_KeyStroke: set = &event->key.modifiers; break;
        case InputEventKind_MouseButton:
        case InputEventKind_MouseButtonRelease: set = &event->mouse.modifiers; break;
        case InputEventKind_MouseWheel: set = &event->mouse_wheel.modifiers; break;
        case InputEventKind_MouseMove: set = &event->mouse_move.modifiers; break;
        default: break;
    }
    if (set != 0){
        if (has_modifier(set, KeyCode_Shift)){
            mods |= TermMod_Shift;
        }
        if (has_modifier(set, KeyCode_Alt)){
            mods |= TermMod_Alt;
        }
        if (has_modifier(set, KeyCode_Control)){
            mods |= TermMod_Control;
        }
    }
    return(mods);
}

function void
agent_scroll_by(Agent_Session *session, i32 lines){
    session->scroll = clamp(0, session->scroll + lines, term_scrollback_count(&session->term));
}

function void
agent_restart(Application_Links *app, Agent_Session *session){
    if (session->started){
        agent_stop_program(session);
    }
    if (session->term_ready){
        term_free(&session->term);
        session->term_ready = false;
    }
    session->exited = false;
    animate_in_n_milliseconds(app, 0);
}

function b32
agent_cell_at(Agent_Session *session, Vec2_i32 p, b32 clamp_inside, i32 *col, i32 *row){
    if (session->draw_view == 0 || session->cell_w < 1.f || session->cell_h < 1.f || !session->term_ready){
        return(false);
    }
    Rect_f32 r = session->draw_region;
    f32 fx = ((f32)p.x - r.x0)/session->cell_w;
    f32 fy = ((f32)p.y - r.y0)/session->cell_h;
    i32 cx = (fx < 0.f) ? -1 : (i32)fx;
    i32 cy = (fy < 0.f) ? -1 : (i32)fy;
    i32 cols = session->term.cols;
    i32 rows = session->term.rows;
    b32 inside = (cx >= 0 && cx < cols && cy >= 0 && cy < rows);
    if (!inside && !clamp_inside){
        return(false);
    }
    *col = clamp(0, cx, cols - 1);
    *row = clamp(0, cy, rows - 1);
    return(true);
}

function b32
agent_mouse_reporting(Agent_Session *session, u32 mods){
    return(session->term_ready && session->started && !session->exited &&
           session->term.mouse_mode != 0 && (mods & TermMod_Shift) == 0);
}

function void
agent_report_mouse(Agent_Session *session, i32 kind, i32 button, u32 mods, i32 col, i32 row){
    u8 out[64];
    u32 n = term_encode_mouse(&session->term, kind, button, mods, col, row, out, sizeof(out));
    if (n > 0){
        session->scroll = 0;
        agent_send(session, out, n);
    }
}

function void
agent_select_clear(Agent_Session *session){
    session->sel_active = false;
    session->sel_dragging = false;
}

function void
agent_select_start(Agent_Session *session, i32 col, i32 row){
    Term *term = &session->term;
    i64 id = term_line_id(term, row, session->scroll);
    u64 now = system_now_time();
    if (now - session->click_time < AGENT_DOUBLE_CLICK_US && id == session->click_id &&
        abs(col - session->click_col) <= 1){
        session->click_count = (session->click_count % 3) + 1;
    }
    else{
        session->click_count = 1;
    }
    session->click_time = now;
    session->click_id = id;
    session->click_col = col;

    i32 width = 0;
    Term_Cell *cells = term_line_by_id(term, id, &width);
    session->sel_active = true;
    session->sel_dragging = true;
    session->sel_alt = (term->using_alt != 0);
    session->sel_mode = 0;
    session->sel_a_id = id;
    session->sel_a_col = col;
    session->sel_b_id = id;
    session->sel_b_col = col;
    session->sel_anchor_id = id;
    session->sel_anchor_first = col;
    session->sel_anchor_last = col;
    if (cells != 0 && width > 0 && session->click_count >= 2){
        if (session->click_count == 2){
            i32 first = 0;
            i32 last = 0;
            term_word_range(cells, width, col, &first, &last);
            session->sel_mode = 1;
            session->sel_anchor_first = first;
            session->sel_anchor_last = last;
        }
        else{
            session->sel_mode = 2;
            session->sel_anchor_first = 0;
            session->sel_anchor_last = width - 1;
        }
        session->sel_a_col = session->sel_anchor_first;
        session->sel_b_col = session->sel_anchor_last;
    }
}

function void
agent_select_extend(Agent_Session *session, i32 col, i32 row){
    Term *term = &session->term;
    i64 id = term_line_id(term, row, session->scroll);
    i32 width = 0;
    Term_Cell *cells = term_line_by_id(term, id, &width);
    if (session->sel_mode == 0 || cells == 0 || width <= 0){
        session->sel_b_id = id;
        session->sel_b_col = col;
        return;
    }
    if (session->sel_mode == 1){
        i32 first = 0;
        i32 last = 0;
        term_word_range(cells, width, col, &first, &last);
        b32 before = (id < session->sel_anchor_id || (id == session->sel_anchor_id && col < session->sel_anchor_first));
        session->sel_a_id = session->sel_anchor_id;
        if (before){
            session->sel_a_col = session->sel_anchor_last;
            session->sel_b_id = id;
            session->sel_b_col = first;
        }
        else{
            session->sel_a_col = session->sel_anchor_first;
            session->sel_b_id = id;
            session->sel_b_col = last;
        }
        return;
    }
    session->sel_a_id = session->sel_anchor_id;
    if (id < session->sel_anchor_id){
        session->sel_a_col = session->sel_anchor_last;
        session->sel_b_id = id;
        session->sel_b_col = 0;
    }
    else{
        session->sel_a_col = 0;
        session->sel_b_id = id;
        session->sel_b_col = width - 1;
    }
}

function b32
agent_handle_input(Application_Links *app, View_ID view, Agent_Session *session, User_Input *input){
    Input_Event *event = &input->event;

    switch (event->kind){
        case InputEventKind_KeyStroke:
        {
            Command_Map *map = mapping_get_map(&framework_mapping, vars_save_string_lit("keys_agent"));
            if (map != 0){
                Command_Binding binding = map_get_binding_non_recursive(map, event);
                if (binding.custom != 0){
                    binding.custom(app);
                    return(true);
                }
            }
            if (!session->term_ready){
                return(true);
            }
            if (session->exited){
                if (event->key.code == KeyCode_Return){
                    agent_restart(app, session);
                }
                return(true);
            }
            u8 out[64];
            u32 n = term_encode_key(&session->term, event->key.code, agent_mods_from_event(event), out, sizeof(out));
            if (n > 0){
                session->scroll = 0;
                agent_select_clear(session);
                agent_send(session, out, n);
            }
            else{
                leave_current_input_unhandled(app);
            }
            return(true);
        }break;

        case InputEventKind_TextInsert:
        {
            if (session->term_ready && !session->exited){
                session->scroll = 0;
                agent_select_clear(session);
                agent_send_text(session, event->text.string);
            }
            return(true);
        }break;

        case InputEventKind_MouseWheel:
        {
            if (session->term_ready){
                Mouse_State mouse = get_mouse_state(app);
                if (mouse.wheel != 0){
                    b32 control = has_modifier(&event->mouse_wheel.modifiers, KeyCode_Control);
                    if (control){
                        return(false);
                    }
                    u32 mods = agent_mods_from_event(event);
                    if (agent_mouse_reporting(session, mods)){
                        i32 col = 0;
                        i32 row = 0;
                        if (view == session->size_view &&
                            agent_cell_at(session, event->mouse_wheel.p, false, &col, &row)){
                            agent_report_mouse(session, (mouse.wheel > 0) ? TermMouse_WheelDown : TermMouse_WheelUp,
                                               -1, mods, col, row);
                        }
                        return(true);
                    }
                    i32 lines = (mouse.wheel > 0) ? -3 : 3;
                    if (session->term.using_alt){
                        u8 out[32];
                        u32 n = term_encode_key(&session->term, (lines < 0) ? KeyCode_Down : KeyCode_Up, 0, out, sizeof(out));
                        for (i32 i = 0; i < 3; i += 1){
                            agent_send(session, out, n);
                        }
                    }
                    else{
                        agent_scroll_by(session, lines);
                    }
                }
            }
            return(true);
        }break;

        case InputEventKind_MouseButton:
        {
            i32 button = -1;
            switch (event->mouse.code){
                case MouseCode_Left: button = 0; break;
                case MouseCode_Middle: button = 1; break;
                case MouseCode_Right: button = 2; break;
            }
            i32 col = 0;
            i32 row = 0;
            if (button < 0 || view != session->size_view ||
                !agent_cell_at(session, event->mouse.p, false, &col, &row)){
                return(true);
            }
            u32 mods = agent_mods_from_event(event);
            if (agent_mouse_reporting(session, mods)){
                agent_select_clear(session);
                session->mouse_button = button + 1;
                session->last_cell_x = col;
                session->last_cell_y = row;
                agent_report_mouse(session, TermMouse_Press, button, mods, col, row);
            }
            else if (button == 0){
                agent_select_start(session, col, row);
            }
            return(true);
        }break;

        case InputEventKind_MouseButtonRelease:
        {
            i32 button = -1;
            switch (event->mouse.code){
                case MouseCode_Left: button = 0; break;
                case MouseCode_Middle: button = 1; break;
                case MouseCode_Right: button = 2; break;
            }
            if (button >= 0 && session->mouse_button == button + 1){
                session->mouse_button = 0;
                i32 col = session->last_cell_x;
                i32 row = session->last_cell_y;
                agent_cell_at(session, event->mouse.p, true, &col, &row);
                if (session->started && !session->exited){
                    agent_report_mouse(session, TermMouse_Release, button, agent_mods_from_event(event), col, row);
                }
            }
            else if (button == 0 && session->sel_dragging){
                session->sel_dragging = false;
                if (session->sel_mode == 0 && session->sel_a_id == session->sel_b_id &&
                    session->sel_a_col == session->sel_b_col){
                    session->sel_active = false;
                }
            }
            return(true);
        }break;

        case InputEventKind_MouseMove:
        {
            if (!session->term_ready || view != session->size_view){
                return(true);
            }
            u32 mods = agent_mods_from_event(event);
            Vec2_i32 p = event->mouse_move.p;
            if (session->mouse_button != 0){
                i32 col = 0;
                i32 row = 0;
                if (agent_cell_at(session, p, true, &col, &row) &&
                    (col != session->last_cell_x || row != session->last_cell_y)){
                    session->last_cell_x = col;
                    session->last_cell_y = row;
                    agent_report_mouse(session, TermMouse_Motion, session->mouse_button - 1, mods, col, row);
                }
            }
            else if (session->sel_dragging){
                if ((f32)p.y < session->draw_region.y0){
                    agent_scroll_by(session, 1);
                }
                else if ((f32)p.y >= session->draw_region.y1){
                    agent_scroll_by(session, -1);
                }
                i32 col = 0;
                i32 row = 0;
                if (agent_cell_at(session, p, true, &col, &row)){
                    agent_select_extend(session, col, row);
                }
            }
            else if (agent_mouse_reporting(session, mods) && session->term.mouse_mode == 1003){
                i32 col = 0;
                i32 row = 0;
                if (agent_cell_at(session, p, false, &col, &row) &&
                    (col != session->last_cell_x || row != session->last_cell_y)){
                    session->last_cell_x = col;
                    session->last_cell_y = row;
                    agent_report_mouse(session, TermMouse_Motion, -1, mods, col, row);
                }
            }
            return(true);
        }break;

        default: break;
    }
    return(false);
}

function Agent_Session*
agent_active_session(Application_Links *app){
    View_ID view = get_active_view(app, Access_Always);
    return(agent_session_from_view(app, view));
}

function void
agent_open_named(Application_Links *app, String_Const_u8 name){
    Scratch_Block scratch(app);
    Agent_Session *session = agent_session_from_name(name);
    if (session == 0){
        Variable_Handle agent = agent_config_by_name(scratch, name);
        if (vars_is_nil(agent)){
            print_message(app, push_u8_stringf(scratch, "agent: no agent named %.*s in config.5ed\n", string_expand(name)));
            return;
        }
        i32 slot = -1;
        for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
            if (!agent_sessions[i].in_use){
                slot = i;
                break;
            }
        }
        if (slot < 0){
            print_message(app, str8_lit("agent: too many agent panes are open. Close one first.\n"));
            return;
        }
        session = &agent_sessions[slot];
        block_zero_struct(session);
        if (!agent_fill_from_config(app, session, agent)){
            print_message(app, push_u8_stringf(scratch, "agent: %.*s has no command in config.5ed\n", string_expand(name)));
            agent_release_session(session);
            return;
        }
        String_Const_u8 buffer_name = push_u8_stringf(scratch, "*agent: %.*s*", string_expand(name));
        Buffer_ID buffer = create_buffer(app, buffer_name, BufferCreate_AlwaysNew);
        if (buffer == 0){
            print_message(app, str8_lit("agent: could not make the buffer\n"));
            agent_release_session(session);
            return;
        }
        buffer_set_setting(app, buffer, BufferSetting_ReadOnly, true);
        buffer_set_setting(app, buffer, BufferSetting_Unimportant, true);
        Managed_Scope scope = buffer_get_managed_scope(app, buffer);
        Command_Map_ID *map_id = scope_attachment(app, scope, buffer_map_id, Command_Map_ID);
        if (map_id != 0){
            *map_id = vars_save_string_lit("keys_agent");
        }
        session->in_use = true;
        session->buffer = buffer;
        i32 name_size = (i32)Min(name.size, (u64)(sizeof(session->name) - 1));
        block_copy(session->name, name.str, name_size);
        session->name[name_size] = 0;
    }

    View_ID view = get_first_view_with_buffer(app, session->buffer);
    if (view == 0){
        View_ID from = get_active_view(app, Access_Always);
        view = open_view(app, from, ViewSplit_Right);
        new_view_settings(app, view);
        view_set_buffer(app, view, session->buffer, 0);
    }
    view_set_active(app, view);
    animate_in_n_milliseconds(app, 0);
}

function void
agent_open_by_index(Application_Links *app, i32 index){
    Scratch_Block scratch(app);
    Variable_Handle agent = agent_config_by_index(index);
    if (vars_is_nil(agent)){
        print_message(app, push_u8_stringf(scratch, "agent: config.5ed has no agent number %d\n", index + 1));
        return;
    }
    agent_open_named(app, vars_key_from_var(scratch, agent));
}

CUSTOM_UI_COMMAND_SIG(agent_open)
{
    Scratch_Block scratch(app);
    if (agent_config_count() == 0){
        print_message(app, str8_lit("agent: no agents in config.5ed. Add agents = { .name = { .command = \"program\" } }\n"));
        return;
    }
    Lister_Block lister(app, scratch);
    lister_set_query(lister, str8_lit("Agent:"));
    lister_set_default_handlers(lister);
    for (Variable_Handle node = vars_first_child(agent_config_list());
         !vars_is_nil(node);
         node = vars_next_sibling(node)){
        String_Const_u8 name = vars_key_from_var(scratch, node);
        String_Const_u8 command = agent_config_string(scratch, node, "command");
        Agent_Session *running = agent_session_from_name(name);
        String_Const_u8 status = push_u8_stringf(scratch, "%.*s%s", string_expand(command),
                                                 running != 0 ? "  (open)" : "");
        lister_add_item(lister, name, status, node.ptr, 0);
    }
    Lister_Result result = run_lister(app, lister);
    if (!result.canceled && result.user_data != 0){
        Variable_Handle chosen = {};
        chosen.ptr = (Variable*)result.user_data;
        agent_open_named(app, vars_key_from_var(scratch, chosen));
    }
}

CUSTOM_COMMAND_SIG(agent_open_1)
{
    agent_open_by_index(app, 0);
}

CUSTOM_COMMAND_SIG(agent_open_2)
{
    agent_open_by_index(app, 1);
}

CUSTOM_COMMAND_SIG(agent_open_3)
{
    agent_open_by_index(app, 2);
}

CUSTOM_COMMAND_SIG(agent_open_4)
{
    agent_open_by_index(app, 3);
}

CUSTOM_COMMAND_SIG(agent_close)
{
    Agent_Session *session = agent_active_session(app);
    if (session != 0){
        Buffer_ID buffer = session->buffer;
        close_panel(app);
        buffer_kill(app, buffer, BufferKill_AlwaysKill);
    }
}

CUSTOM_COMMAND_SIG(agent_paste)
{
    Agent_Session *session = agent_active_session(app);
    if (session != 0 && session->term_ready && !session->exited){
        clipboard_update_history_from_system(app, 0);
        if (clipboard_count(0) > 0){
            Scratch_Block scratch(app);
            String_Const_u8 text = push_clipboard_index(scratch, 0, 0);
            if (text.size > 0){
                u8 marker[16];
                u32 n = term_paste_begin(&session->term, marker, sizeof(marker));
                b32 bracketed = (n > 0);
                agent_send(session, marker, n);
                u8 *clean = push_array(scratch, u8, text.size);
                u64 size = 0;
                for (u64 i = 0; i < text.size; i += 1){
                    u8 c = text.str[i];
                    if (bracketed && c == 0x1b){
                        continue;
                    }
                    if (!bracketed && c == '\n'){
                        c = '\r';
                        if (i > 0 && text.str[i - 1] == '\r'){
                            continue;
                        }
                    }
                    clean[size] = c;
                    size += 1;
                }
                agent_send(session, clean, size);
                n = term_paste_end(&session->term, marker, sizeof(marker));
                agent_send(session, marker, n);
                session->scroll = 0;
            }
        }
    }
}

CUSTOM_COMMAND_SIG(agent_scroll_page_up)
{
    Agent_Session *session = agent_active_session(app);
    if (session != 0 && session->term_ready){
        agent_scroll_by(session, Max(1, session->term.rows - 1));
    }
}

CUSTOM_COMMAND_SIG(agent_scroll_page_down)
{
    Agent_Session *session = agent_active_session(app);
    if (session != 0 && session->term_ready){
        agent_scroll_by(session, -Max(1, session->term.rows - 1));
    }
}

CUSTOM_COMMAND_SIG(agent_copy_screen)
{
    Agent_Session *session = agent_active_session(app);
    if (session != 0 && session->term_ready && session->sel_active &&
        session->sel_alt == (session->term.using_alt != 0)){
        Scratch_Block scratch(app);
        i64 lo_id = 0;
        i64 hi_id = 0;
        i32 lo_col = 0;
        i32 hi_col = 0;
        agent_selection_ends(session, &lo_id, &lo_col, &hi_id, &hi_col);
        u64 lines = (u64)(hi_id - lo_id + 1);
        u64 cap = Min(lines*((u64)session->term.cols*4 + 1) + 16, (u64)KB(4096));
        u8 *text = push_array(scratch, u8, cap);
        u32 size = term_select_text(&session->term, lo_id, lo_col, hi_id, hi_col, text, (u32)cap);
        if (size > 0){
            String_Const_u8 string = SCu8(text, size);
            clipboard_post_internal_only(0, string);
            system_post_clipboard(string, 0);
        }
        return;
    }
    if (session != 0 && session->term_ready){
        Scratch_Block scratch(app);
        Term *term = &session->term;
        u64 cap = (u64)term->rows*((u64)term->cols*4 + 2) + 1;
        u8 *text = push_array(scratch, u8, cap);
        u64 size = 0;
        for (i32 r = 0; r < term->rows; r += 1){
            i32 width = 0;
            Term_Cell *cells = term_view_line(term, r, session->scroll, &width);
            b32 joined = (cells != 0 && r + 1 < term->rows && term_row_wrapped(cells, width));
            if (cells != 0){
                size += term_line_to_utf8_part(cells, width, text + size, (u32)(cap - size - 1), joined);
            }
            if (!joined){
                text[size] = '\n';
                size += 1;
            }
        }
        while (size > 1 && text[size - 1] == '\n' && text[size - 2] == '\n'){
            size -= 1;
        }
        String_Const_u8 string = SCu8(text, size);
        clipboard_post_internal_only(0, string);
        system_post_clipboard(string, 0);
    }
}
