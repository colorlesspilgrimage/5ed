// Agent panes: a program on a pseudo terminal, shown in a panel. The program is a coding agent
// such as Codex or Claude Code, set in config.5ed. The terminal emulator is base/5ed_term.cpp,
// the pty is the platform's. The pane's buffer is named *agent: NAME* and has no text of its
// own: default_render_caller draws the terminal screen in its place, and default_view_input_handler
// sends the keys to the program.

#if !defined(FIVEED_AGENT_H)
#define FIVEED_AGENT_H

#define AGENT_MAX_SESSIONS 8
#define AGENT_SCROLLBACK_LINES 5000
#define AGENT_READ_PER_TICK KB(256)
// A program that writes a lot fills the terminal faster than one read per frame empties it
// (the terminal holds about 64 KB), so a tick reads on while data comes, up to this long.
#define AGENT_READ_BUDGET_US 4000
#define AGENT_MAX_TOUCHED_FILES 32
#define AGENT_DOUBLE_CLICK_US 400000

struct Agent_Session{
    b32 in_use;
    char name[64];
    Buffer_ID buffer;

    // What to run. Copies made when the pane was opened, so a changed config does not
    // affect a running session, and a restart runs the same thing.
    char *command;
    char **args; // null terminated, args[0] is the command
    char **env;  // null terminated "NAME=value"
    char *cwd;

    Term term;
    b32 term_ready;
    Pty_Handles pty;
    b32 started;   // the program was started
    b32 exited;    // and has exited

    // The view whose size the program has. Several views can show the buffer.
    View_ID size_view;
    i32 scroll; // how many lines the pane is scrolled back

    // Bytes for the program that it has not taken yet.
    u8 *queue;
    u64 queue_size;
    u64 queue_cap;

    // Where the screen was drawn last, for the mouse. Valid when draw_view is not 0.
    View_ID draw_view;
    Rect_f32 draw_region;
    f32 cell_w;
    f32 cell_h;

    // The mouse. mouse_button is 1 more than the button the program was told is down (0 left, 1
    // middle, 2 right), or 0 for none. last_cell_x and last_cell_y are the cell of the last motion reported.
    i32 mouse_button;
    i32 last_cell_x;
    i32 last_cell_y;

    // The selection. The ends are lines by id (term_line_id) and columns, so the selection stays
    // with the text when the picture scrolls. sel_mode: 0 characters, 1 words, 2 lines.
    b32 sel_active;
    b32 sel_dragging;
    b32 sel_alt; // made on the alternate screen
    i32 sel_mode;
    i64 sel_a_id;
    i32 sel_a_col;
    i64 sel_b_id;
    i32 sel_b_col;
    i64 sel_anchor_id; // the first click, for a drag by words or lines
    i32 sel_anchor_first;
    i32 sel_anchor_last;
    u64 click_time;
    i64 click_id;
    i32 click_col;
    i32 click_count;

    // Files the program writes (config agent_open_touched_files).
    Dir_Watch watch;
    b32 watch_tried;
    b32 watch_told;
    i32 touched_count;
    char *touched[AGENT_MAX_TOUCHED_FILES];
};

global Agent_Session agent_sessions[AGENT_MAX_SESSIONS];

// Follow mode: the editor panel shows the file that the agent changed last.
function void agent_follow_to(Application_Links *app, Buffer_ID buffer, Range_i64 changed);

#endif
