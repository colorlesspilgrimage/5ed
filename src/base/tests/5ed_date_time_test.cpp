/*
5ed_date_time_test.cpp - The fixed date formatter against the old format interpreter.
*/

// TOP

// Usage: test_date_time
// date_time_format used to interpret a format string. Its one caller used the
// constant format "month day yyyy h:mimi ampm", so it became a fixed formatter.
// This test keeps the old interpreter (namespace old, below) and checks that
// the new formatter gives the same bytes for every valid date and time in
// several years, and for seeded random values outside the valid ranges.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <string.h>

// 5ed_stringf.cpp before the change (date part), kept verbatim apart from the
// namespace. month_abrev_name was in 5ed_base_types.h.
namespace old{

global String_Const_u8 month_abrev_name[] = {
  str8_lit("Jan"),
  str8_lit("Feb"),
  str8_lit("Mar"),
  str8_lit("Apr"),
  str8_lit("May"),
  str8_lit("Jun"),
  str8_lit("Jul"),
  str8_lit("Aug"),
  str8_lit("Sep"),
  str8_lit("Oct"),
  str8_lit("Nov"),
  str8_lit("Dec"),
};

// yyyy
void
push_year_full(Arena *arena, List_String_Const_u8 *list, u32 year){
    string_list_pushf(arena, list, "%u", year);
}
// yy
void
push_year_abrev(Arena *arena, List_String_Const_u8 *list, u32 year){
    string_list_pushf(arena, list, "%u", year % 100);
}

// m
void
push_month_num(Arena *arena, List_String_Const_u8 *list, u8 mon){
    string_list_pushf(arena, list, "%u", mon + 1);
}
// mm
void
push_month_num_zeros(Arena *arena, List_String_Const_u8 *list, u8 mon){
    string_list_pushf(arena, list, "%02u", mon + 1);
}
// month
void
push_month_name(Arena *arena, List_String_Const_u8 *list, u8 mon){
    string_list_push(arena, list, month_full_name[mon%12]);
}
// mon
void
push_month_abrev(Arena *arena, List_String_Const_u8 *list, u8 mon){
    string_list_push(arena, list, month_abrev_name[mon%12]);
}

// d
void
push_day_num(Arena *arena, List_String_Const_u8 *list, u8 day){
    string_list_pushf(arena, list, "%u", day + 1);
}
// dd
void
push_day_num_zeroes(Arena *arena, List_String_Const_u8 *list, u8 day){
    string_list_pushf(arena, list, "%02u", day + 1);
}
// day
void
push_day_ord(Arena *arena, List_String_Const_u8 *list, u8 day){
    string_list_push(arena, list, ordinal_numeric_name[day%100]);
}

// h24
void
push_hour_24(Arena *arena, List_String_Const_u8 *list, u8 hour){
    string_list_pushf(arena, list, "%u", hour);
}
// hh24
void
push_hour_24_zeroes(Arena *arena, List_String_Const_u8 *list, u8 hour){
    string_list_pushf(arena, list, "%02u", hour);
}
// h
void
push_hour_12(Arena *arena, List_String_Const_u8 *list, u8 hour){
    string_list_pushf(arena, list, "%u", hour%12);
}
// hh
void
push_hour_12_zeroes(Arena *arena, List_String_Const_u8 *list, u8 hour){
    string_list_pushf(arena, list, "%02u", hour%12);
}
// ampm
void
push_hour_am_pm(Arena *arena, List_String_Const_u8 *list, u8 hour){
    if (hour >= 12){
        string_list_push(arena, list, string_u8_litexpr("pm"));
    }
    else{
        string_list_push(arena, list, string_u8_litexpr("am"));
    }
}

// mi
void
push_minute(Arena *arena, List_String_Const_u8 *list, u8 min){
    string_list_pushf(arena, list, "%u", min);
}
// mimi
void
push_minute_zeroes(Arena *arena, List_String_Const_u8 *list, u8 min){
    string_list_pushf(arena, list, "%02u", min);
}

// s
void
push_second(Arena *arena, List_String_Const_u8 *list, u8 sec){
    string_list_pushf(arena, list, "%u", sec);
}
// ss
void
push_second_zeroes(Arena *arena, List_String_Const_u8 *list, u8 sec){
    string_list_pushf(arena, list, "%02u", sec);
}

// ms
void
push_millisecond_zeroes(Arena *arena, List_String_Const_u8 *list, u16 msec){
    string_list_pushf(arena, list, "%03u", msec);
}

void
date_time_format(Arena *arena, List_String_Const_u8 *list, String_Const_u8 format, Date_Time *date_time){
    u8 *ptr = format.str;
    u8 *end = format.str + format.size;
    for (;ptr < end;){
        if (character_is_alpha_numeric(*ptr)){
            u8 *start = ptr;
            for (;ptr < end; ptr += 1){
                if (!character_is_alpha_numeric(*ptr)){
                    break;
                }
            }
            
            String_Const_u8 field = SCu8(start, ptr);
            for (; field.size > 0;){
                if (string_match(string_prefix(field, 5), string_u8_litexpr("month"))){
                    field = string_skip(field, 5);
                    push_month_name(arena, list, date_time->mon);
                }
                
                else if (string_match(string_prefix(field, 4), string_u8_litexpr("yyyy"))){
                    field = string_skip(field, 4);
                    push_year_full(arena, list, date_time->year);
                }
                else if (string_match(string_prefix(field, 4), string_u8_litexpr("hh24"))){
                    field = string_skip(field, 4);
                    push_hour_24_zeroes(arena, list, date_time->hour);
                }
                else if (string_match(string_prefix(field, 4), string_u8_litexpr("ampm"))){
                    field = string_skip(field, 4);
                    push_hour_am_pm(arena, list, date_time->hour);
                }
                else if (string_match(string_prefix(field, 4), string_u8_litexpr("mimi"))){
                    field = string_skip(field, 4);
                    push_minute_zeroes(arena, list, date_time->min);
                }
                
                else if (string_match(string_prefix(field, 3), string_u8_litexpr("mon"))){
                    field = string_skip(field, 3);
                    push_month_abrev(arena, list, date_time->mon);
                }
                else if (string_match(string_prefix(field, 3), string_u8_litexpr("day"))){
                    field = string_skip(field, 3);
                    push_day_ord(arena, list, date_time->day);
                }
                else if (string_match(string_prefix(field, 3), string_u8_litexpr("h24"))){
                    field = string_skip(field, 3);
                    push_hour_24(arena, list, date_time->hour);
                }
                
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("yy"))){
                    field = string_skip(field, 2);
                    push_year_abrev(arena, list, date_time->year);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("mm"))){
                    field = string_skip(field, 2);
                    push_month_num_zeros(arena, list, date_time->mon);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("dd"))){
                    field = string_skip(field, 2);
                    push_day_num_zeroes(arena, list, date_time->day);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("hh"))){
                    field = string_skip(field, 2);
                    push_hour_12_zeroes(arena, list, date_time->hour);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("mi"))){
                    field = string_skip(field, 2);
                    push_minute(arena, list, date_time->min);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("ss"))){
                    field = string_skip(field, 2);
                    push_second_zeroes(arena, list, date_time->sec);
                }
                else if (string_match(string_prefix(field, 2), string_u8_litexpr("ms"))){
                    field = string_skip(field, 2);
                    push_millisecond_zeroes(arena, list, date_time->msec);
                }
                
                else if (string_match(string_prefix(field, 1), string_u8_litexpr("m"))){
                    field = string_skip(field, 1);
                    push_month_num(arena, list, date_time->mon);
                }
                else if (string_match(string_prefix(field, 1), string_u8_litexpr("d"))){
                    field = string_skip(field, 1);
                    push_day_num(arena, list, date_time->day);
                }
                else if (string_match(string_prefix(field, 1), string_u8_litexpr("h"))){
                    field = string_skip(field, 1);
                    push_hour_12(arena, list, date_time->hour);
                }
                else if (string_match(string_prefix(field, 1), string_u8_litexpr("s"))){
                    field = string_skip(field, 1);
                    push_second(arena, list, date_time->sec);
                }
                
                else{
                    string_list_push(arena, list, SCu8(start, ptr));
                    break;
                }
            }
        }
        else{
            u8 *start = ptr;
            for (;ptr < end; ptr += 1){
                if (character_is_alpha_numeric(*ptr)){
                    break;
                }
            }
            string_list_push(arena, list, SCu8(start, ptr));
        }
    }
}

