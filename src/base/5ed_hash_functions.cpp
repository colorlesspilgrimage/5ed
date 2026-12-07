/*
 * Mr. 4th Dimention - Allen Webster
 *
 * 26.08.2018
 *
 * Generic hash functions
 *
 */

// TOP

#include "base/5ed_base.h"



u64
table_hash_u8(u8 *v, u64 size){
    u64 hash = 0;
    for (u8 *p = v, *e = v + size; p < e; p += 1){
        u8 k = *p;
        k *= 81;
        k = ((u8)(k << 4)) | ((u8)(k >> 4));
        hash ^= k;
        hash *= 11;
        hash += 237;
    }
    return(hash);
}


// BOTTOM

