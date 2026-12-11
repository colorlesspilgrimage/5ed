// The key-hint row (command deck, roadmap 16 step 5): a strip along the bottom of the window with the keys of
// whatever has the focus: an editor panel (5ed or notepad mode), a query bar, a lister, the git panel, an agent pane
// or the build panel. It changes the moment the focus moves.
//
// The keys of commands come from the focused buffer's command map through map_get_triggers_recursive, so a rebinding
// in bindings.5ed shows at once; a command with no key is left out. The lister and the git panel read their keys
// themselves, so their hints are written out: the git panel's come from git_panel_footer, the same text it draws in
// its own footer when the row is off.
//
// It is drawn only with the command deck chrome (`style_workspace_chrome = 2`) and `show_key_hints = true`. The room
// comes from the panel layout's bottom inset (set_screen_insets), so the panels end above the row.

#define KEY_HINT_MAX 24
#define KEY_HINT_LEFT_MAX 8

struct Key_Hint{
    String_Const_u8 key;
    String_Const_u8 label;
    b32 right;
};

struct Key_Hint_List{
    Key_Hint hints[KEY_HINT_MAX];
    i32 count;
    // Text with no keys, such as a message or "Reading the repository ...". It goes on the left, before any hints.
    String_Const_u8 note;
    // How many hints the left side may show: 8, or every one that fits for the git panel, whose footer lists them all.
    i32 left_max;
};

function b32
key_hints_config(void){
    String_ID key = vars_save_string_lit("show_key_hints");
    return(vars_is_nil(def_get_config_var(key)) ? true : def_get_config_b32(key));
}

function b32
key_hints_shown(void){
    return(command_deck_chrome() && key_hints_config());
}

function f32
key_hint_row_height(Application_Links *app){
    f32 result = 0.f;
    if (key_hints_shown()){
        Face_ID face = ui_face(get_face_id(app, 0));
        Face_Metrics metrics = get_face_metrics(app, face);
        // A thin keycap is the line plus its inset and border; the row adds the bar padding and the 2px rule.
        f32 cap = metrics.line_height + 2.f*(f32_round32(metrics.text_height*0.06f) + 1.f);
        result = f32_ceil32(Max(cap, metrics.line_height + theme_style_f32(style_bar_padding, 0, 16)) + 4.f);
    }
    return(result);
}

function void
key_hint_push(Key_Hint_List *list, String_Const_u8 key, String_Const_u8 label, b32 right){
    if (list->count < KEY_HINT_MAX && key.size > 0){
        Key_Hint *hint = &list->hints[list->count];
        list->count += 1;
        hint->key = key;
        hint->label = label;
        hint->right = right;
    }
}

// A key name as it is printed on a keycap: "Comma" is ",", "PageUp" is "PgUp", and so on.
function String_Const_u8
key_hint_key_name(u32 code){
    switch (code){
        case KeyCode_Control: return(string_u8_litexpr("Ctrl"));
        case KeyCode_Comma: return(string_u8_litexpr(","));
        case KeyCode_Period: return(string_u8_litexpr("."));
        case KeyCode_Semicolon: return(string_u8_litexpr(";"));
        case KeyCode_Quote: return(string_u8_litexpr("'"));
        case KeyCode_Tick: return(string_u8_litexpr("`"));
        case KeyCode_Minus: return(string_u8_litexpr("-"));
        case KeyCode_Equal: return(string_u8_litexpr("="));
        case KeyCode_LeftBracket: return(string_u8_litexpr("["));
        case KeyCode_RightBracket: return(string_u8_litexpr("]"));
        case KeyCode_ForwardSlash: return(string_u8_litexpr("/"));
        case KeyCode_BackwardSlash: return(string_u8_litexpr("\\"));
        case KeyCode_Return: return(string_u8_litexpr("Enter"));
        case KeyCode_Escape: return(string_u8_litexpr("Esc"));
        case KeyCode_PageUp: return(string_u8_litexpr("PgUp"));
        case KeyCode_PageDown: return(string_u8_litexpr("PgDn"));
        case KeyCode_Delete: return(string_u8_litexpr("Del"));
        case KeyCode_Insert: return(string_u8_litexpr("Ins"));
        case KeyCode_Backspace: return(string_u8_litexpr("Bksp"));
    }
    return(SCu8(ArraySafe(key_code_name, code)));
}

