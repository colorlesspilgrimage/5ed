#if !defined(FIVEED_5ED_STRINGF_H)
#define FIVEED_5ED_STRINGF_H

#include <stdarg.h>
String_Const_u8
push_stringfv(Arena *arena, char *format, va_list args);
String_Const_u8
push_stringf(Arena *arena, char *format, ...);
String_Const_u8
push_u8_stringfv(Arena *arena, char *format, va_list args);
String_Const_u8
push_u8_stringf(Arena *arena, char *format, ...);
void
string_list_pushfv(Arena *arena, List_String_Const_u8 *list, char *format, va_list args);
void
string_list_pushf(Arena *arena, List_String_Const_u8 *list, char *format, ...);
String_Const_u8
date_time_format(Arena *arena, Date_Time *date_time);

#endif
