/*
 * 5ed base types
 */

// TOP

#if !defined(FIVEED_BASE_TYPES)
#define FIVEED_BASE_TYPES

////////////////////////////////

#if !defined(__GNUC__) || !defined(__gnu_linux__) || !defined(__x86_64__)
# error 5ed supports GCC on x86-64 Linux only
#endif

#if !defined(SHIP_MODE)
#define SHIP_MODE 0
#else
#undef SHIP_MODE
#define SHIP_MODE 1
#endif

////////////////////////////////

#include <stdint.h>

typedef int8_t i8;
typedef int16_t i16;
typedef int32_t i32;
typedef int64_t i64;

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef uint64_t u64;

typedef i8 b8;
typedef i32 b32;
typedef i64 b64;

typedef float f32;
typedef double f64;

typedef void Void_Func(void);

#define glue_(a,b) a##b
#define glue(a,b) glue_(a,b)

#define stringify_(a) #a
#define stringify(a) stringify_(a)


#define function static

#define internal static
#define local_persist static
// Tables in headers are unused in some translation units.
#define global static __attribute__((unused))
#define local_const static const
#define global_const static const
#define external extern "C"

#define ArrayCount(a) ((i32)((sizeof(a))/(sizeof(*a))))
#define ArraySafe(a,i) ((a)[(i)%ArrayCount(a)])
#define FixSize(s) struct{ u8 __size_fixer__[s]; }

#define PtrDif(a,b) ((u8*)(a) - (u8*)(b))
#define PtrAsInt(a) PtrDif(a,0)
#define Member(S,m) (((S*)0)->m)
#define OffsetOfMember(S,m) PtrAsInt(&Member(S,m))
#define CastFromMember(S,m,ptr) (S*)( (u8*)(ptr) - OffsetOfMember(S,m) )
#define IntAsPtr(a) (void*)(((u8*)0) + a)

#define Stmnt(s) do{ s }while(0)

// AssertBreak stops the program. Replace it to change assert behavior.
// AssertAlways stays active in SHIP_MODE. Use it rarely.
// AssertMessage always stops and keeps a message.
// InvalidPath and NotImplemented use AssertMessage.
// Static asserts use compile-time constants and fail the build.
// Disambiguate avoids a name clash in static asserts.

#define AssertBreak(m) (*((i32*)0) = 0xA11E)
#define AssertAlways(c) Stmnt( if (!(c)) { AssertBreak(c); } )
#define AssertMessageAlways(m) AssertBreak(m)
#define StaticAssertDisambiguateAlways(c,d) char glue(__ignore__, glue(__LINE__, d))[(c)?1:-1];
#define StaticAssertAlways(c) StaticAssertDisambiguateAlways(c,__default__)

#if !SHIP_MODE
#define Assert(c) AssertAlways(c)
#define AssertMessage(m) AssertMessageAlways(m)
#define StaticAssertDisambiguate(c,d) StaticAssertDisambiguateAlways(c,d)
#define StaticAssert(c) StaticAssertAlways(c)
#else
#define Assert(c)
#define AssertMessage(m)
#define StaticAssertDisambiguate(c,d)
#define StaticAssert(c)
#endif

#define AssertImplies(a,b) Assert(!(a) || (b))
#define InvalidPath AssertMessage("invalid path")
#define NotImplemented AssertMessage("not implemented")

#define  B(x)  (x)
#define KB(x) ((x) << 10)
#define TB(x) (((u64)x) << 40)

#define Thousand(x) ((x)*1000)
#define Million(x)  ((x)*1000000)

#define HasFlag(fi,fl) (((fi)&(fl))!=0)
#define AddFlag(fi,fl) ((fi)|=(fl))
#define RemFlag(fi,fl) ((fi)&=(~(fl)))
#define MovFlag(fi1,fl1,fi2,fl2) ((HasFlag(fi1,fl1))?(AddFlag(fi2,fl2)):(fi2))

#define Swap(t,a,b) do { t glue(hidden_temp_,__LINE__) = a; a = b; b = glue(hidden_temp_,__LINE__); } while(0)

#define Max(a,b) (((a)>(b))?(a):(b))
#define Min(a,b) (((a)<(b))?(a):(b))
#define clamp_top(a,b) Min(a,b)
#define clamp_bot(a,b) Max(a,b)
#define clamp_(a,x,b) ((a>x)?a:((b<x)?b:x))
#define clamp(a,x,b) clamp_((a),(x),(b))