// "CTRL SHIFT F" for the first key stroke bound to the command in the map (or the maps it inherits), or an empty
// string when no key runs it.
function String_Const_u8
key_hint_for_command(Arena *arena, Command_Map_ID map_id, Custom_Command_Function *proc){
    String_Const_u8 result = {};
    Command_Trigger_List triggers = map_get_triggers_recursive(arena, &framework_mapping, map_id, proc);
    Command_Trigger *trigger = triggers.first;
    for (; trigger != 0 && trigger->kind != InputEventKind_KeyStroke; trigger = trigger->next){}
    if (trigger != 0){
        // Modifiers in a fixed order, whatever order bindings.5ed lists them in.
        Key_Code order[] = { KeyCode_Control, KeyCode_Alt, KeyCode_Command, KeyCode_Shift };
        List_String_Const_u8 keys = {};
        for (i32 o = 0; o < ArrayCount(order); o += 1){
            for (i32 i = 0; i < trigger->mods.count; i += 1){
                if (trigger->mods.mods[i] == order[o]){
                    string_list_push(arena, &keys, key_hint_key_name(order[o]));
                }
            }
        }
        string_list_push(arena, &keys, key_hint_key_name(trigger->sub_code));
        result = string_mod_upper(string_list_flatten(arena, keys, 0, string_u8_litexpr(" "), 0,
                                                      StringFill_NoTerminate));
    }
    return(result);
}

struct Key_Hint_Command{
    Custom_Command_Function *proc;
    const char *label;
};

function void
key_hints_from_commands(Arena *arena, Key_Hint_List *list, Command_Map_ID map_id,
                        Key_Hint_Command *commands, i32 count, b32 right){
    for (i32 i = 0; i < count; i += 1){
        String_Const_u8 key = key_hint_for_command(arena, map_id, commands[i].proc);
        if (key.size > 0){
            String_Const_u8 label = string_mod_upper(push_string_copy(arena, SCu8((u8*)commands[i].label, cstring_length(commands[i].label))));
            key_hint_push(list, key, label, right);
        }
    }
}

// One key token of the git panel's footer as a keycap: the panel tells "a" from "A", so a capital letter is written
// "SHIFT A"; words such as "space" or "Enter" are printed in capitals.
function void
key_hint_git_key(Arena *arena, List_String_Const_u8 *out, String_Const_u8 token){
    if (token.size == 1 && 'A' <= token.str[0] && token.str[0] <= 'Z'){
        string_list_pushf(arena, out, "SHIFT %c", token.str[0]);
    }
    else if (string_match(token, string_u8_litexpr("Ctrl+Enter"))){
        string_list_push(arena, out, string_u8_litexpr("CTRL ENTER"));
    }
    else{
        string_list_push(arena, out, string_mod_upper(push_string_copy(arena, token)));
    }
}

// The git panel's footer is `key: label` pairs split by two or more spaces ("space: stage  a: all  f p P  ?: keys").
// Each pair becomes a keycap and a label; a part with no colon is keys alone. "?" (keys) and "q" (close) go on the
// right. Text marked as a message, or with no pair in it, is a note.
function void
key_hints_from_git_footer(Arena *arena, Key_Hint_List *list, Git_Footer footer){
    String_Const_u8 text = footer.text;
    b32 any_pair = false;
    for (u64 i = 0; i + 1 < text.size; i += 1){
        if (text.str[i] == ':' && text.str[i + 1] == ' '){
            any_pair = true;
            break;
        }
    }
    if (footer.is_message || !any_pair){
        list->note = text;
        return;
    }
    list->left_max = KEY_HINT_MAX;
    u64 i = 0;
    for (;;){
        for (; i < text.size && text.str[i] == ' '; i += 1){}
        if (i >= text.size){
            break;
        }
        u64 start = i;
        for (; i < text.size && !(text.str[i] == ' ' && i + 1 < text.size && text.str[i + 1] == ' '); i += 1){}
        String_Const_u8 part = SCu8(text.str + start, i - start);
        String_Const_u8 key = part;
        String_Const_u8 label = {};
        u64 colon = string_find_first(part, string_u8_litexpr(": "));
        if (colon < part.size){
            key = string_prefix(part, colon);
            label = string_skip(part, colon + 2);
        }
        List_String_Const_u8 caps = {};
        for (u64 k = 0; k < key.size;){
            for (; k < key.size && key.str[k] == ' '; k += 1){}
            u64 token_start = k;
            for (; k < key.size && key.str[k] != ' '; k += 1){}
            if (k > token_start){
                key_hint_git_key(arena, &caps, SCu8(key.str + token_start, k - token_start));
            }
        }
        // "f p P" has no label in the panel's footer: fetch, pull and push.
        if (label.size == 0 && string_match(key, string_u8_litexpr("f p P"))){
            label = string_u8_litexpr("fetch pull push");
        }
        b32 right = (string_match(key, string_u8_litexpr("?")) || string_match(key, string_u8_litexpr("q")));
        key_hint_push(list, string_list_flatten(arena, caps, 0, string_u8_litexpr(" "), 0, StringFill_NoTerminate),
                      string_mod_upper(push_string_copy(arena, label)), right);
    }
}

