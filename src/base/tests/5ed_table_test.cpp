/*
5ed_table_test.cpp - Seeded random operations on the four hash tables.
*/

// TOP

// Usage: test_table [seed-count]
// Runs the same random operations on each table type of 5ed_table.h and on a
// copy of the implementation before the template (namespace old, below). After
// every operation the results and the whole table state (counts, and every
// slot of every array) must be equal, so hashing, probing, growth and slot
// order are the same. Lookups are also checked against a std::map.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <string.h>
#include <map>
#include <set>
#include <string>
#include <vector>

global i32 fail_count = 0;
global i64 check_count = 0;

#define CHECK(cond, ...) do{ \
check_count += 1; \
if (!(cond)){ \
fail_count += 1; \
if (fail_count < 20){ \
printf("FAIL: %s:%d: %s: ", __FILE__, __LINE__, #cond); \
printf(__VA_ARGS__); \
printf("\n"); \
} } } while(0)

// The table implementation before the template (5ed_table.cpp at d10b023),
// kept verbatim apart from the namespace and the growth call, which calls
// old::make_table_*__inner directly.
namespace old{

struct Table_u64_u64{
    Base_Allocator *allocator;
    void *memory;
    u64 *keys;
    u64 *vals;
    u32 slot_count;
    u32 used_count;
    u32 dirty_count;
};

struct Table_u32_u16{
    Base_Allocator *allocator;
    void *memory;
    u32 *keys;
    u16 *vals;
    u32 slot_count;
    u32 used_count;
    u32 dirty_count;
};

struct Table_Data_u64{
    Base_Allocator *allocator;
    void *memory;
    u64 *hashes;
    String_Const_u8 *keys;
    u64 *vals;
    u32 slot_count;
    u32 used_count;
    u32 dirty_count;
};

struct Table_u64_Data{
    Base_Allocator *allocator;
    void *memory;
    u64 *keys;
    String_Const_u8 *vals;
    u32 slot_count;
    u32 used_count;
    u32 dirty_count;
};

////////////////////////////////

Table_u64_u64
make_table_u64_u64__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location){
    Table_u64_u64 table = {};
    table.allocator = allocator;
    slot_count = clamp_bot(8, slot_count);
    String_Const_u8 mem = base_allocate__inner(allocator, slot_count*(sizeof(*table.keys) + sizeof(*table.vals)), location);
    block_zero(mem.str, mem.size);
    table.memory = mem.str;
    table.keys = (u64*)table.memory;
    table.vals = (u64*)(table.keys + slot_count);
    table.slot_count = slot_count;
    table.used_count = 0;
    table.dirty_count = 0;
    return(table);
}


void
table_free(Table_u64_u64 *table){
    base_free(table->allocator, table->memory);
    block_zero_struct(table);
}

