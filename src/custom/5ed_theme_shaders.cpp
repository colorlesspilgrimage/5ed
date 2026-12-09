// The shaders of the active theme. A theme NAME.5ed can have a folder NAME next to it with
// ui.frag (replaces the fragment shader that draws rectangles and text) and post.frag (a pass
// over the finished frame). The text goes to the render target, which compiles it at its next
// frame. A shader that does not compile is dropped, the plain one is used, and the message names
// the file.

global Arena theme_shader_arena = {};
global String_Const_u8 theme_shader_key = {};
global String_Const_u8 theme_ui_path = {};
global String_Const_u8 theme_post_path = {};
global u32 theme_ui_reported = 0;
global u32 theme_post_reported = 0;

function Color_Table_Node*
theme_active_node(void){
    for (Color_Table_Node *node = global_theme_list.first; node != 0; node = node->next){
        if (node->path.size > 0 && node->table.arrays == active_color_table.arrays){
            return(node);
        }
    }
    return(0);
}

// Reads folder/name into the arena and gives it to the shader slot. Without the file the slot
// is cleared.
function void
theme_shader_set(Application_Links *app, Render_Shader *slot, String_Const_u8 *path_out, String_Const_u8 folder, const char *name){
    Scratch_Block scratch(app);
    String_Const_u8 path = push_u8_stringf(scratch, "%.*s/%s", string_expand(folder), name);
    String_Const_u8 text = {};
    FILE *file = fopen((char*)path.str, "rb");
    if (file != 0){
        text = dump_file_handle(scratch, file);
        fclose(file);
    }
    slot->generation += 1;
    if (text.size > 0){
        slot->text = push_array(&theme_shader_arena, u8, text.size);
        block_copy(slot->text, text.str, text.size);
        slot->size = text.size;
        *path_out = push_string_copy(&theme_shader_arena, path);
    }
    else{
        slot->text = 0;
        slot->size = 0;
        *path_out = {};
    }
}

// Loads the shaders of the node (0 for none) into the target.
function void
theme_shaders_load(Application_Links *app, Color_Table_Node *node){
    Render_Target *target = api_models(app)->target;
    if (target == 0){
        return;
    }
    if (theme_shader_arena.base_allocator == 0){
        theme_shader_arena = make_arena_system();
    }
    // The renderer copies the text when it compiles. When both slots are compiled the arena
    // holds nothing in use (the paths and the key are made again below).
    if (target->ui_shader.handled == target->ui_shader.generation &&
        target->post_shader.handled == target->post_shader.generation){
        linalloc_clear(&theme_shader_arena);
        theme_shader_key = {};
        theme_ui_path = {};
        theme_post_path = {};
    }
    String_Const_u8 folder = {};
    if (node != 0){
        folder = string_chop(node->path, 4);
    }
    b32 had_text = (target->ui_shader.size > 0 || target->post_shader.size > 0);
    if (node == 0 && !had_text){
        theme_shader_key = {};
        return;
    }
    if (node == 0){
        target->ui_shader.generation += 1;
        target->ui_shader.size = 0;
        target->ui_shader.text = 0;
        target->post_shader.generation += 1;
        target->post_shader.size = 0;
        target->post_shader.text = 0;
        theme_ui_path = {};
        theme_post_path = {};
        theme_shader_key = {};
    }
    else{
        String_Const_u8 key = push_string_copy(&theme_shader_arena, node->path);
        theme_shader_set(app, &target->ui_shader, &theme_ui_path, folder, "ui.frag");
        theme_shader_set(app, &target->post_shader, &theme_post_path, folder, "post.frag");
        theme_shader_key = key;
    }
    animate_in_n_milliseconds(app, 0);
}

// Called at each step: the shaders follow the active theme, and a shader that failed gets its
// message once.
function void
theme_shaders_tick(Application_Links *app, Color_Table_Node *active, b32 force){
    Render_Target *target = api_models(app)->target;
    if (target == 0){
        return;
    }
    b32 same = (active != 0 && theme_shader_key.size > 0 && string_match(active->path, theme_shader_key));
    if (force || (!same && !(active == 0 && theme_shader_key.size == 0 && target->ui_shader.size == 0 && target->post_shader.size == 0))){
        theme_shaders_load(app, active);
    }
    // A shader that uses time needs frames while nothing else changes. The theme says how many a
    // second (style_shader_fps); with 0, the default, 5ed draws only when something changes.
    i32 fps = theme_style(style_shader_fps, 0, 120, 0);
    if (fps > 0 && (target->ui_shader.size > 0 || target->post_shader.size > 0)){
        animate_in_n_milliseconds(app, 1000/fps);
    }
    struct Slot{ Render_Shader *shader; String_Const_u8 *path; u32 *reported; const char *what; };
    Slot slots[] = {
        {&target->ui_shader, &theme_ui_path, &theme_ui_reported, "ui shader"},
        {&target->post_shader, &theme_post_path, &theme_post_reported, "post shader"},
    };
    for (i32 i = 0; i < 2; i += 1){
        Render_Shader *shader = slots[i].shader;
        if (shader->handled != shader->generation){
            // Not compiled yet: step again after the next frame.
            animate_in_n_milliseconds(app, 50);
        }
        else if (*slots[i].reported != shader->generation){
            *slots[i].reported = shader->generation;
            if (shader->failed){
                Scratch_Block scratch(app);
                String_Const_u8 text = push_u8_stringf(scratch, "%.*s: %s\n%.*s: the %s did not compile, the plain one is used\n",
                                                       string_expand(*slots[i].path), shader->log,
                                                       string_expand(*slots[i].path), slots[i].what);
                print_message(app, text);
            }
        }
    }
}