function Command_Map_ID
key_hints_map_of_view(Application_Links *app, View_ID view){
    Command_Map_ID result = vars_save_string_lit("keys_global");
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
    if (buffer != 0){
        Managed_Scope scope = buffer_get_managed_scope(app, buffer);
        Command_Map_ID *map_id = scope_attachment(app, scope, buffer_map_id, Command_Map_ID);
        if (map_id != 0 && *map_id != 0){
            result = *map_id;
        }
    }
    return(result);
}

// What the focused view can do.
function void
key_hints_for_focus(Application_Links *app, Arena *arena, Key_Hint_List *list){
    View_ID view = get_active_view(app, Access_Always);
    if (view == 0){
        return;
    }
    Command_Map_ID map_id = key_hints_map_of_view(app, view);
    Buffer_ID buffer = view_get_buffer(app, view, Access_Always);

    Query_Bar *space[4];
    Query_Bar_Ptr_Array query_bars = {};
    query_bars.ptrs = space;
    View_Context ctx = view_current_context(app, view);
    Git_Panel *git = git_panel_from_view(app, view);

    if (ctx.render_caller == lister_render){
        key_hint_push(list, string_u8_litexpr("ENTER"), string_u8_litexpr("CHOOSE"), false);
        key_hint_push(list, string_u8_litexpr("UP DOWN"), string_u8_litexpr("MOVE"), false);
        key_hint_push(list, string_u8_litexpr("PGUP PGDN"), string_u8_litexpr("PAGE"), false);
        key_hint_push(list, string_u8_litexpr("BKSP"), string_u8_litexpr("DELETE"), false);
        key_hint_push(list, string_u8_litexpr("ESC"), string_u8_litexpr("CLOSE"), true);
    }
    else if (get_active_query_bars(app, view, ArrayCount(space), &query_bars) && query_bars.count > 0){
        key_hint_push(list, string_u8_litexpr("ENTER"), string_u8_litexpr("OK"), false);
        key_hint_push(list, string_u8_litexpr("ESC"), string_u8_litexpr("CANCEL"), true);
    }
    else if (git != 0){
        key_hints_from_git_footer(arena, list, git_panel_footer(arena, git));
        Key_Hint_Command right[] = {
            { git_open, "Close" },
        };
        if (git->message.size > 0 || list->count == 0){
            // While a message is up the panel's own keys still work; keep the way out visible.
            key_hints_from_commands(arena, list, map_id, right, ArrayCount(right), true);
        }
    }
    else if (agent_session_from_buffer(buffer) != 0){
        Key_Hint_Command left[] = {
            { agent_follow_toggle, agent_follow_is_on() ? "Follow off" : "Follow" },
            { command_lister, "Commands" },
            { change_active_panel, "Next panel" },
            { agent_scroll_page_up, "Scrollback" },
            { agent_copy_screen, "Copy screen" },
            { agent_paste, "Paste" },
        };
        Key_Hint_Command right[] = {
            { agent_close, "Close" },
        };
        key_hints_from_commands(arena, list, map_id, left, ArrayCount(left), false);
        key_hints_from_commands(arena, list, map_id, right, ArrayCount(right), true);
        list->note = string_u8_litexpr("KEYS GO TO THE AGENT");
    }
    else if (buffer != 0 && buffer == get_comp_buffer(app)){
        Key_Hint_Command left[] = {
            { if_read_only_goto_position, "Go to" },
            { goto_next_jump, "Next error" },
            { goto_prev_jump, "Previous" },
            { build_in_build_panel, "Build again" },
            { change_active_panel, "Next panel" },
        };
        Key_Hint_Command right[] = {
            { command_lister, "Commands" },
            { close_build_panel, "Close panel" },
        };
        key_hints_from_commands(arena, list, map_id, left, ArrayCount(left), false);
        key_hints_from_commands(arena, list, map_id, right, ArrayCount(right), true);
    }
    else if (fcoder_mode == FCoderMode_NotepadLike){
        Key_Hint_Command left[] = {
            { interactive_open_or_new, "Open" },
            { save, "Save" },
            { copy, "Copy" },
            { cut, "Cut" },
            { paste_and_indent, "Paste" },
            { undo, "Undo" },
            { search, "Find" },
            { change_active_panel, "Next panel" },
        };
        Key_Hint_Command right[] = {
            { command_lister, "Commands" },
            { kill_buffer, "Close" },
        };
        key_hints_from_commands(arena, list, map_id, left, ArrayCount(left), false);
        key_hints_from_commands(arena, list, map_id, right, ArrayCount(right), true);
    }
    else{
        Key_Hint_Command left[] = {
            { interactive_open_or_new, "Open" },
            { interactive_switch_buffer, "Buffers" },
            { save, "Save" },
            { search, "Search" },
            { change_active_panel, "Next panel" },
            { git_open, "Git" },
            { agent_open, "Agent" },
            { build_in_build_panel, "Build" },
        };
        Key_Hint_Command right[] = {
            { command_lister, "Commands" },
            { kill_buffer, "Close" },
        };
        key_hints_from_commands(arena, list, map_id, left, ArrayCount(left), false);
        key_hints_from_commands(arena, list, map_id, right, ArrayCount(right), true);
    }
}