template <typename Key>
Table_Lookup
table_lookup_probe(Key *keys, u32 slot_count, Key key, Key empty_key, Key erased_key){
    Table_Lookup result = {};
    if (key != empty_key && key != erased_key && slot_count > 0){
        u32 first_index = key % slot_count;
        u32 index = first_index;
        result.hash = key;
        for (;;){
            if (key == keys[index]){
                result.index = index;
                result.found_match = true;
                result.found_empty_slot = false;
                result.found_erased_slot = false;
                break;
            }
            if (empty_key == keys[index]){
                if (!result.found_erased_slot){
                    result.index = index;
                    result.found_empty_slot = true;
                }
                break;
            }
            if (erased_key == keys[index]){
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

Table_Lookup
table_lookup(Table_u64_u64 *table, u64 key){
    return(table_lookup_probe(table->keys, table->slot_count, key, table_empty_key, table_erased_key));
}

b32
table_read(Table_u64_u64 *table, Table_Lookup lookup, u64 *val_out){
    b32 result = false;
    if (lookup.found_match){
        *val_out = table->vals[lookup.index];
        result = true;
    }
    return(result);
}

b32
table_read(Table_u64_u64 *table, u64 key, u64 *val_out){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_read(table, lookup, val_out));
}

void
table_insert__inner(Table_u64_u64 *table, Table_Lookup lookup, u64 val){
    Assert(lookup.found_empty_slot || lookup.found_erased_slot);
    table->keys[lookup.index] = lookup.hash;
    table->vals[lookup.index] = val;
    table->used_count += 1;
    if (lookup.found_empty_slot){
        table->dirty_count += 1;
    }
}

b32
table_rehash(Table_u64_u64 *dst, Table_u64_u64 *src){
    b32 result = false;
    u32 src_slot_count = src->slot_count;
    if ((dst->dirty_count + src->used_count)*8 < dst->slot_count*7){
        u64 *src_keys = src->keys;
        for (u32 i = 0; i < src_slot_count; i += 1){
            u64 key = src_keys[i];
            if (key != table_empty_key &&
                key != table_erased_key){
                Table_Lookup lookup = table_lookup(dst, key);
                table_insert__inner(dst, lookup, src->vals[i]);
            }
        }
        result = true;
    }
    return(result);
}

b32
table_insert(Table_u64_u64 *table, u64 key, u64 val){
    b32 result = false;
    if (key != table_empty_key && key != table_erased_key){
        Table_Lookup lookup = table_lookup(table, key);
        if (!lookup.found_match){
            if ((table->dirty_count + 1)*8 >= table->slot_count*7){
                i32 new_slot_count = table->slot_count;
                if (table->used_count*2 >= table->slot_count){
                    new_slot_count = table->slot_count*4;
                }
                Table_u64_u64 new_table = old::make_table_u64_u64__inner(table->allocator, new_slot_count, string_u8_litexpr("old"));
                table_rehash(&new_table, table);
                table_free(table);
                *table = new_table;
                lookup = table_lookup(table, key);
                Assert(lookup.found_empty_slot);
            }
            table_insert__inner(table, lookup, val);
            result = true;
        }
    }
    return(result);
}

b32
table_erase(Table_u64_u64 *table, Table_Lookup lookup){
    b32 result = false;
    if (lookup.found_match){
        table->keys[lookup.index] = table_erased_key;
        table->vals[lookup.index] = 0;
        table->used_count -= 1;
        result = true;
    }
    return(result);
}

b32
table_erase(Table_u64_u64 *table, u64 key){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_erase(table, lookup));
}

void
table_clear(Table_u64_u64 *table){
    block_zero_dynamic_array(table->keys, table->slot_count);
    block_zero_dynamic_array(table->vals, table->slot_count);
}

////////////////////////////////

Table_u32_u16
make_table_u32_u16__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location){
    Table_u32_u16 table = {};
    table.allocator = allocator;
    slot_count = clamp_bot(8, slot_count);
    String_Const_u8 mem = base_allocate__inner(allocator, slot_count*(sizeof(*table.keys) + sizeof(*table.vals)), location);
    block_zero(mem.str, mem.size);
    table.memory = mem.str;
    table.keys = (u32*)table.memory;
    table.vals = (u16*)(table.keys + slot_count);
    table.slot_count = slot_count;
    table.used_count = 0;
    table.dirty_count = 0;
    return(table);
}


void
table_free(Table_u32_u16 *table){
    base_free(table->allocator, table->memory);
    block_zero_struct(table);
}

Table_Lookup
table_lookup(Table_u32_u16 *table, u32 key){
    return(table_lookup_probe(table->keys, table->slot_count, key, table_empty_u32_key, table_erased_u32_key));
}

b32
table_read(Table_u32_u16 *table, u32 key, u16 *val_out){
    b32 result = false;
    Table_Lookup lookup = table_lookup(table, key);
    if (lookup.found_match){
        *val_out = table->vals[lookup.index];
        result = true;
    }
    return(result);
}

void
table_insert__inner(Table_u32_u16 *table, Table_Lookup lookup, u32 key, u16 val){
    Assert(lookup.found_empty_slot || lookup.found_erased_slot);
    table->keys[lookup.index] = key;
    table->vals[lookup.index] = val;
    table->used_count += 1;
    if (lookup.found_empty_slot){
        table->dirty_count += 1;
    }
}

b32
table_rehash(Table_u32_u16 *dst, Table_u32_u16 *src){
    b32 result = false;
    u32 src_slot_count = src->slot_count;
    if ((dst->dirty_count + src->used_count)*8 < dst->slot_count*7){
        u32 *src_keys = src->keys;
        for (u32 i = 0; i < src_slot_count; i += 1){
            u32 key = src_keys[i];
            if (key != table_empty_u32_key && key != table_erased_u32_key){
                Table_Lookup lookup = table_lookup(dst, key);
                table_insert__inner(dst, lookup, key, src->vals[i]);
            }
        }
        result = true;
    }
    return(result);
}

b32
table_insert(Table_u32_u16 *table, u32 key, u16 val){
    b32 result = false;
    if (key != table_empty_u32_key && key != table_erased_u32_key){
        Table_Lookup lookup = table_lookup(table, key);
        if (!lookup.found_match){
            if ((table->dirty_count + 1)*8 >= table->slot_count*7){
                i32 new_slot_count = table->slot_count;
                if (table->used_count*2 >= table->slot_count){
                    new_slot_count = table->slot_count*4;
                }
                Table_u32_u16 new_table = old::make_table_u32_u16__inner(table->allocator, new_slot_count, string_u8_litexpr("old"));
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

////////////////////////////////

Table_Data_u64
make_table_Data_u64__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location){
    Table_Data_u64 table = {};
    table.allocator = allocator;
    slot_count = clamp_bot(8, slot_count);
    String_Const_u8 mem = base_allocate__inner(allocator, slot_count*(sizeof(*table.hashes) + sizeof(*table.keys) + sizeof(*table.vals)), location);
    block_zero(mem.str, mem.size);
    table.memory = mem.str;
    table.hashes = (u64*)table.memory;
    table.keys = (String_Const_u8*)(table.hashes + slot_count);
    table.vals = (u64*)(table.keys + slot_count);
    table.slot_count = slot_count;
    table.used_count = 0;
    table.dirty_count = 0;
    return(table);
}


void
table_free(Table_Data_u64 *table){
    base_free(table->allocator, table->memory);
    block_zero_struct(table);
}

Table_Lookup
table_lookup(Table_Data_u64 *table, String_Const_u8 key){
    Table_Lookup result = {};
    
    if (table->slot_count > 0){
        u64 *hashes = table->hashes;
        u32 slot_count = table->slot_count;
        
        u64 hash = table_hash(key);
        u32 first_index = hash % slot_count;
        u32 index = first_index;
        result.hash = hash;
        for (;;){
            if (hash == hashes[index]){
                if (data_match(key, table->keys[index])){
                    result.index = index;
                    result.found_match = true;
                    result.found_empty_slot = false;
                    result.found_erased_slot = false;
                    break;
                }
            }
            if (table_empty_slot == hashes[index]){
                if (!result.found_erased_slot){
                    result.index = index;
                    result.found_empty_slot = true;
                }
                break;
            }
            if (table_erased_slot == hashes[index]){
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

b32
table_read(Table_Data_u64 *table, Table_Lookup lookup, u64 *val_out){
    b32 result = false;
    if (lookup.found_match){
        *val_out = table->vals[lookup.index];
        result = true;
    }
    return(result);
}

b32
table_read(Table_Data_u64 *table, String_Const_u8 key, u64 *val_out){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_read(table, lookup, val_out));
}

void
table_insert__inner(Table_Data_u64 *table, Table_Lookup lookup, String_Const_u8 key, u64 val){
    Assert(lookup.found_empty_slot || lookup.found_erased_slot);
    table->hashes[lookup.index] = lookup.hash;
    table->keys[lookup.index] = key;
    table->vals[lookup.index] = val;
    table->used_count += 1;
    if (lookup.found_empty_slot){
        table->dirty_count += 1;
    }
}

b32
table_rehash(Table_Data_u64 *dst, Table_Data_u64 *src){
    b32 result = false;
    u32 src_slot_count = src->slot_count;
    if ((dst->dirty_count + src->used_count)*8 < dst->slot_count*7){
        u64 *src_hashes = src->hashes;
        for (u32 i = 0; i < src_slot_count; i += 1){
            if (HasFlag(src_hashes[i], bit_64)){
                String_Const_u8 key = src->keys[i];
                Table_Lookup lookup = table_lookup(dst, key);
                table_insert__inner(dst, lookup, key, src->vals[i]);
            }
        }
        result = true;
    }
    return(result);
}

b32
table_insert(Table_Data_u64 *table, String_Const_u8 key, u64 val){
    b32 result = false;
    if (key.str != 0){
        Table_Lookup lookup = table_lookup(table, key);
        if (!lookup.found_match){
            if ((table->dirty_count + 1)*8 >= table->slot_count*7){
                i32 new_slot_count = table->slot_count;
                if (table->used_count*2 >= table->slot_count){
                    new_slot_count = table->slot_count*4;
                }
                Table_Data_u64 new_table = old::make_table_Data_u64__inner(table->allocator, new_slot_count, string_u8_litexpr("old"));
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

b32
table_erase(Table_Data_u64 *table, String_Const_u8 key){
    b32 result = false;
    Table_Lookup lookup = table_lookup(table, key);
    if (lookup.found_match){
        table->hashes[lookup.index] = table_erased_slot;
        block_zero_struct(&table->keys[lookup.index]);
        table->vals[lookup.index] = 0;
        table->used_count -= 1;
        result = true;
    }
    return(result);
}

void
table_clear(Table_Data_u64 *table){
    block_zero_dynamic_array(table->hashes, table->slot_count);
    block_zero_dynamic_array(table->keys, table->slot_count);
    block_zero_dynamic_array(table->vals, table->slot_count);
    table->used_count = 0;
    table->dirty_count = 0;
}

////////////////////////////////

Table_u64_Data
make_table_u64_Data__inner(Base_Allocator *allocator, u32 slot_count, String_Const_u8 location){
    Table_u64_Data table = {};
    table.allocator = allocator;
    slot_count = clamp_bot(8, slot_count);
    String_Const_u8 mem = base_allocate__inner(allocator, slot_count*(sizeof(*table.keys) + sizeof(*table.vals)), location);
    block_zero(mem.str, mem.size);
    table.memory = mem.str;
    table.keys = (u64*)table.memory;
    table.vals = (String_Const_u8*)(table.keys + slot_count);
    table.slot_count = slot_count;
    table.used_count = 0;
    table.dirty_count = 0;
    return(table);
}


void
table_free(Table_u64_Data *table){
    base_free(table->allocator, table->memory);
    block_zero_struct(table);
}

Table_Lookup
table_lookup(Table_u64_Data *table, u64 key){
    return(table_lookup_probe(table->keys, table->slot_count, key, table_empty_key, table_erased_key));
}

b32
table_read(Table_u64_Data *table, Table_Lookup lookup, String_Const_u8 *val_out){
    b32 result = false;
    if (lookup.found_match){
        *val_out = table->vals[lookup.index];
        result = true;
    }
    return(result);
}

void
table_insert__inner(Table_u64_Data *table, Table_Lookup lookup, String_Const_u8 val){
    Assert(lookup.found_empty_slot || lookup.found_erased_slot);
    table->keys[lookup.index] = lookup.hash;
    table->vals[lookup.index] = val;
    table->used_count += 1;
    if (lookup.found_empty_slot){
        table->dirty_count += 1;
    }
}

b32
table_rehash(Table_u64_Data *dst, Table_u64_Data *src){
    b32 result = false;
    u32 src_slot_count = src->slot_count;
    if ((dst->dirty_count + src->used_count)*8 < dst->slot_count*7){
        u64 *src_keys = src->keys;
        for (u32 i = 0; i < src_slot_count; i += 1){
            u64 key = src_keys[i];
            if (key != table_empty_key &&
                key != table_erased_key){
                Table_Lookup lookup = table_lookup(dst, key);
                table_insert__inner(dst, lookup, src->vals[i]);
            }
        }
        result = true;
    }
    return(result);
}

b32
table_insert(Table_u64_Data *table, u64 key, String_Const_u8 val){
    b32 result = false;
    if (key != table_empty_key && table_erased_key){
        Table_Lookup lookup = table_lookup(table, key);
        if (!lookup.found_match){
            if ((table->dirty_count + 1)*8 >= table->slot_count*7){
                i32 new_slot_count = table->slot_count;
                if (table->used_count*2 >= table->slot_count){
                    new_slot_count = table->slot_count*4;
                }
                Table_u64_Data new_table = old::make_table_u64_Data__inner(table->allocator, new_slot_count, string_u8_litexpr("old"));
                table_rehash(&new_table, table);
                table_free(table);
                *table = new_table;
                lookup = table_lookup(table, key);
                Assert(lookup.found_empty_slot);
            }
            table_insert__inner(table, lookup, val);
            result = true;
        }
    }
    return(result);
}

b32
table_erase(Table_u64_Data *table, Table_Lookup lookup){
    b32 result = false;
    if (lookup.found_match){
        table->keys[lookup.index] = 0;
        block_zero_struct(&table->vals[lookup.index]);
        table->used_count -= 1;
        result = true;
    }
    return(result);
}

b32
table_erase(Table_u64_Data *table, u64 key){
    Table_Lookup lookup = table_lookup(table, key);
    return(table_erase(table, lookup));
}

}

////////////////////////////////

// xorshift64*, seeded per run.
struct Rng{
    u64 s;
};

function u64
rng_next(Rng *r){
    r->s ^= r->s >> 12;
    r->s ^= r->s << 25;
    r->s ^= r->s >> 27;
    return(r->s*2685821657736338717ull);
}

function u32
rng_below(Rng *r, u32 n){
    return((u32)(rng_next(r) % n));
}

enum Op{
    Op_Insert,
    Op_ReadKey,
    Op_ReadLookup,
    Op_Lookup,
    Op_EraseKey,
    Op_EraseLookup,
    Op_Clear,
    Op_Remake,
    Op_COUNT,
};

struct Outcome{
    b32 ret;
    Table_Lookup lookup;
    u8 val[16];
};

function b32
outcome_equal(Outcome *a, Outcome *b){
    return(a->ret == b->ret &&
           a->lookup.hash == b->lookup.hash &&
           a->lookup.index == b->lookup.index &&
           a->lookup.found_match == b->lookup.found_match &&
           a->lookup.found_empty_slot == b->lookup.found_empty_slot &&
           a->lookup.found_erased_slot == b->lookup.found_erased_slot &&
           memcmp(a->val, b->val, sizeof(a->val)) == 0);
}

// Key pools. String keys are inserted from pool_a and looked up from pool_a or
// from pool_b, which holds copies at other addresses.
global std::vector<std::string> string_pool;
global std::vector<String_Const_u8> pool_a;
global std::vector<String_Const_u8> pool_b;
global std::vector<String_Const_u8> val_pool;

function String_Const_u8
pool_string(const std::string &s){
    u8 *mem = (u8*)malloc(s.size() + 1);
    memcpy(mem, s.data(), s.size());
    mem[s.size()] = 0;
    return(SCu8(mem, s.size()));
}

function void
make_pools(void){
    Rng r = {0x5EDu};
    for (i32 i = 0; i < 400; i += 1){
        std::string s;
        u32 len = rng_below(&r, 24);
        if (i < 64){
            // Short similar keys.
            s = std::string("k") + std::to_string(i);
            len = 0;
        }
        for (u32 j = 0; j < len; j += 1){
            s.push_back((char)(rng_below(&r, 256)));
        }
        b32 dup = false;
        for (const std::string &o : string_pool){
            if (o == s){
                dup = true;
            }
        }
        if (dup){
            continue;
        }
        string_pool.push_back(s);
    }
    // The empty string is a valid key.
    string_pool.push_back(std::string());
    for (const std::string &s : string_pool){
        pool_a.push_back(pool_string(s));
        pool_b.push_back(pool_string(s));
    }
    for (i32 i = 0; i < 64; i += 1){
        val_pool.push_back(pool_string(std::string("value ") + std::to_string(i)));
    }
}

function u64
gen_u64_key(Rng *r, b32 allow_max){
    u32 kind = rng_below(r, 100);
    u64 result = 0;
    if (kind < 2){
        result = 0;
    }
    else if (kind < 4 && allow_max){
        result = max_u64;
    }
    else if (kind < 50){
        result = 1 + rng_below(r, 64);
    }
    else if (kind < 80){
        // Multiples collide in small tables.
        result = 8*(1 + (u64)rng_below(r, 64));
    }
    else{
        result = rng_next(r);
        if (result == max_u64 && !allow_max){
            result = 7;
        }
    }
    return(result);
}

function u32
gen_u32_key(Rng *r){
    u32 kind = rng_below(r, 100);
    u32 result = 0;
    if (kind < 2){
        result = 0;
    }
    else if (kind < 4){
        result = max_u32;
    }
    else if (kind < 50){
        result = 1 + rng_below(r, 64);
    }
    else if (kind < 80){
        result = 8*(1 + rng_below(r, 64));
    }
    else{
        result = (u32)rng_next(r);
    }
    return(result);
}

function String_Const_u8
gen_data_key(Rng *r, b32 for_insert){
    String_Const_u8 result = {};
    u32 kind = rng_below(r, 100);
    if (kind < 2){
        // Null key: refused by insert.
    }
    else{
        u32 i = rng_below(r, (u32)pool_a.size());
        result = (for_insert || rng_below(r, 2) == 0)?pool_a[i]:pool_b[i];
    }
    return(result);
}

function std::string
key_repr(u64 key){
    return(std::to_string(key));
}

function std::string
key_repr(u32 key){
    return(std::to_string(key));
}

function std::string
key_repr(String_Const_u8 key){
    return(std::string((char*)key.str, (size_t)key.size));
}

function b32
val_equal(u64 a, u64 b){
    return(a == b);
}

function b32
val_equal(u16 a, u16 b){
    return(a == b);
}

function b32
val_equal(String_Const_u8 a, String_Const_u8 b){
    return(a.str == b.str && a.size == b.size);
}

////////////////////////////////

// One Spec per table type: types, key and value generators, the reference
// rules for a valid key, and wrappers for the operations that type has.
// A wrapper for an operation the type does not have is never called.

#define SPEC_OPS \
template <typename T> static b32 insert(T *t, K k, V v){ return(table_insert(t, k, v)); } \
template <typename T> static Table_Lookup lookup(T *t, K k){ return(table_lookup(t, k)); }

struct Spec_u64_u64{
    typedef Table_u64_u64 New;
    typedef old::Table_u64_u64 Old;
    typedef u64 K;
    typedef u64 V;
    static const char *name(){ return("Table_u64_u64"); }
    static New make_new(u32 n){ return(make_table_u64_u64(get_allocator_malloc(), n)); }
    static Old make_old(u32 n){ return(old::make_table_u64_u64__inner(get_allocator_malloc(), n, string_u8_litexpr("old"))); }
    static K gen_key(Rng *r, b32 /*for_insert*/){ return(gen_u64_key(r, true)); }
    static V gen_val(Rng *r){ return(rng_next(r)); }
    static b32 valid_key(K k){ return(k != 0 && k != max_u64); }
    static b32 has(Op /*op*/){ return(true); }
    enum{ erase_breaks_chains = 0 };
    SPEC_OPS
    template <typename T> static b32 read_key(T *t, K k, V *v){ return(table_read(t, k, v)); }
    template <typename T> static b32 read_lookup(T *t, Table_Lookup l, V *v){ return(table_read(t, l, v)); }
    template <typename T> static b32 erase_key(T *t, K k){ return(table_erase(t, k)); }
    template <typename T> static b32 erase_lookup(T *t, Table_Lookup l){ return(table_erase(t, l)); }
    template <typename T> static void clear(T *t){ table_clear(t); }
    template <typename A, typename B> static b32 same_hashes(A */*a*/, B */*b*/, u32 /*i*/){ return(true); }
};

struct Spec_u32_u16{
    typedef Table_u32_u16 New;
    typedef old::Table_u32_u16 Old;
    typedef u32 K;
    typedef u16 V;
    static const char *name(){ return("Table_u32_u16"); }
    static New make_new(u32 n){ return(make_table_u32_u16(get_allocator_malloc(), n)); }
    static Old make_old(u32 n){ return(old::make_table_u32_u16__inner(get_allocator_malloc(), n, string_u8_litexpr("old"))); }
    static K gen_key(Rng *r, b32 /*for_insert*/){ return(gen_u32_key(r)); }
    static V gen_val(Rng *r){ return((u16)rng_next(r)); }
    static b32 valid_key(K k){ return(k != 0 && k != max_u32); }
    static b32 has(Op op){ return(op == Op_Insert || op == Op_ReadKey || op == Op_Lookup || op == Op_Remake); }
    enum{ erase_breaks_chains = 0 };
    SPEC_OPS
    template <typename T> static b32 read_key(T *t, K k, V *v){ return(table_read(t, k, v)); }
    template <typename T> static b32 read_lookup(T */*t*/, Table_Lookup /*l*/, V */*v*/){ return(false); }
    template <typename T> static b32 erase_key(T */*t*/, K /*k*/){ return(false); }
    template <typename T> static b32 erase_lookup(T */*t*/, Table_Lookup /*l*/){ return(false); }
    template <typename T> static void clear(T */*t*/){}
    template <typename A, typename B> static b32 same_hashes(A */*a*/, B */*b*/, u32 /*i*/){ return(true); }
};

struct Spec_Data_u64{
    typedef Table_Data_u64 New;
    typedef old::Table_Data_u64 Old;
    typedef String_Const_u8 K;
    typedef u64 V;
    static const char *name(){ return("Table_Data_u64"); }
    static New make_new(u32 n){ return(make_table_Data_u64(get_allocator_malloc(), n)); }
    static Old make_old(u32 n){ return(old::make_table_Data_u64__inner(get_allocator_malloc(), n, string_u8_litexpr("old"))); }
    static K gen_key(Rng *r, b32 for_insert){ return(gen_data_key(r, for_insert)); }
    static V gen_val(Rng *r){ return(rng_next(r)); }
    static b32 valid_key(K k){ return(k.str != 0); }
    static b32 has(Op op){ return(op != Op_EraseLookup); }
    enum{ erase_breaks_chains = 0 };
    SPEC_OPS
    template <typename T> static b32 read_key(T *t, K k, V *v){ return(table_read(t, k, v)); }
    template <typename T> static b32 read_lookup(T *t, Table_Lookup l, V *v){ return(table_read(t, l, v)); }
    template <typename T> static b32 erase_key(T *t, K k){ return(table_erase(t, k)); }
    template <typename T> static b32 erase_lookup(T */*t*/, Table_Lookup /*l*/){ return(false); }
    template <typename T> static void clear(T *t){ table_clear(t); }
    template <typename A, typename B> static b32 same_hashes(A *a, B *b, u32 i){ return(a->hashes[i] == b->hashes[i]); }
};

// Upstream quirks of this table, kept: insert refuses key 0 but not max_u64
// (a max_u64 insert fails an Assert, so the test never makes one), and erase
// marks the slot empty, not erased, so a later key in the same probe chain can
// get lost. Inserting a lost key again makes a second copy, and the next
// growth then fails an Assert, so the test never inserts a key twice into this
// table. The std::map check stops after the first erase.
struct Spec_u64_Data{
    typedef Table_u64_Data New;
    typedef old::Table_u64_Data Old;
    typedef u64 K;
    typedef String_Const_u8 V;
    static const char *name(){ return("Table_u64_Data"); }
    static New make_new(u32 n){ return(make_table_u64_Data(get_allocator_malloc(), n)); }
    static Old make_old(u32 n){ return(old::make_table_u64_Data__inner(get_allocator_malloc(), n, string_u8_litexpr("old"))); }
    static K gen_key(Rng *r, b32 /*for_insert*/){ return(gen_u64_key(r, false)); }
    static V gen_val(Rng *r){ return(val_pool[rng_below(r, (u32)val_pool.size())]); }
    static b32 valid_key(K k){ return(k != 0); }
    static b32 has(Op op){ return(op != Op_ReadKey && op != Op_Clear); }
    enum{ erase_breaks_chains = 1 };
    SPEC_OPS
    template <typename T> static b32 read_key(T */*t*/, K /*k*/, V */*v*/){ return(false); }
    template <typename T> static b32 read_lookup(T *t, Table_Lookup l, V *v){ return(table_read(t, l, v)); }
    template <typename T> static b32 erase_key(T *t, K k){ return(table_erase(t, k)); }
    template <typename T> static b32 erase_lookup(T *t, Table_Lookup l){ return(table_erase(t, l)); }
    template <typename T> static void clear(T */*t*/){}
    template <typename A, typename B> static b32 same_hashes(A */*a*/, B */*b*/, u32 /*i*/){ return(true); }
};

////////////////////////////////

template <typename S, typename T>
function Outcome
run_op(T *t, Op op, typename S::K key, typename S::V val){
    Outcome o = {};
    typename S::V out = {};
    switch (op){
        case Op_Insert: o.ret = S::insert(t, key, val); break;
        case Op_ReadKey: o.ret = S::read_key(t, key, &out); break;
        case Op_ReadLookup: o.ret = S::read_lookup(t, S::lookup(t, key), &out); break;
        case Op_Lookup: o.lookup = S::lookup(t, key); break;
        case Op_EraseKey: o.ret = S::erase_key(t, key); break;
        case Op_EraseLookup: o.ret = S::erase_lookup(t, S::lookup(t, key)); break;
        case Op_Clear: S::clear(t); break;
        default: break;
    }
    memcpy(o.val, &out, sizeof(out));
    return(o);
}

template <typename S>
function b32
same_state(typename S::New *n, typename S::Old *o){
    b32 result = (n->slot_count == o->slot_count &&
                  n->used_count == o->used_count &&
                  n->dirty_count == o->dirty_count);
    for (u32 i = 0; result && i < n->slot_count; i += 1){
        result = (memcmp(&n->keys[i], &o->keys[i], sizeof(n->keys[i])) == 0 &&
                  memcmp(&n->vals[i], &o->vals[i], sizeof(n->vals[i])) == 0 &&
                  S::same_hashes(n, o, i));
    }
    return(result);
}

template <typename S>
function void
run_spec(u64 seed, i32 op_count){
    Rng r = {seed*0x9E3779B97F4A7C15ull + 1};
    u32 sizes[] = {0, 1, 3, 8, 13, 100};
    u32 size = sizes[rng_below(&r, ArrayCount(sizes))];
    typename S::New n = S::make_new(size);
    typename S::Old o = S::make_old(size);
    std::map<std::string, typename S::V> ref;
    b32 ref_valid = true;
    std::set<std::string> ever_inserted;
    // Phases of mostly inserts, then mostly erases, so tables grow and shrink.
    for (i32 step = 0; step < op_count; step += 1){
        b32 insert_phase = ((step/2000) % 2) == 0;
        Op op = Op_COUNT;
        for (;;){
            u32 p = rng_below(&r, 1000);
            if (p < (insert_phase?450u:150u)) op = Op_Insert;
            else if (p < 550) op = Op_ReadKey;
            else if (p < 650) op = Op_ReadLookup;
            else if (p < 750) op = Op_Lookup;
            else if (p < 870) op = Op_EraseKey;
            else if (p < 990) op = Op_EraseLookup;
            else if (p < 995) op = Op_Clear;
            else op = Op_Remake;
            if (S::has(op)){
                break;
            }
        }
        if (op == Op_Remake){
            table_free(&n);
            old::table_free(&o);
            size = sizes[rng_below(&r, ArrayCount(sizes))];
            n = S::make_new(size);
            o = S::make_old(size);
            ref.clear();
            ref_valid = true;
            ever_inserted.clear();
            continue;
        }
        typename S::K key = S::gen_key(&r, op == Op_Insert);
        typename S::V val = S::gen_val(&r);
        if (S::erase_breaks_chains && op == Op_Insert){
            if (!ever_inserted.insert(key_repr(key)).second){
                op = Op_Lookup;
            }
        }
        Outcome on = run_op<S>(&n, op, key, val);
        Outcome oo = run_op<S>(&o, op, key, val);
        CHECK(outcome_equal(&on, &oo), "%s seed %llu step %d op %d: result differs from old",
              S::name(), (unsigned long long)seed, step, (i32)op);
        CHECK(same_state<S>(&n, &o), "%s seed %llu step %d op %d: state differs from old",
              S::name(), (unsigned long long)seed, step, (i32)op);
        if (fail_count > 0){
            break;
        }

        // Reference model.
        std::string k = key_repr(key);
        typename std::map<std::string, typename S::V>::iterator it = ref.find(k);
        // A null string key matches the empty string, as in the table.
        b32 present = (it != ref.end());
        typename S::V got = {};
        memcpy(&got, on.val, sizeof(got));
        switch (op){
            case Op_Insert:{
                if (ref_valid){
                    CHECK(on.ret == (S::valid_key(key) && !present), "%s seed %llu step %d: insert result", S::name(), (unsigned long long)seed, step);
                }
                if (S::valid_key(key) && !present){
                    ref[k] = val;
                }
            }break;
            case Op_ReadKey: case Op_ReadLookup:{
                if (ref_valid){
                    CHECK(on.ret == present && (!present || val_equal(got, it->second)), "%s seed %llu step %d: read", S::name(), (unsigned long long)seed, step);
                }
            }break;
            case Op_Lookup:{
                if (ref_valid){
                    CHECK((b32)on.lookup.found_match == present, "%s seed %llu step %d: lookup", S::name(), (unsigned long long)seed, step);
                }
            }break;
            case Op_EraseKey: case Op_EraseLookup:{
                if (ref_valid){
                    CHECK(on.ret == present, "%s seed %llu step %d: erase", S::name(), (unsigned long long)seed, step);
                }
                if (present){
                    ref.erase(it);
                    if (S::erase_breaks_chains){
                        ref_valid = false;
                    }
                }
            }break;
            case Op_Clear:{
                ref.clear();
            }break;
            default: break;
        }
        if (fail_count > 0){
            break;
        }
    }
    table_free(&n);
    old::table_free(&o);
}

int
main(int argc, char **argv){
    i32 seed_count = 40;
    if (argc > 1){
        seed_count = atoi(argv[1]);
    }
    make_pools();
    for (i32 seed = 1; seed <= seed_count && fail_count == 0; seed += 1){
        run_spec<Spec_u64_u64>(seed, 20000);
        run_spec<Spec_u32_u16>(seed, 20000);
        run_spec<Spec_Data_u64>(seed, 20000);
        run_spec<Spec_u64_Data>(seed, 20000);
    }
    printf("%s: %lld checks, %d failures\n", fail_count == 0?"PASS":"FAIL", (long long)check_count, fail_count);
    return(fail_count == 0?0:1);
}

// BOTTOM
