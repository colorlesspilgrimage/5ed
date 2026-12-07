/*
 * 5ed tables
 */

// TOP

#include "base/5ed_base.h"


u64
table_hash(String_Const_u8 key){
    return(table_hash_u8((u8*)key.str, key.size) | bit_64);
}

extern const u64 table_empty_slot = 0;
extern const u64 table_erased_slot = 1;

extern const u64 table_empty_key = 0;
extern const u64 table_erased_key = max_u64;

extern const u32 table_empty_u32_key = 0;
extern const u32 table_erased_u32_key = max_u32;

////////////////////////////////

// Key traits: the hash of a key, the erased mark, and where a slot keeps its
// mark (keys for integer keys, hashes for string keys).

function u64
table_key_hash(u64 key){
    return(key);
}

function u64
table_key_hash(String_Const_u8 key){
    return(table_hash(key));
}

function u64
table_erased_mark(u64 *keys){
    return(table_erased_key);
}

function u64
table_erased_mark(u32 *keys){
    return(table_erased_u32_key);
}

function u64
table_erased_mark(String_Const_u8 *keys){
    return(table_erased_slot);
}

template <typename K, typename V>
function u64
table_mark(Table<K, V> *table, u32 index){
    return(table->keys[index]);
}

template <typename V>
function u64
table_mark(Table<String_Const_u8, V> *table, u32 index){
    return(table->hashes[index]);
}

template <typename K, typename V>
function b32
table_key_match(Table<K, V> *table, u32 index, K key){
    return(true);
}

template <typename V>
function b32
table_key_match(Table<String_Const_u8, V> *table, u32 index, String_Const_u8 key){
    return(data_match(key, table->keys[index]));
}

template <typename K, typename V>
function void
table_set_slot(Table<K, V> *table, u32 index, u64 mark, K key){
    table->keys[index] = (K)mark;
}

template <typename V>
function void
table_set_slot(Table<String_Const_u8, V> *table, u32 index, u64 mark, String_Const_u8 key){
    table->hashes[index] = mark;
    table->keys[index] = key;
}

// Upstream differences, kept: the string table refuses only a null key, and
// Table_u64_Data refuses only key 0 and marks an erased slot empty.

template <typename K, typename V>
function b32
table_key_insertable(Table<K, V> *table, K key){
    return(key != 0 && key != (K)table_erased_mark(table->keys));
}

template <typename V>
function b32
table_key_insertable(Table<String_Const_u8, V> *table, String_Const_u8 key){
    return(key.str != 0);
}

function b32
table_key_insertable(Table_u64_Data *table, u64 key){
    return(key != table_empty_key);
}

template <typename K, typename V>
function u64
table_erase_mark(Table<K, V> *table){
    return(table_erased_mark(table->keys));
}

function u64
table_erase_mark(Table_u64_Data *table){
    return(table_empty_key);
}

////////////////////////////////

template <typename K, typename V>
Table<K, V>
make_table__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location){
    Table<K, V> table = {};
    table.allocator = allocator;
    slot_count = clamp_bot(8, slot_count);
    // Only string keys keep hashes.
    u64 hash_size = (table_erased_mark((K*)0) == table_erased_slot)?sizeof(u64):0;
    String_Const_u8 mem = base_allocate__inner(allocator, slot_count*(hash_size + sizeof(*table.keys) + sizeof(*table.vals)), location);
    block_zero(mem.str, mem.size);
    table.memory = mem.str;
    if (hash_size > 0){
        table.hashes = (u64*)table.memory;
    }
    table.keys = (K*)(mem.str + slot_count*hash_size);
    table.vals = (V*)(table.keys + slot_count);
    table.slot_count = slot_count;
    table.used_count = 0;
    table.dirty_count = 0;
    return(table);
}

template <typename K, typename V>
void
table_free(Table<K, V> *table){
    base_free(table->allocator, table->memory);
    block_zero_struct(table);
}

template <typename K, typename V>
Table_Lookup
table_lookup(Table<K, V> *table, typename Table<K, V>::Key key){
    Table_Lookup result = {};
    u64 hash = table_key_hash(key);
    u64 erased = table_erased_mark(table->keys);
    u32 slot_count = table->slot_count;
    if (hash != table_empty_slot && hash != erased && slot_count > 0){
        u32 first_index = hash % slot_count;
        u32 index = first_index;
        result.hash = hash;
        for (;;){
            u64 mark = table_mark(table, index);
            if (hash == mark && table_key_match(table, index, key)){
                result.index = index;
                result.found_match = true;
                result.found_empty_slot = false;
                result.found_erased_slot = false;
                break;
            }
            if (mark == table_empty_slot){
                if (!result.found_erased_slot){
                    result.index = index;
                    result.found_empty_slot = true;
                }
                break;
            }
            if (mark == erased){
                if (!result.found_erased_slot){
                    result.index = index;
                    result.found_erased_slot = true;
                }
            }
            index += 1;
            if (index >= slot_count){
                index = 0;
            }
            if (index == first_index){
                break;
            }
        }
    }
    return(result);
}

