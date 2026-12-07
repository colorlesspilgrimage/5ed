/*
 * 5ed tables
 */

// TOP

#if !defined(FIVEED_TABLES_H)
#define FIVEED_TABLES_H

struct Table_Lookup{
    u64 hash;
    u32 index;
    b8 found_match;
    b8 found_empty_slot;
    b8 found_erased_slot;
};

// Open addressing with linear probing. An integer key is its own hash and
// marks its slot in keys: 0 is empty, the largest value is erased. A string
// key keeps table_hash(key) (bit 63 set) in hashes: 0 is empty, 1 is erased.
// 5ed_table.cpp instantiates the four tables below.
template <typename K, typename V>
struct Table{
    typedef K Key;
    typedef V Val;
    Base_Allocator *allocator;
    void *memory;
    u64 *hashes;
    K *keys;
    V *vals;
    u32 slot_count;
    u32 used_count;
    u32 dirty_count;
};

typedef Table<u64, u64> Table_u64_u64;
typedef Table<u32, u16> Table_u32_u16;
typedef Table<String_Const_u8, u64> Table_Data_u64;
typedef Table<u64, String_Const_u8> Table_u64_Data;

#define make_table_u64_u64(a,s) make_table__inner<u64, u64>((a),(s),file_name_line_number_lit_u8)
#define make_table_u32_u16(a,s) make_table__inner<u32, u16>((a),(s),file_name_line_number_lit_u8)
#define make_table_Data_u64(a,s) make_table__inner<String_Const_u8, u64>((a),(s),file_name_line_number_lit_u8)
#define make_table_u64_Data(a,s) make_table__inner<u64, String_Const_u8>((a),(s),file_name_line_number_lit_u8)

u64
table_hash(String_Const_u8 key);
extern const u64 table_empty_slot;
extern const u64 table_erased_slot;
extern const u64 table_empty_key;
extern const u64 table_erased_key;
extern const u32 table_empty_u32_key;
extern const u32 table_erased_u32_key;
template <typename K, typename V> Table<K, V>
make_table__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location);
template <typename K, typename V> void
table_free(Table<K, V> *table);
template <typename K, typename V> Table_Lookup
table_lookup(Table<K, V> *table, typename Table<K, V>::Key key);
template <typename K, typename V> b32
table_read(Table<K, V> *table, Table_Lookup lookup, typename Table<K, V>::Val *val_out);
template <typename K, typename V> b32
table_read(Table<K, V> *table, typename Table<K, V>::Key key, typename Table<K, V>::Val *val_out);
template <typename K, typename V> b32
table_insert(Table<K, V> *table, typename Table<K, V>::Key key, typename Table<K, V>::Val val);
template <typename K, typename V> b32
table_erase(Table<K, V> *table, Table_Lookup lookup);
template <typename K, typename V> b32
table_erase(Table<K, V> *table, typename Table<K, V>::Key key);
template <typename K, typename V> void
table_clear(Table<K, V> *table);
#endif

// BOTTOM