global_const u8 max_u8 = 0xFF;
global_const u16 max_u16 = 0xFFFF;
global_const u32 max_u32 = 0xFFFFFFFF;
global_const u64 max_u64 = 0xFFFFFFFFFFFFFFFF;

global_const i32 max_i32 = 2147483647;
global_const i64 max_i64 = 9223372036854775807;

global_const i64 min_i64 = -9223372036854775807 - 1;

global_const f32 max_f32 = 3.402823466e+38f;
global_const f32 epsilon_f32 = 5.96046448e-8f;

global_const f32 pi_f32 = 3.14159265359f;

#define line_number_as_string stringify(__LINE__)
#define file_name_line_number __FILE__ ":" line_number_as_string ":"

#define require(c) Stmnt( if (!(c)){ return(0); } )

////////////////////////////////

global_const u64 bit_64 = 0x8000000000000000;

global_const u32 bitmask_2  = 0x00000003;
global_const u32 bitmask_3  = 0x00000007;
global_const u32 bitmask_4  = 0x0000000f;
global_const u32 bitmask_5  = 0x0000001f;
global_const u32 bitmask_6  = 0x0000003f;

////////////////////////////////

struct Node{
  Node *next;
  Node *prev;
};
union SNode{
  SNode *next;
  SNode *prev;
};

#define dll_init_sentinel_NP_(s,next,prev) s->next=s,s->prev=s
#define dll_insert_NP_(p,n1,n2,next,prev) n2->next=p->next,n1->prev=p,p->next->prev=n2,p->next=n1
#define dll_remove_NP_(n1,n2,next,prev) n2->next->prev=n1->prev,n1->prev->next=n2->next,n2->next=n1->prev=0

#define dll_init_sentinel_(s) dll_init_sentinel_NP_(s,next,prev)
#define dll_insert_(p,n) dll_insert_NP_(p,n,n,next,prev)
#define dll_insert_back_(p,n) dll_insert_NP_(p,n,n,prev,next)
#define dll_insert_multiple_back_(p,n1,n2) dll_insert_NP_(p,n2,n1,prev,next)
#define dll_remove_(n) dll_remove_NP_(n,n,next,prev)
#define dll_remove_multiple_(n1,n2) dll_remove_NP_(n1,n2,next,prev)

#define dll_init_sentinel(s) (dll_init_sentinel_((s)))
#define dll_insert(p,n) (dll_insert_((p),(n)))
#define dll_insert_back(p,n) (dll_insert_back_((p),(n)))
#define dll_insert_multiple_back(p,n1,n2) (dll_insert_multiple_back_((p),(n1),(n2)))
#define dll_remove(n) (dll_remove_((n)))
#define dll_remove_multiple(n1,n2) (dll_remove_multiple_((n1),(n2)))

#define sll_stack_push_(h,n) n->next=h,h=n
#define sll_stack_pop_(h) h=h->next
#define sll_queue_push_multiple_(f,l,ff,ll) if(ll){if(f){l->next=ff;}else{f=ff;}l=ll;l->next=0;}
#define sll_queue_push_(f,l,n) sll_queue_push_multiple_(f,l,n,n)
#define sll_queue_pop_(f,l) if (f==l) { f=l=0; } else { f=f->next; }

#define sll_stack_push(h,n) (sll_stack_push_((h),(n)))
#define sll_stack_pop(h) (sll_stack_pop_((h)))
#define sll_queue_push_multiple(f,l,ff,ll) Stmnt( sll_queue_push_multiple_((f),(l),(ff),(ll)) )
#define sll_queue_push(f,l,n) Stmnt( sll_queue_push_((f),(l),(n)) )
#define sll_queue_pop(f,l) Stmnt( sll_queue_pop_((f),(l)) )

#define zdll_push_back_NP_(f,l,n,next,prev) ((f==0)?(n->next=n->prev=0,f=l=n):(n->prev=l,n->next=0,l->next=n,l=n))
#define zdll_remove_back_NP_(f,l,next,prev) ((f==l)?(f=l=0):(l->prev->next=0,l=l->prev))
#define zdll_remove_NP_(f,l,n,next,prev)       \
((l==n)?(zdll_remove_back_NP_(f,l,next,prev))  \
:(f==n)?(zdll_remove_back_NP_(l,f,prev,next)) \
:       (dll_remove_NP_(n,n,next,prev)))

#define zdll_push_back(f,l,n) zdll_push_back_NP_((f),(l),(n),next,prev)
#define zdll_push_front(f,l,n) zdll_push_back_NP_((l),(f),(n),prev,next)
#define zdll_remove(f,l,n) zdll_remove_NP_((f),(l),(n),next,prev)

