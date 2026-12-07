/*
 * Default bindings.
 */

// TOP

#if !defined(FIVEED_DEFAULT_BINDINGS_CPP)
#define FIVEED_DEFAULT_BINDINGS_CPP

#include "custom/5ed_default_include.cpp"


void
custom_layer_init(Application_Links *app){
    Thread_Context *tctx = get_thread_context(app);
    
    // NOTE(allen): setup for default framework
    default_framework_init(app);
    
    // NOTE(allen): default hooks and command maps
    set_all_default_hooks(app);
    mapping_init(tctx, &framework_mapping);
    String_ID global_map_id = vars_save_string_lit("keys_global");
    String_ID file_map_id = vars_save_string_lit("keys_file");
    String_ID code_map_id = vars_save_string_lit("keys_code");
    setup_default_mapping(&framework_mapping, global_map_id, file_map_id, code_map_id);
	setup_essential_mapping(&framework_mapping, global_map_id, file_map_id, code_map_id);
}

#endif //FIVEED_DEFAULT_BINDINGS_CPP

// BOTTOM