String_Const_u8
date_time_format(Arena *arena, String_Const_u8 format, Date_Time *date_time){
    List_String_Const_u8 list = {};
    date_time_format(arena, &list, format, date_time);
    return(string_list_flatten(arena, list));
}
String_Const_u8
date_time_format(Arena *arena, const char *format, Date_Time *date_time){
    return(date_time_format(arena, SCu8(format), date_time));
}

}

global i64 check_count = 0;
global i32 fail_count = 0;

function void
check_one(Arena *arena, Date_Time *dt){
    Temp_Memory temp = begin_temp(arena);
    String_Const_u8 a = old::date_time_format(arena, "month day yyyy h:mimi ampm", dt);
    String_Const_u8 b = date_time_format(arena, dt);
    check_count += 1;
    if (!string_match(a, b)){
        fail_count += 1;
        if (fail_count < 20){
            printf("FAIL: %u-%u-%u %u:%u: old \"%.*s\" new \"%.*s\"\n",
                   dt->year, dt->mon, dt->day, dt->hour, dt->min, string_expand(a), string_expand(b));
        }
    }
    end_temp(temp);
}

int
main(void){
    Arena arena = make_arena_malloc();
    u32 years[] = {0, 99, 2000, 2026, max_u32};
    for (i32 y = 0; y < ArrayCount(years); y += 1){
        for (u32 mon = 0; mon < 12; mon += 1){
            for (u32 day = 0; day < 31; day += 1){
                for (u32 hour = 0; hour < 24; hour += 1){
                    for (u32 min = 0; min < 60; min += 1){
                        Date_Time dt = {};
                        dt.year = years[y];
                        dt.mon = (u8)mon;
                        dt.day = (u8)day;
                        dt.hour = (u8)hour;
                        dt.min = (u8)min;
                        dt.sec = (u8)(min % 61);
                        dt.msec = (u16)(min*17);
                        check_one(&arena, &dt);
                    }
                }
            }
        }
    }
    // Every byte value of each field, the others random (xorshift64*).
    u64 s = 0x5ED0DA7Eu;
    for (i32 i = 0; i < 200000; i += 1){
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        u64 r = s*2685821657736338717ull;
        Date_Time dt = {};
        dt.year = (u32)(r >> 32);
        dt.mon = (u8)(r);
        dt.day = (u8)(r >> 8);
        dt.hour = (u8)(r >> 16);
        dt.min = (u8)(r >> 24);
        dt.sec = (u8)(r >> 3);
        dt.msec = (u16)(r >> 5);
        switch (i % 4){
            case 0: dt.mon = (u8)(i/4); break;
            case 1: dt.day = (u8)(i/4); break;
            case 2: dt.hour = (u8)(i/4); break;
            case 3: dt.min = (u8)(i/4); break;
        }
        check_one(&arena, &dt);
    }
    printf("%s: %lld dates, %d differ\n", fail_count == 0?"PASS":"FAIL", (long long)check_count, fail_count);
    return(fail_count == 0?0:1);
}

// BOTTOM