////////////////////////////////

union Vec2_i32{
  struct{
    i32 x;
    i32 y;
  };
  i32 v[2];
};
union Vec3_i32{
  struct{
    i32 x;
    i32 y;
    i32 z;
  };
  struct{
    i32 r;
    i32 g;
    i32 b;
  };
  i32 v[3];
};
union Vec2_f32{
  struct{
    f32 x;
    f32 y;
  };
  f32 v[2];
};
union Vec3_f32{
  struct{
    f32 x;
    f32 y;
    f32 z;
  };
  struct{
    f32 r;
    f32 g;
    f32 b;
  };
  f32 v[3];
};
union Vec4_f32{
  struct{
    f32 x;
    f32 y;
    f32 z;
    f32 w;
  };
  struct{
    f32 r;
    f32 g;
    f32 b;
    f32 a;
  };
  struct{
    f32 h;
    f32 s;
    f32 l;
    f32 __a;
  };
  f32 v[4];
};

union Range_i32{
  struct{
    i32 min;
    i32 max;
  };
  struct{
    i32 start;
    i32 end;
  };
  struct{
    i32 first;
    i32 one_past_last;
  };
};
union Range_i64{
  struct{
    i64 min;
    i64 max;
  };
  struct{
    i64 start;
    i64 end;
  };
  struct{
    i64 first;
    i64 one_past_last;
  };
};
union Range_u64{
  struct{
    u64 min;
    u64 max;
  };
  struct{
    u64 start;
    u64 end;
  };
  struct{
    u64 first;
    u64 one_past_last;
  };
};
union Range_f32{
  struct{
    f32 min;
    f32 max;
  };
  struct{
    f32 start;
    f32 end;
  };
  struct{
    f32 first;
    f32 one_past_last;
  };
};

struct Range_i32_Array{
  Range_i32 *ranges;
  i32 count;
};
struct Range_i64_Array{
  Range_i64 *ranges;
  i32 count;
};

union Rect_i32{
  struct{
    i32 x0;
    i32 y0;
    i32 x1;
    i32 y1;
  };
  struct{
    Vec2_i32 p0;
    Vec2_i32 p1;
  };
  Vec2_i32 p[2];
};
union Rect_f32{
  struct{
    f32 x0;
    f32 y0;
    f32 x1;
    f32 y1;
  };
  struct{
    Vec2_f32 p0;
    Vec2_f32 p1;
  };
  Vec2_f32 p[2];
};

union Rect_f32_Pair{
  struct{
    Rect_f32 a;
    Rect_f32 b;
  };
  struct{
    Rect_f32 min;
    Rect_f32 max;
  };
  struct{
    Rect_f32 e[2];
  };
};

typedef u32 ARGB_Color;

////////////////////////////////

struct u64_Array{
  u64 *vals;
  i32 count;
};

////////////////////////////////

typedef i32 String_Fill_Terminate_Rule;
enum{
  StringFill_NoTerminate = 0,
  StringFill_NullTerminate = 1,
};
typedef u32 String_Separator_Flag;
enum{
  StringSeparator_NoFlags = 0,
};
enum{
  StringSeparator_BeforeFirst = 1,
  StringSeparator_AfterLast = 2,
};
typedef i32 String_Match_Rule;
enum{
  StringMatch_Exact = 0,
  StringMatch_CaseInsensitive = 1,
};

struct String_Const_u8{
  u8 *str;
  u64 size;
};

typedef String_Const_u8 String8;

struct String_Const_u8_Array{
  union{
    String_Const_u8 *strings;
    String_Const_u8 *vals;
  };
  i32 count;
};

typedef String_Const_u8_Array String8Array;

#define str8_lit(s) {(u8*)(s), sizeof(s) - 1}

struct Node_String_Const_u8{
  Node_String_Const_u8 *next;
  String_Const_u8 string;
};
struct List_String_Const_u8{
  Node_String_Const_u8 *first;
  Node_String_Const_u8 *last;
  u64 total_size;
  i32 node_count;
};

typedef Node_String_Const_u8 String8Node;
typedef List_String_Const_u8 String8List;

struct String_u8{
  union{
    String_Const_u8 string;
    struct{
      u8 *str;
      u64 size;
    };
  };
  u64 cap;
};

typedef i32 Line_Ending_Kind;
enum{
  LineEndingKind_Binary,
  LineEndingKind_LF,
  LineEndingKind_CRLF,
};

struct Character_Consume_Result{
  u32 inc;
  u32 codepoint;
};

