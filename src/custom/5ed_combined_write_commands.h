// Types for context specific write commands.

struct Snippet{
    const char *name;
    const char *text;
    i32 cursor_offset;
    i32 mark_offset;
};
