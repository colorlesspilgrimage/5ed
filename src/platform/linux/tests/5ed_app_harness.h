internal Input_Event*
headless_push_event(Input_Event_Kind kind){
    Input_Event *event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
    event->kind = kind;
    return(event);
}

internal void
headless_key(Key_Code code, b32 ctrl, b32 alt, b32 shift, String_Const_u8 text){
    Input_Modifier_Set_Fixed *mods = &linuxvars.input.pers.modifiers;
    if (ctrl){ add_modifier(mods, KeyCode_Control); }
    if (alt){ add_modifier(mods, KeyCode_Alt); }
    if (shift){ add_modifier(mods, KeyCode_Shift); }

    Input_Event *key_event = headless_push_event(InputEventKind_KeyStroke);
    key_event->key.code = code;
    key_event->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);
    key_event->key.flags = 0;
    if (text.size > 0){
        Input_Event *text_event = headless_push_event(InputEventKind_TextInsert);
        text_event->text.string = push_string_copy(&linuxvars.frame_arena, text);
        key_event->key.first_dependent_text = text_event;
    }

    Input_Event *release = headless_push_event(InputEventKind_KeyRelease);
    release->key.code = code;
    release->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);

    if (ctrl){ remove_modifier(mods, KeyCode_Control); }
    if (alt){ remove_modifier(mods, KeyCode_Alt); }
    if (shift){ remove_modifier(mods, KeyCode_Shift); }
    linux_schedule_step();
}

struct Headless_Key_Name {
    const char *name;
    Key_Code code;
    const char *text;
};

global Headless_Key_Name headless_key_names[] = {
    {"Return", KeyCode_Return, 0}, {"BackSpace", KeyCode_Backspace, 0}, {"Delete", KeyCode_Delete, 0},
    {"Tab", KeyCode_Tab, 0}, {"Escape", KeyCode_Escape, 0}, {"Home", KeyCode_Home, 0}, {"End", KeyCode_End, 0},
    {"Up", KeyCode_Up, 0}, {"Down", KeyCode_Down, 0}, {"Left", KeyCode_Left, 0}, {"Right", KeyCode_Right, 0},
    {"Page_Up", KeyCode_PageUp, 0}, {"Page_Down", KeyCode_PageDown, 0}, {"Insert", KeyCode_Insert, 0},
    {"space", KeyCode_Space, " "}, {"semicolon", KeyCode_Semicolon, ";"}, {"minus", KeyCode_Minus, "-"},
    {"equal", KeyCode_Equal, "="}, {"comma", KeyCode_Comma, ","}, {"period", KeyCode_Period, "."},
    {"slash", KeyCode_ForwardSlash, "/"}, {"backslash", KeyCode_BackwardSlash, "\\"},
    {"apostrophe", KeyCode_Quote, "'"}, {"grave", KeyCode_Tick, "`"},
    {"bracketleft", KeyCode_LeftBracket, "["}, {"bracketright", KeyCode_RightBracket, "]"},
    {"F1", KeyCode_F1, 0}, {"F2", KeyCode_F2, 0}, {"F3", KeyCode_F3, 0}, {"F4", KeyCode_F4, 0},
    {"F5", KeyCode_F5, 0}, {"F6", KeyCode_F6, 0}, {"F7", KeyCode_F7, 0}, {"F8", KeyCode_F8, 0},
    {"F9", KeyCode_F9, 0}, {"F10", KeyCode_F10, 0}, {"F11", KeyCode_F11, 0}, {"F12", KeyCode_F12, 0},
};

internal b32
headless_char_key(char c, Key_Code *code, b32 *shift){
    *shift = false;
    if (c >= 'a' && c <= 'z'){ *code = KeyCode_A + (c - 'a'); return(true); }
    if (c >= 'A' && c <= 'Z'){ *code = KeyCode_A + (c - 'A'); *shift = true; return(true); }
    if (c >= '0' && c <= '9'){ *code = KeyCode_0 + (c - '0'); return(true); }
    struct Pair { char c; Key_Code code; b32 shift; };
    static const Pair pairs[] = {
        {' ', KeyCode_Space, 0}, {'_', KeyCode_Minus, 1}, {'-', KeyCode_Minus, 0}, {'=', KeyCode_Equal, 0},
        {'+', KeyCode_Equal, 1}, {'.', KeyCode_Period, 0}, {',', KeyCode_Comma, 0}, {'/', KeyCode_ForwardSlash, 0},
        {';', KeyCode_Semicolon, 0}, {':', KeyCode_Semicolon, 1}, {'\'', KeyCode_Quote, 0}, {'"', KeyCode_Quote, 1},
        {'[', KeyCode_LeftBracket, 0}, {']', KeyCode_RightBracket, 0}, {'\\', KeyCode_BackwardSlash, 0},
        {'`', KeyCode_Tick, 0}, {'(', KeyCode_9, 1}, {')', KeyCode_0, 1}, {'{', KeyCode_LeftBracket, 1},
        {'}', KeyCode_RightBracket, 1}, {'<', KeyCode_Comma, 1}, {'>', KeyCode_Period, 1}, {'?', KeyCode_ForwardSlash, 1},
        {'!', KeyCode_1, 1}, {'*', KeyCode_8, 1}, {'#', KeyCode_3, 1}, {'&', KeyCode_7, 1}, {'|', KeyCode_BackwardSlash, 1},
    };
    for (i32 i = 0; i < (i32)ArrayCount(pairs); i += 1){
        if (pairs[i].c == c){
            *code = pairs[i].code;
            *shift = pairs[i].shift;
            return(true);
        }
    }
    return(false);
}

