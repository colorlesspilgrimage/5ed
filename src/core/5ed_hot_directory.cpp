/*
 * Mr. 4th Dimention - Allen Webster
 *
 * 03.01.2017
 *
 * Hot_Directory data structure for 5ed
 *
 */

// TOP

internal void
hot_directory_clean_end(Hot_Directory *hot_directory){
    String_Const_u8 str = hot_directory->string;
    if (!character_is_slash(string_get_character(str, str.size - 1))){
        hot_directory->string = string_remove_last_folder(str);
    }
}

internal void
hot_directory_set(Hot_Directory *hot_directory, String_Const_u8 str){
    linalloc_clear(&hot_directory->arena);
    hot_directory->string = push_string_copy(&hot_directory->arena, str);
    hot_directory->canonical = system_get_canonical(&hot_directory->arena, str);
    hot_directory->file_list = system_get_file_list(&hot_directory->arena, hot_directory->canonical);
}

internal void
hot_directory_init(Arena *scratch, Hot_Directory *hot_directory, String_Const_u8 directory){
    hot_directory->arena = make_arena_system();
    Temp_Memory temp = begin_temp(scratch);
    String_Const_u8 dir = directory;
    if (!character_is_slash(string_get_character(directory, directory.size - 1))){
        dir = push_u8_stringf(scratch, "%.*s/", string_expand(directory));
    }
    hot_directory_set(hot_directory, dir);
    end_temp(temp);
}

// BOTTOM

