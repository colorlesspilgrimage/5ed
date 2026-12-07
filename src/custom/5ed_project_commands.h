/*
5ed_project_commands.h - type header paired with 5ed_project_commands.cpp
*/

// TOP

#if !defined(FIVEED_PROJECT_COMMANDS_H)
#define FIVEED_PROJECT_COMMANDS_H

////////////////////////////////
// NOTE(allen): Match Pattern Types

struct Prj_Pattern{
    String8List absolutes;
};

struct Prj_Pattern_Node{
    Prj_Pattern_Node *next;
    Prj_Pattern pattern;
};

struct Prj_Pattern_List{
    Prj_Pattern_Node *first;
    Prj_Pattern_Node *last;
    i32 count;
};

typedef u32 Prj_Open_File_Flags;
enum{
    PrjOpenFileFlag_Recursive = 1,
};

///////////////////////////////
// NOTE(allen): Project Files

struct Prj_Setup_Status{
    b32 sh_exists;
    b32 project_exists;
    b32 everything_exists;
};

typedef u32 Prj_Setup_Script_Flags;
enum{
    PrjSetupScriptFlag_Project = 0x1,
    PrjSetupScriptFlag_Sh      = 0x2,
};

// The project file key for this OS. Project files use the key .linux.
#define PRJ_OS_KEY "linux"

////////////////////////////////
// NOTE(allen): Project Files

function String8 prj_shell_quote(Arena *arena, String8 text);
function String8 prj_escape_string(Arena *arena, String8 text);

////////////////////////////////
// NOTE(allen): Project Operations

function String8         prj_path_from_project(Arena *arena, Variable_Handle project);

#endif

// BOTTOM

