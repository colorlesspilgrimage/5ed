// TOP

#if !defined(FIVEED_FILE_ENUMERATOR_CPP)
#define FIVEED_FILE_ENUMERATOR_CPP

#include "base/5ed_base_types.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <dirent.h>
#include <sys/stat.h>
#define SLASH '/'
typedef char Filename_Character;

struct Cross_Platform_File_Info{
    Filename_Character *name;
    int32_t len;
    b32 is_folder;
};

struct Cross_Platform_File_List{
    Cross_Platform_File_Info *info;
    int32_t count;
    int32_t path_length;
    Filename_Character path_name[4096];
};

typedef b32 File_Filter(Filename_Character *name, int32_t len);

static Cross_Platform_File_List
get_file_list(Arena *arena, Filename_Character *dir, File_Filter *filter);


String_Const_u8
data_from_file(Arena *arena, FILE *file);
#endif

// BOTTOM

