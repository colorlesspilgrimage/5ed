/*
5ed_icon_test.cpp - The icon array that CMake generates from packaging/5ed.png.
*/

// TOP

// Usage: test_icon
// src/platform/linux/linux_icon.h was a checked-in array. CMakeLists.txt now
// writes it from packaging/5ed.png. The array must be the same: 2306 values
// (width, height, 48*48 ARGB pixels) with the FNV-1a 64 hash below, taken from
// the old header over the values as 8-byte little-endian numbers.

#include "platform/linux/linux_icon.h"

#include <stdio.h>
#include <string.h>

int
main(void){
    const unsigned long expect_count = 2306;
    const unsigned long long expect_hash = 0xaf71340b3e21197fULL;
    unsigned long count = sizeof(linux_icon)/sizeof(linux_icon[0]);
    unsigned long long hash = 0xcbf29ce484222325ULL;
    for (unsigned long i = 0; i < count; i += 1){
        unsigned long long v = linux_icon[i];
        for (int b = 0; b < 8; b += 1){
            hash ^= (v >> (8*b)) & 0xFF;
            hash *= 0x100000001b3ULL;
        }
    }
    int ok = (sizeof(unsigned long) == 8 && count == expect_count && hash == expect_hash &&
              linux_icon[0] == 48 && linux_icon[1] == 48);
    printf("%s: icon %lu values, hash 0x%016llx\n", ok?"PASS":"FAIL", count, hash);
    return(ok?0:1);
}

// BOTTOM