// The width of one hint: a thin keycap, a 5px gap and the label.
function f32
key_hint_width(Application_Links *app, Face_ID face, Key_Hint *hint){
    f32 width = tag_size(app, face, hint->key, Tag_Thin).x;
    if (hint->label.size > 0){
        width += 5.f + get_string_advance(app, face, hint->label);
    }
    return(width);
}

function void
key_hint_draw(Application_Links *app, Face_ID face, Rect_f32 row, f32 x, Key_Hint *hint,
              ARGB_Color amber, ARGB_Color green){
    Rect_f32 cap = draw_tag_in_bar(app, face, row, x, hint->key, amber, Tag_Thin);
    if (hint->label.size > 0){
        f32 y = f32_round32((row.y0 + row.y1)*0.5f - get_face_metrics(app, face).line_height*0.5f);
        draw_string_oriented(app, face, green, hint->label, V2f32(cap.x1 + 5.f, y), 0, V2f32(1.f, 0.f));
    }
}

// The rectangle under the panels that the row takes, from the panels' own rectangles: the window's width, and the
// row's height below the lowest panel.
function Rect_f32
key_hint_row_rect(Application_Links *app, f32 height){
    Rect_f32 result = {};
    b32 first = true;
    for (View_ID view = get_view_next(app, 0, Access_Always); view != 0; view = get_view_next(app, view, Access_Always)){
        Rect_f32 rect = view_get_screen_rect(app, view);
        if (first){
            result = rect;
            first = false;
        }
        else{
            result = rect_union(result, rect);
        }
    }
    if (!first){
        result = Rf32(result.x0, result.y1, result.x1, result.y1 + height);
    }
    return(result);
}

function void
draw_key_hint_row(Application_Links *app){
    f32 height = key_hint_row_height(app);
    if (height <= 0.f){
        return;
    }
    Rect_f32 row = key_hint_row_rect(app, height);
    if (rect_width(row) <= 0.f){
        return;
    }
    Scratch_Block scratch(app);
    Face_ID face = ui_face(get_face_id(app, 0));
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color green = fcolor_resolve(fcolor_id(defcolor_text_default));
    ARGB_Color orange = fcolor_resolve(fcolor_id(defcolor_str_constant));

    Rect_f32 prev_clip = draw_set_clip(app, row);
    draw_rectangle_fcolor(app, row, 0.f, fcolor_id(defcolor_back));
    draw_rectangle(app, Rf32(row.x0, row.y0, row.x1, row.y0 + 2.f), 0.f, argb_with_alpha(amber, 0.6f));
    Rect_f32 inner = Rf32(row.x0 + 10.f, row.y0 + 2.f, row.x1 - 10.f, row.y1);

    Key_Hint_List list = {};
    key_hints_for_focus(app, scratch, &list);

    f32 gap = 14.f;
    // The right side first: help and close stay visible however narrow the window is.
    f32 right_x = inner.x1;
    for (i32 i = list.count - 1; i >= 0; i -= 1){
        Key_Hint *hint = &list.hints[i];
        if (!hint->right){
            continue;
        }
        f32 width = key_hint_width(app, face, hint);
        if (right_x - width < inner.x0){
            break;
        }
        right_x -= width;
        key_hint_draw(app, face, inner, right_x, hint, amber, green);
        right_x -= gap;
    }

    f32 x = inner.x0;
    f32 text_y = f32_round32((inner.y0 + inner.y1)*0.5f - get_face_metrics(app, face).line_height*0.5f);
    if (list.note.size > 0){
        f32 width = get_string_advance(app, face, list.note);
        Rect_f32 note_clip = Rf32(inner.x0, inner.y0, Max(inner.x0, right_x), inner.y1);
        Rect_f32 clip = draw_set_clip(app, note_clip);
        draw_string_oriented(app, face, orange, list.note, V2f32(x, text_y), 0, V2f32(1.f, 0.f));
        draw_set_clip(app, clip);
        x += width + gap;
    }
    i32 left_max = (list.left_max > 0) ? list.left_max : KEY_HINT_LEFT_MAX;
    i32 shown = 0;
    for (i32 i = 0; i < list.count && shown < left_max; i += 1){
        Key_Hint *hint = &list.hints[i];
        if (hint->right){
            continue;
        }
        f32 width = key_hint_width(app, face, hint);
        if (x + width > right_x){
            break;
        }
        key_hint_draw(app, face, inner, x, hint, amber, green);
        x += width + gap;
        shown += 1;
    }
    draw_set_clip(app, prev_clip);
}