global u32 nonchar_min = 0xFDD0;
global u32 nonchar_max = 0xFDEF;

////////////////////////////////

typedef u32 Access_Flag;
enum{
  AccessFlag_Read  = 1,
  AccessFlag_Write = 2,
  AccessFlag_Exec  = 4,
};

typedef i32 Dimension;
enum{
  Dimension_X = 0,
  Dimension_Y = 1,
  Dimension_Z = 2,
  Dimension_W = 3,
};

typedef i32 Side;
enum{
  Side_Min = 0,
  Side_Max = 1,
};

typedef i32 Scan_Direction;
enum{
  Scan_Backward = -1,
  Scan_Forward  =  1,
};

////////////////////////////////

struct Date_Time{
  u32 year; // Real year, no adjustment
  u8 mon;   // [0,11]
  u8 day;   // [0,30]
  u8 hour;  // [0,23]
  u8 min;   // [0,59]
  u8 sec;   // [0,60]
  u16 msec; // [0,999]
};

global String_Const_u8 month_full_name[] = {
  str8_lit("January"),
  str8_lit("February"),
  str8_lit("March"),
  str8_lit("April"),
  str8_lit("May"),
  str8_lit("June"),
  str8_lit("July"),
  str8_lit("August"),
  str8_lit("September"),
  str8_lit("October"),
  str8_lit("November"),
  str8_lit("December"),
};

global String_Const_u8 ordinal_numeric_name[] = {
  str8_lit("1st"),
  str8_lit("2nd"),
  str8_lit("3rd"),
  str8_lit("4th"),
  str8_lit("5th"),
  str8_lit("6th"),
  str8_lit("7th"),
  str8_lit("8th"),
  str8_lit("9th"),
  str8_lit("10th"),
  str8_lit("11th"),
  str8_lit("12th"),
  str8_lit("13th"),
  str8_lit("14th"),
  str8_lit("15th"),
  str8_lit("16th"),
  str8_lit("17th"),
  str8_lit("18th"),
  str8_lit("19th"),
  str8_lit("20th"),
  str8_lit("21st"),
  str8_lit("22nd"),
  str8_lit("23rd"),
  str8_lit("24th"),
  str8_lit("25th"),
  str8_lit("26th"),
  str8_lit("27th"),
  str8_lit("28th"),
  str8_lit("29th"),
  str8_lit("30th"),
  str8_lit("31st"),
  str8_lit("32nd"),
  str8_lit("33rd"),
  str8_lit("34th"),
  str8_lit("35th"),
  str8_lit("36th"),
  str8_lit("37th"),
  str8_lit("38th"),
  str8_lit("39th"),
  str8_lit("40th"),
  str8_lit("41st"),
  str8_lit("42nd"),
  str8_lit("43rd"),
  str8_lit("44th"),
  str8_lit("45th"),
  str8_lit("46th"),
  str8_lit("47th"),
  str8_lit("48th"),
  str8_lit("49th"),
  str8_lit("50th"),
  str8_lit("51st"),
  str8_lit("52nd"),
  str8_lit("53rd"),
  str8_lit("54th"),
  str8_lit("55th"),
  str8_lit("56th"),
  str8_lit("57th"),
  str8_lit("58th"),
  str8_lit("59th"),
  str8_lit("60th"),
  str8_lit("61st"),
  str8_lit("62nd"),
  str8_lit("63rd"),
  str8_lit("64th"),
  str8_lit("65th"),
  str8_lit("66th"),
  str8_lit("67th"),
  str8_lit("68th"),
  str8_lit("69th"),
  str8_lit("70th"),
  str8_lit("71st"),
  str8_lit("72nd"),
  str8_lit("73rd"),
  str8_lit("74th"),
  str8_lit("75th"),
  str8_lit("76th"),
  str8_lit("77th"),
  str8_lit("78th"),
  str8_lit("79th"),
  str8_lit("80th"),
  str8_lit("81st"),
  str8_lit("82nd"),
  str8_lit("83rd"),
  str8_lit("84th"),
  str8_lit("85th"),
  str8_lit("86th"),
  str8_lit("87th"),
  str8_lit("88th"),
  str8_lit("89th"),
  str8_lit("90th"),
  str8_lit("91st"),
  str8_lit("92nd"),
  str8_lit("93rd"),
  str8_lit("94th"),
  str8_lit("95th"),
  str8_lit("96th"),
  str8_lit("97th"),
  str8_lit("98th"),
  str8_lit("99th"),
  str8_lit("100th"),
};

////////////////////////////////

