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
};

global Agent_Session agent_sessions[AGENT_MAX_SESSIONS];

// Follow mode: the editor panel shows the file that the agent changed last.
function void agent_follow_to(Application_Links *app, Buffer_ID buffer, Range_i64 changed);

#endif
