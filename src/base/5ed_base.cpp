/*
 * The base layer as one piece of a translation unit: its headers, then its
 * definitions in an order that needs no prototypes. Include it first.
 */

// TOP

#if !defined(FIVEED_5ED_BASE_CPP)
#define FIVEED_5ED_BASE_CPP

#include "base/5ed_base_types.h"
#include "base/5ed_stringf.h"
#include "base/5ed_hash_functions.h"
#include "base/5ed_log_helpers.h"
#include "base/5ed_malloc_allocator.h"
#include "base/5ed_mem.h"
#include "base/5ed_version.h"
#include "base/5ed_table.h"
#include "base/5ed_events.h"
#include "base/5ed_types.h"
#include "base/5ed_codepoint_map.h"
#include "base/5ed_buffer_seek_constructors.h"
#include "base/5ed_layout_lookup.h"
#include "base/5ed_system_types.h"
#include "base/5ed_stdio_file.h"
#include "base/5ed_token.h"
#include "base/5ed_lexer_cpp.h"
#include "base/5ed_string_match.h"
#include "base/5ed_profile.h"
#include "base/5ed_command_map.h"

#include "base/5ed_base_types.cpp"
#include "base/5ed_stringf.cpp"
#include "base/5ed_hash_functions.cpp"
#include "base/5ed_table.cpp"
#include "base/5ed_codepoint_map.cpp"
#include "base/5ed_events.cpp"
#include "base/5ed_string_match.cpp"
#include "base/5ed_token.cpp"
#include "base/5ed_buffer_seek_constructors.cpp"
#include "base/5ed_layout_lookup.cpp"
#include "base/5ed_log_helpers.cpp"
#include "base/5ed_mem.cpp"
#include "base/5ed_malloc_allocator.cpp"
#include "base/5ed_stdio_file.cpp"
#include "base/5ed_system_helpers.cpp"
#include "base/5ed_system_allocator.cpp"
#include "base/5ed_command_map.cpp"
#include "base/5ed_lexer_cpp.cpp"

#endif

// BOTTOM
