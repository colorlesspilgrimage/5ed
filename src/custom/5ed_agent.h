#if !defined(FIVEED_AGENT_H)
#define FIVEED_AGENT_H

#define AGENT_MAX_SESSIONS 8
#define AGENT_SCROLLBACK_LINES 5000
#define AGENT_READ_PER_TICK KB(256)
#define AGENT_READ_BUDGET_US 4000
#define AGENT_MAX_TOUCHED_FILES 32
#define AGENT_DOUBLE_CLICK_US 400000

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

function void agent_follow_to(Application_Links *app, Buffer_ID buffer, Range_i64 changed);
function b32 agent_follow_is_on(void);

#endif
