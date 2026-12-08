// Types for context specific write commands.

struct Snippet{
    char *name;
    char *text;
    i32 cursor_offset;
    i32 mark_offset;
};