template <typename K, typename V>
b32
table_read(Table<K, V> *table, Table_Lookup lookup, typename Table<K, V>::Val *val_out){
    b32 result = false;
    if (lookup.found_match){
        *val_out = table->vals[lookup.index];
        result = true;
    }
    return(result);
}

template <typename K, typename V>
b32
table_read(Table<K, V> *table, typename Table<K, V>::Key key, typename Table<K, V>::Val *val_out){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_read(table, lookup, val_out));
}

template <typename K, typename V>
function void
table_insert__inner(Table<K, V> *table, Table_Lookup lookup, K key, V val){
    Assert(lookup.found_empty_slot || lookup.found_erased_slot);
    table_set_slot(table, lookup.index, lookup.hash, key);
    table->vals[lookup.index] = val;
    table->used_count += 1;
    if (lookup.found_empty_slot){
        table->dirty_count += 1;
    }
}

template <typename K, typename V>
function b32
table_rehash(Table<K, V> *dst, Table<K, V> *src){
    b32 result = false;
    u32 src_slot_count = src->slot_count;
    if ((dst->dirty_count + src->used_count)*8 < dst->slot_count*7){
        u64 erased = table_erased_mark(src->keys);
        for (u32 i = 0; i < src_slot_count; i += 1){
            u64 mark = table_mark(src, i);
            if (mark != table_empty_slot && mark != erased){
                K key = src->keys[i];
                Table_Lookup lookup = table_lookup(dst, key);
                table_insert__inner(dst, lookup, key, src->vals[i]);
            }
        }
        result = true;
    }
    return(result);
}

template <typename K, typename V>
b32
table_insert(Table<K, V> *table, typename Table<K, V>::Key key, typename Table<K, V>::Val val){
    b32 result = false;
    if (table_key_insertable(table, key)){
        Table_Lookup lookup = table_lookup(table, key);
        if (!lookup.found_match){
            if ((table->dirty_count + 1)*8 >= table->slot_count*7){
                i32 new_slot_count = table->slot_count;
                if (table->used_count*2 >= table->slot_count){
                    new_slot_count = table->slot_count*4;
                }
                Table<K, V> new_table = make_table__inner<K, V>(table->allocator, new_slot_count, file_name_line_number_lit_u8);
                table_rehash(&new_table, table);
                table_free(table);
                *table = new_table;
                lookup = table_lookup(table, key);
                Assert(lookup.found_empty_slot);
            }
            table_insert__inner(table, lookup, key, val);
            result = true;
        }
    }
    return(result);
}

template <typename K, typename V>
b32
table_erase(Table<K, V> *table, Table_Lookup lookup){
    b32 result = false;
    if (lookup.found_match){
        table_set_slot(table, lookup.index, table_erase_mark(table), K{});
        block_zero_struct(&table->vals[lookup.index]);
        table->used_count -= 1;
        result = true;
    }
    return(result);
}

template <typename K, typename V>
b32
table_erase(Table<K, V> *table, typename Table<K, V>::Key key){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_erase(table, lookup));
}

template <typename K, typename V>
void
table_clear(Table<K, V> *table){
    block_zero_dynamic_array(table->keys, table->slot_count);
    block_zero_dynamic_array(table->vals, table->slot_count);
    if (table->hashes != 0){
        // Upstream: only the string table resets its counts.
        block_zero_dynamic_array(table->hashes, table->slot_count);
        table->used_count = 0;
        table->dirty_count = 0;
    }
}

#define TABLE_INSTANTIATE(K, V) \
template Table<K, V> make_table__inner<K, V>(Base_Allocator*, u32, String_Const_u8); \
template void table_free(Table<K, V>*); \
template Table_Lookup table_lookup(Table<K, V>*, K); \
template b32 table_read(Table<K, V>*, Table_Lookup, V*); \
template b32 table_read(Table<K, V>*, K, V*); \
template b32 table_insert(Table<K, V>*, K, V); \
template b32 table_erase(Table<K, V>*, Table_Lookup); \
template b32 table_erase(Table<K, V>*, K); \
template void table_clear(Table<K, V>*);

TABLE_INSTANTIATE(u64, u64)
TABLE_INSTANTIATE(u32, u16)
TABLE_INSTANTIATE(String_Const_u8, u64)
TABLE_INSTANTIATE(u64, String_Const_u8)

// BOTTOM