internal void
headless_type(const char *text){
    for (const char *p = text; *p != 0; p += 1){
        Key_Code code = 0;
        b32 shift = false;
        String_Const_u8 one = SCu8((u8*)p, (u64)1);
        if (headless_char_key(*p, &code, &shift)){
            headless_key(code, false, false, shift, one);
        }
        else{
            Input_Event *text_event = headless_push_event(InputEventKind_TextInsert);
            text_event->text.string = push_string_copy(&linuxvars.frame_arena, one);
            linux_schedule_step();
        }
    }
}

internal b32
headless_send(const char *spec){
    if (strncmp(spec, "type:", 5) == 0){
        headless_type(spec + 5);
        return(true);
    }
    b32 ctrl = false;
    b32 alt = false;
    b32 shift = false;
    const char *name = spec;
    for (;;){
        const char *plus = strchr(name, '+');
        if (plus == 0 || plus[1] == 0){
            break;
        }
        i32 n = (i32)(plus - name);
        if (n == 4 && strncmp(name, "ctrl", 4) == 0){ ctrl = true; }
        else if (n == 3 && strncmp(name, "alt", 3) == 0){ alt = true; }
        else if (n == 5 && strncmp(name, "shift", 5) == 0){ shift = true; }
        else{ return(false); }
        name = plus + 1;
    }
    for (i32 i = 0; i < (i32)ArrayCount(headless_key_names); i += 1){
        if (strcmp(headless_key_names[i].name, name) == 0){
            const char *text = (ctrl || alt) ? 0 : headless_key_names[i].text;
            String_Const_u8 str = {};
            if (text != 0){
                str = SCu8((u8*)text, (u64)strlen(text));
            }
            headless_key(headless_key_names[i].code, ctrl, alt, shift, str);
            return(true);
        }
    }
    Key_Code code = 0;
    b32 char_shift = false;
    if (name[0] != 0 && name[1] == 0 && headless_char_key(name[0], &code, &char_shift)){
        String_Const_u8 str = {};
        if (!ctrl && !alt){
            str = SCu8((u8*)name, (u64)1);
        }
        headless_key(code, ctrl, alt, shift || char_shift, str);
        return(true);
    }
    return(false);
}

internal b32
headless_pump_once(int timeout_ms){
    if (headless_closed){
        return(false);
    }
    if (!linux_wait_for_step(timeout_ms)){
        return(false);
    }
    if (!linux_run_step()){
        headless_closed = true;
    }
    return(true);
}

internal void
headless_step(void){
    linux_schedule_step();
    for (i32 i = 0; i < 50 && !headless_closed; i += 1){
        if (headless_pump_once(10)){
            break;
        }
    }
}

internal void
headless_mouse_move(i32 x, i32 y){
    linuxvars.input.pers.mouse_out_of_window = 0;
    linuxvars.input.pers.mouse = V2i32(clamp(0, x, render_target.width - 1), clamp(0, y, render_target.height - 1));
    headless_step();
}

internal void
headless_mouse_button(b32 pressed, b32 shift = false){
    Input_Modifier_Set_Fixed *mods = &linuxvars.input.pers.modifiers;
    if (shift){
        add_modifier(mods, KeyCode_Shift);
    }
    if (pressed){
        linuxvars.input.trans.mouse_l_press = true;
    }
    else{
        linuxvars.input.trans.mouse_l_release = true;
    }
    linuxvars.input.pers.mouse_l = pressed;
    headless_step();
    if (shift && !pressed){
        remove_modifier(mods, KeyCode_Shift);
    }
}

internal void
headless_mouse_click(i32 x, i32 y){
    headless_mouse_move(x, y);
    headless_mouse_button(true);
    headless_mouse_button(false);
}

internal void
headless_mouse_wheel(i32 amount){
    linuxvars.input.trans.mouse_wheel = (i8)clamp(-127, amount, 127);
    headless_step();
}

internal void
headless_settle(void){
    for (i32 i = 0; i < 400 && !headless_closed; i += 1){
        if (!headless_pump_once(60)){
            break;
        }
    }
}

internal void
headless_start(int argc, char **argv){
    linux_platform_init(argc, argv);
    headless_settle();
}

template<class Predicate> internal b32
headless_wait_until(Predicate predicate, i32 timeout_ms){
    u64 start = system_now_time();
    for (;;){
        if (predicate()){
            return(true);
        }
        if ((i64)(system_now_time() - start) > (i64)timeout_ms*1000){
            return(false);
        }
        headless_pump_once(20);
    }
}

internal void
headless_wait_ms(i32 ms){
    u64 start = system_now_time();
    while ((i64)(system_now_time() - start) < (i64)ms*1000 && !headless_closed){
        headless_pump_once(10);
    }
}

internal void
headless_request_close(void){
    linuxvars.input.trans.trying_to_kill = true;
    linux_schedule_step();
}
