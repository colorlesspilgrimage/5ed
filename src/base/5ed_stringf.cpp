/*
 * Printf style operations for strings and what-not
 */

// TOP

#include "base/5ed_base.h"



#include <stdarg.h>
#include <stdio.h>

String_Const_u8
push_stringfv(Arena *arena, char *format, va_list args){
    va_list args2;
    va_copy(args2, args);
    i32 size = vsnprintf(0, 0, format, args);
    String_Const_u8 result = string_const_u8_push(arena, size + 1);
    vsnprintf((char*)result.str, (size_t)result.size, format, args2);
    result.size -= 1;
    result.str[result.size] = 0;
    return(result);
}
String_Const_u8
push_stringf(Arena *arena, char *format, ...){
    va_list args;
    va_start(args, format);
    String_Const_u8 result = push_stringfv(arena, format, args);
    va_end(args);
    return(result);
}
String_Const_u8
push_u8_stringfv(Arena *arena, char *format, va_list args){
    return(push_stringfv(arena, format, args));
}
String_Const_u8
push_u8_stringf(Arena *arena, char *format, ...){
    va_list args;
    va_start(args, format);
    String_Const_u8 result = push_stringfv(arena, format, args);
    va_end(args);
    return(result);
}

void
string_list_pushfv(Arena *arena, List_String_Const_u8 *list, char *format, va_list args){
    String_Const_u8 string = push_u8_stringfv(arena, format, args);
    if (arena->alignment < sizeof(u64)){
        push_align(arena, sizeof(u64));
    }
    string_list_push(arena, list, string);
}
void
string_list_pushf(Arena *arena, List_String_Const_u8 *list, char *format, ...){
    va_list args;
    va_start(args, format);
    string_list_pushfv(arena, list, format, args);
    va_end(args);
}

////////////////////////////////

// "month day yyyy h:mimi ampm", for example "January 1st 2024 3:07 pm".
String_Const_u8
date_time_format(Arena *arena, Date_Time *date_time){
    return(push_u8_stringf(arena, "%.*s %.*s %u %u:%02u %s",
                           string_expand(month_full_name[date_time->mon%12]),
                           string_expand(ordinal_numeric_name[date_time->day%100]),
                           date_time->year, date_time->hour%12, date_time->min,
                           (date_time->hour >= 12)?"pm":"am"));
}


// BOTTOM

