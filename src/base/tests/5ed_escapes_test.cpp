/*
5ed_escapes_test.cpp - string_interpret_escapes against the old char version.
*/

// TOP

// Usage: test_escapes
// string_interpret_escapes used to work on the char string width
// (String_Const_char) and was rewritten for u8. This test keeps the old code
// (namespace old, below) and checks that both give the same bytes, the same
// size, a null terminator and the same arena use, on fixed cases and on
// seeded random strings made mostly of backslashes and escape letters.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <string.h>
#include <string>

// The char string width and the escape code from 5ed_base_types.h and
// 5ed_base_types.cpp before the change, verbatim apart from the namespace.
namespace old{

struct String_Const_char{
  char *str;
  u64 size;
};

struct String_char{
  union{
    String_Const_char string;
    struct{
      char *str;
      u64 size;
    };
  };
  u64 cap;
};

// The u8 overloads of SCu8 stay visible next to the old char one.
using ::SCu8;

String_char
Schar(char *str, u64 size, u64 cap){
    String_char string = {str, size, cap};
    return(string);
}

String_Const_char
SCchar(char *str, u64 size){
    String_Const_char string = {str, size};
    return(string);
}

String_Const_char
SCchar(String_Const_u8 str){
    return(SCchar((char*)str.str, str.size));
}

String_Const_u8
SCu8(String_Const_char str){
    return(SCu8((u8*)str.str, str.size));
}

String_Const_char
string_prefix(String_Const_char str, u64 size){
    size = clamp_top(size, str.size);
    str.size = size;
    return(str);
}

String_Const_char
string_skip(String_Const_char str, u64 n){
    n = clamp_top(n, str.size);
    str.str += n;;
    str.size -= n;
    return(str);
}

u64
string_find_first(String_Const_char str, u64 start_pos, char c){
    u64 i = start_pos;
    for (;i < str.size && c != str.str[i]; i += 1);
    return(i);
}

u64
string_find_first(String_Const_char str, char c){
    return(string_find_first(str, 0, c));
}

b32
string_append(String_char *dst, String_Const_char src){
    b32 result = false;
    u64 available = dst->cap - dst->size;
    if (src.size <= available){
        result = true;
    }
    u64 copy_size = clamp_top(src.size, available);
    block_copy(dst->str + dst->size, src.str, copy_size);
    dst->size += copy_size;
    return(result);
}

b32
string_append_character(String_char *dst, char c){
    return(string_append(dst, SCchar(&c, 1)));
}

String_Const_char
string_interpret_escapes(Arena *arena, String_Const_char string){
    char *space = push_array(arena, char, string.size + 1);
    String_char result = Schar(space, 0, string.size);
    for (;;){
        u64 back_slash_pos = string_find_first(string, '\\');
        string_append(&result, string_prefix(string, back_slash_pos));
        string = string_skip(string, back_slash_pos + 1);
        if (string.size == 0){
            break;
        }
        switch (string.str[0]){
            case '\\':
            {
                string_append_character(&result, '\\');
            }break;
            
            case 'n':
            {
                string_append_character(&result, '\n');
            }break;
            
            case 't':
            {
                string_append_character(&result, '\t');
            }break;
            
            case '"':
            {
                string_append_character(&result, '\"');
            }break;
            
            case '0':
            {
                string_append_character(&result, '\0');
            }break;
            
            default:
            {
                char c[2] = {'\\'};
                c[1] = string.str[0];
                string_append(&result, SCchar(c, 2));
            }break;
        }
        string = string_skip(string, 1);
    }
    result.str[result.size] = 0;
    pop_array(arena, char, result.cap - result.size);
    return(result.string);
}

String_Const_u8
string_interpret_escapes(Arena *arena, String_Const_u8 string){
    return(SCu8(string_interpret_escapes(arena, SCchar(string))));
}

}

global i64 check_count = 0;
global i32 fail_count = 0;

function u64
arena_pos(Arena *arena){
    return(arena->cursor_node == 0?0:arena->cursor_node->cursor.pos);
}

function void
check_one(const std::string &input){
    Arena a = make_arena_malloc();
    Arena b = make_arena_malloc();
    // The same arena state before the call.
    push_array(&a, u8, 1);
    push_array(&b, u8, 1);
    String_Const_u8 s = SCu8((u8*)input.data(), input.size());
    String_Const_u8 x = old::string_interpret_escapes(&a, s);
    String_Const_u8 y = string_interpret_escapes(&b, s);
    check_count += 1;
    b32 ok = (x.size == y.size &&
              memcmp(x.str, y.str, (size_t)x.size) == 0 &&
              y.str[y.size] == 0 &&
              arena_pos(&a) == arena_pos(&b));
    if (!ok){
        fail_count += 1;
        if (fail_count < 20){
            printf("FAIL: input of %d bytes:", (i32)input.size());
            for (char ch : input){
                printf(" %02x", (u8)ch);
            }
            printf("\n");
        }
    }
    linalloc_clear(&a);
    linalloc_clear(&b);
}

int
main(void){
    const char *fixed[] = {
        "", "\\", "\\\\", "\\\\\\", "\\n", "\\t", "\\\"", "\\0", "\\x", "\\a",
        "abc", "a\\nb\\tc", "\\n\\n\\n", "end\\", "\\\\n", "\\q\\", "\"quoted\"",
        "C:\\path\\to\\file", "tab\\tand\\\\slash", "\\0\\0",
    };
    for (i32 i = 0; i < ArrayCount(fixed); i += 1){
        check_one(std::string(fixed[i]));
    }
    // A NUL byte and high bytes in the input.
    check_one(std::string("a\0b\\n", 5));
    check_one(std::string("\\\xff\xfe\\\x80", 6));

    // Seeded random strings (xorshift64*).
    const char alphabet[] = "\\\\\\\\nt\"0xa \xff";
    u64 s = 0xE5CA9E5u;
    for (i32 i = 0; i < 300000; i += 1){
        std::string input;
        s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
        u64 r = s*2685821657736338717ull;
        i32 len = (i32)(r % 40);
        for (i32 j = 0; j < len; j += 1){
            s ^= s >> 12; s ^= s << 25; s ^= s >> 27;
            u64 q = s*2685821657736338717ull;
            if ((q >> 40) % 8 == 0){
                input.push_back((char)(q >> 16));
            }
            else{
                input.push_back(alphabet[(q >> 8) % (sizeof(alphabet) - 1)]);
            }
        }
        check_one(input);
    }
    printf("%s: %lld inputs, %d differ\n", fail_count == 0?"PASS":"FAIL", (long long)check_count, fail_count);
    return(fail_count == 0?0:1);
}

// BOTTOM
