/*
 * Mr. 4th Dimention - Allen Webster
 *
 * 13.11.2015
 *
 * Application layer build target
 *
 */

// TOP

#include "core/5ed_font_interface.h"
#include "core/5ed_render_target.h"
#include "core/5ed.h"
#include "core/5ed_buffer_model.h"
#include "core/5ed_coroutine.h"

#include "core/5ed_dynamic_variables.h"

#include "core/5ed_buffer_model.h"
#include "core/5ed_translation.h"
#include "core/5ed_buffer.h"
#include "core/5ed_history.h"
#include "core/5ed_file.h"

#include "core/5ed_working_set.h"
#include "core/5ed_hot_directory.h"
#include "core/5ed_cli.h"
#include "core/5ed_layout.h"
#include "core/5ed_view.h"
#include "core/5ed_edit.h"
#include "core/5ed_text_layout.h"
#include "core/5ed_font_set.h"
#include "core/5ed_log.h"
#include "core/5ed_app_models.h"

// Defined in 5ed_api_implementation.cpp, which comes after the files that call them.
Thread_Context* get_thread_context(Application_Links* app);
Profile_Global_List* get_core_profile_list(Application_Links* app);
void print_message(Application_Links* app, String_Const_u8 message);

////////////////////////////////

#include "core/5ed_app_links_allocator.cpp"
#include "core/5ed_profile.cpp"
#include "base/5ed_profile_macros.h"

#include "core/5ed_log.cpp"
#include "core/5ed_coroutine.cpp"
#include "core/5ed_dynamic_variables.cpp"
#include "core/5ed_font_set.cpp"
#include "core/5ed_translation.cpp"
#include "core/5ed_render_target.cpp"
#include "core/5ed_app_models.cpp"
#include "core/5ed_buffer.cpp"
#include "core/5ed_string_matching.cpp"
#include "core/5ed_history.cpp"
#include "core/5ed_file.cpp"
#include "core/5ed_working_set.cpp"
#include "core/5ed_hot_directory.cpp"
#include "core/5ed_cli.cpp"
#include "core/5ed_layout.cpp"
#include "core/5ed_view.cpp"
#include "core/5ed_edit.cpp"
#include "core/5ed_text_layout.cpp"
#include "core/5ed_api_implementation.cpp"
#include "core/5ed.cpp"

// BOTTOM