typedef void *Base_Allocator_Reserve_Signature(void *user_data, u64 size, u64 *size_out, String_Const_u8 location);
typedef void  Base_Allocator_Commit_Signature(void *user_data, void *ptr, u64 size);
typedef void  Base_Allocator_Uncommit_Signature(void *user_data, void *ptr, u64 size);
typedef void  Base_Allocator_Free_Signature(void *user_data, void *ptr);
typedef void  Base_Allocator_Set_Access_Signature(void *user_data, void *ptr, u64 size, Access_Flag flags);
struct Base_Allocator{
  Base_Allocator_Reserve_Signature *reserve;
  Base_Allocator_Commit_Signature *commit;
  Base_Allocator_Uncommit_Signature *uncommit;
  Base_Allocator_Free_Signature *free;
  Base_Allocator_Set_Access_Signature *set_access;
  void *user_data;
};

struct Cursor{
  u8 *base;
  u64 pos;
  u64 cap;
};
struct Temp_Memory_Cursor{
  Cursor *cursor;
  u64 pos;
};
struct Cursor_Node{
  union{
    Cursor_Node *next;
    Cursor_Node *prev;
  };
  Cursor cursor;
};
struct Arena{
  Base_Allocator *base_allocator;
  Cursor_Node *cursor_node;
  u64 chunk_size;
  u64 alignment;
};
struct Temp_Memory_Arena{
  Arena *arena;
  Cursor_Node *cursor_node;
  u64 pos;
};
typedef i32 Linear_Allocator_Kind;
enum{
  LinearAllocatorKind_Cursor,
  LinearAllocatorKind_Arena,
};
struct Temp_Memory{
  Linear_Allocator_Kind kind;
  union{
    Temp_Memory_Cursor temp_memory_cursor;
    Temp_Memory_Arena temp_memory_arena;
  };
};

////////////////////////////////

typedef u64 Profile_ID;
struct Profile_Record{
  Profile_Record *next;
  Profile_ID id;
  u64 time;
  String_Const_u8 location;
  String_Const_u8 name;
};

struct Profile_Thread{
  Profile_Thread *next;
  Profile_Record *first_record;
  Profile_Record *last_record;
  i32 record_count;
  i32 thread_id;
  String_Const_u8 name;
};

typedef u32 Profile_Enable_Flag;
enum{
  ProfileEnable_UserBit    = 0x1,
  ProfileEnable_InspectBit = 0x2,
};

// NOTE(allen): full definition in 5ed_profile.h, due to dependency on System_Mutex.
struct Profile_Global_List;

////////////////////////////////

typedef i32 Thread_Kind;
enum{
  ThreadKind_Main,
  ThreadKind_MainCoroutine,
  ThreadKind_AsyncTasks,
};

struct Arena_Node{
  Arena_Node *next;
  Arena_Node *prev;
  Arena arena;
  i32 ref_counter;
};

struct Thread_Context{
  Thread_Kind kind;
  Base_Allocator *allocator;
  Arena node_arena;
  Arena_Node *used_first;
  Arena_Node *used_last;
  Arena_Node *free_arenas;
  
  Base_Allocator *prof_allocator;
  Profile_ID prof_id_counter;
  Arena prof_arena;
  Profile_Record *prof_first;
  Profile_Record *prof_last;
  i32 prof_record_count;
  
  void *user_data;
};

struct Scratch_Block{
  Thread_Context *tctx;
  Arena *arena;
  Temp_Memory temp;
  
  Scratch_Block(struct Thread_Context *tctx);
  Scratch_Block(struct Thread_Context *tctx, Arena *a1);
  Scratch_Block(struct Application_Links *app);
  Scratch_Block(struct Application_Links *app, Arena *a1);
  ~Scratch_Block();
  operator Arena*();
};

struct Temp_Memory_Block{
  Temp_Memory temp;
  Temp_Memory_Block(Arena *arena);
  ~Temp_Memory_Block();
};

////////////////////////////////

struct Heap_Basic_Node{
  Heap_Basic_Node *next;
  Heap_Basic_Node *prev;
};

struct Heap_Node{
  union{
    struct{
      Heap_Basic_Node order;
      Heap_Basic_Node alloc;
      u64 size;
    };
    u8 force_size__[64];
  };
};

struct Heap{
  Arena arena_;
  Arena *arena;
  Heap_Basic_Node in_order;
  Heap_Basic_Node free_nodes;
  u64 used_space;
  u64 total_space;
};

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

typedef String_Const_u8 String_u8_Mod_Function_Type(String_Const_u8 string);
#endif

// BOTTOM

