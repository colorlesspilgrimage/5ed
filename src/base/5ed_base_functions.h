#if !defined(FIVEED_5ED_BASE_FUNCTIONS_H)
#define FIVEED_5ED_BASE_FUNCTIONS_H

#include <math.h>

#define make_data_struct(s) make_data((s), sizeof(*(s)))
#define block_zero_struct(p) block_zero((p), sizeof(*(p)))
#define block_zero_array(a) block_zero((a), sizeof(a))
#define block_zero_dynamic_array(p,c) block_zero((p), sizeof(*(p))*(c))
#define block_copy_struct(d,s) block_copy((d), (s), sizeof(*(d)))
#define block_copy_dynamic_array(d,s,c) block_copy((d), (s), sizeof(*(d))*(c))
#define block_match_struct(a,b) block_match((a), (b), sizeof(*(a)))
#define block_copy_array_shift(d,s,r,h) block_copy_array_shift__inner((d),(s),sizeof(*(d)),(r),(h))
#define string_u8_litexpr(s) SCu8((u8*)(s), (u64)(sizeof(s) - 1))
#define string_expand(s) (i32)(s).size, (char*)(s).str
#define file_name_line_number_lit_u8 string_u8_litexpr(file_name_line_number)
#define base_allocate(a,s) base_allocate__inner((a), (s), file_name_line_number_lit_u8)
#define base_array_loc(a,T,c,l) (T*)(base_allocate__inner((a), sizeof(T)*(c), (l)).str)
#define base_array(a,T,c) base_array_loc(a,T,c, file_name_line_number_lit_u8)
#define push_array(a,T,c) ((T*)linalloc_wrap_unintialized(linalloc_push((a), sizeof(T)*(c), file_name_line_number_lit_u8)))
#define push_array_zero(a,T,c) ((T*)linalloc_wrap_zero(linalloc_push((a), sizeof(T)*(c), file_name_line_number_lit_u8)))
#define push_array_write(a,T,c,s) ((T*)linalloc_wrap_write(linalloc_push((a), sizeof(T)*(c), file_name_line_number_lit_u8), sizeof(T)*(c), (s)))
#define pop_array(a,T,c) (linalloc_pop((a), sizeof(T)*(c)))
#define push_align(a,b) (linalloc_align((a), (b)))
#define heap__sent_init(s) (s)->next=(s)->prev=(s)
#define heap__insert_next(p,n) ((n)->next=(p)->next,(n)->prev=(p),(n)->next->prev=(n),(p)->next=(n))
#define heap__insert_prev(p,n) ((n)->prev=(p)->prev,(n)->next=(p),(n)->prev->next=(n),(p)->prev=(n))
#define heap__remove(n) ((n)->next->prev=(n)->prev,(n)->prev->next=(n)->next)
#if !defined(DO_HEAP_CHECKS)
#define heap_assert_good(heap) ((void)(heap))
#endif
#define heap_array(heap, T, c) (T*)(heap_allocate((heap), sizeof(T)*(c)))
#define string_list_push_u8_lit(a,l,s) string_list_push((a), (l), string_u8_litexpr(s))

extern Range_i64 Ii64_neg_inf;
extern const Rect_f32 Rf32_negative_infinity;
extern String_Const_u8 string_u8_empty;
#if defined(DO_HEAP_CHECKS)
#endif
typedef String_Const_u8 String_u8_Mod_Function_Type(String_Const_u8 string);

extern const u8 utf8_class[32];
extern const u8 integer_symbols[];
extern const u8 integer_symbol_reverse[128];

#endif
