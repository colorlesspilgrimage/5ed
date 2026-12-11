#if !defined(FIVEED_AGENT_H)
#define FIVEED_AGENT_H

#define AGENT_MAX_SESSIONS 8
#define AGENT_SCROLLBACK_LINES 5000
#define AGENT_READ_PER_TICK KB(256)
#define AGENT_READ_BUDGET_US 4000
#define AGENT_MAX_TOUCHED_FILES 32
#define AGENT_DOUBLE_CLICK_US 400000
#define AGENT_WORKING_US 1500000

struct Agent_Session{
    b32 in_use;
    char name[64];
    Buffer_ID buffer;

    char *command;
    char **args;
    char **env;
    char *cwd;

    Term term;
    b32 term_ready;
    Pty_Handles pty;
    b32 started;
    b32 exited;
    u64 last_output_us;

    View_ID size_view;
    i32 scroll;

    u8 *queue;
    u64 queue_size;
    u64 queue_cap;

    View_ID draw_view;
    Rect_f32 draw_region;
    f32 cell_w;
    f32 cell_h;

    i32 mouse_button;
    i32 last_cell_x;
    i32 last_cell_y;

    b32 sel_active;
    b32 sel_dragging;
    b32 sel_alt;
    i32 sel_mode;
    i64 sel_a_id;
    i32 sel_a_col;
    i64 sel_b_id;
    i32 sel_b_col;
    i64 sel_anchor_id;
    i32 sel_anchor_first;
    i32 sel_anchor_last;
    u64 click_time;
    i64 click_id;
    i32 click_col;
    i32 click_count;

    Dir_Watch watch;
    b32 watch_tried;
    b32 watch_told;
    i32 touched_count;
    char *touched[AGENT_MAX_TOUCHED_FILES];
};

global Agent_Session agent_sessions[AGENT_MAX_SESSIONS];

enum{
    AgentCursor_None = 0,
    AgentCursor_Claude,
    AgentCursor_Codex,
    AgentCursor_Other,
};

struct Agent_Typing{
    b32 active;
    char agent_name[64];
    // Text an edit removed. It is drawn as a ghost that shrinks from the end.
    char *deleted;
    i64 deleted_len;
    f32 erase;
    b32 erasing;
    Buffer_ID buffer;
    View_ID view;
    i64 start;
    i64 end;
    f32 reveal;
    // Characters per second, and seconds since the new text began to appear.
    f32 speed;
    f32 elapsed;
    i32 kind;
};
global Agent_Typing agent_typing;

function void agent_follow_to(Application_Links *app, Buffer_ID buffer, Range_i64 changed, String_Const_u8 snapshot = {});
function Agent_Session *agent_session_from_buffer(Buffer_ID buffer);
function b32 agent_follow_is_on(void);
function i32 agent_session_cursor_kind(Agent_Session *session);
function b32 agent_session_is_working(Agent_Session *session);
function String_Const_u8 agent_follow_snapshot(Application_Links *app, Arena *arena, Buffer_ID buffer);
function void agent_typing_step(Application_Links *app, f32 dt);
function void agent_typing_finish(Application_Links *app);
function b32 agent_typing_ghost(Buffer_ID buffer, String_Const_u8 *text_out, i64 *pos_out);
function void agent_typing_paint(Application_Links *app, Text_Layout_ID layout, Buffer_ID buffer);
function b32 agent_typing_hides(Buffer_ID buffer, Range_i64 *range_out);

#endif
