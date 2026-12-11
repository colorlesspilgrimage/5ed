function void
def_search_normal_load_list(Arena *arena, String8List *list){
    Variable_Handle prj_var = vars_read_key(vars_get_root(), vars_save_string_lit("prj_config"));
    String_Const_u8 prj_dir = prj_path_from_project(arena, prj_var);
    if (prj_dir.size > 0){
        string_list_push(arena, list, prj_dir);
    }
    def_search_list_add_system_path(arena, list, SystemPath_ConfigDirectory);
    def_search_list_add_system_path(arena, list, SystemPath_DataDirectory);
    def_search_list_add_system_path(arena, list, SystemPath_Binary);
}

function String8
def_search_normal_full_path(Arena *arena, String8 relative){
    String8List list = {};
    def_search_normal_load_list(arena, &list);
    String8 result = def_search_get_full_path(arena, &list, relative);
    return(result);
}

function FILE*
def_search_normal_fopen(Arena *arena, const char *file_name, const char *opt){
    Temp_Memory_Block block(arena);
    String8List list = {};
    def_search_normal_load_list(arena, &list);
    FILE *file = def_search_fopen(arena, &list, file_name, opt);
    return(file);
}

function String_Const_u8_Array
parse_extension_line_to_extension_list(Application_Links *, Arena *arena, String_Const_u8 str){
    i32 count = 0;
    for (u64 i = 0; i < str.size; i += 1){
        if (str.str[i] == '.'){
            count += 1;
        }
    }

    String_Const_u8_Array array = {};
    array.count = count;
    array.strings = push_array(arena, String_Const_u8, count);

    push_align(arena, 1);
    str = string_skip(str, string_find_first(str, '.') + 1);
    for (i32 i = 0; i < count; i += 1){
        u64 next_period = string_find_first(str, '.');
        String_Const_u8 extension = string_prefix(str, next_period);
        str = string_skip(str, next_period + 1);
        array.strings[i] = push_string_copy(arena, extension);
    }
    push_align(arena, 8);

    return(array);
}

function Token_Array
token_array_from_text(Application_Links *, Arena *arena, String_Const_u8 data){
    Token_List list = lex_full_input_cpp(arena, data);
    return(token_array_from_list(arena, &list));
}

function void
setup_built_in_mapping(Application_Links *app, String_Const_u8 name, Mapping *mapping, i64 global_id, i64 file_id, i64 code_id){
    Thread_Context *tctx = get_thread_context(app);
    if (string_match(name, string_u8_litexpr("default")) ||
        string_match(name, string_u8_litexpr("choose"))){
        mapping_release(tctx, mapping);
        mapping_init(tctx, mapping);
        setup_default_mapping(mapping, global_id, file_id, code_id);
    }
}

function Error_Location
get_error_location(Application_Links *, u8 *base, u8 *pos){
    Error_Location location = {};
    location.line_number = 1;
    location.column_number = 1;
    for (u8 *ptr = base;
         ptr < pos;
         ptr += 1){
        if (*ptr == '\n'){
            location.line_number += 1;
            location.column_number = 1;
        }
        else{
            location.column_number += 1;
        }
    }
    return(location);
}

function String_Const_u8
config_stringize_errors(Application_Links *app, Arena *arena, Config *parsed){
    String_Const_u8 result = {};
    if (parsed->errors.first != 0){
        List_String_Const_u8 list = {};
        for (Config_Error *error = parsed->errors.first;
             error != 0;
             error = error->next){
            Error_Location location = get_error_location(app, parsed->data.str, error->pos);
            string_list_pushf(arena, &list, "%.*s:%d:%d: %.*s\n",
                              string_expand(error->file_name), location.line_number, location.column_number, string_expand(error->text));
        }
        result = string_list_flatten(arena, list);
    }
    return(result);
}

function Config_Parser
def_config_parser_init(Arena *arena, String_Const_u8 file_name, String_Const_u8 data, Token_Array array){
    Config_Parser ctx = {};
    ctx.token = array.tokens - 1;
    ctx.opl = array.tokens + array.count;
    ctx.file_name = file_name;
    ctx.data = data;
    ctx.arena = arena;
    def_config_parser_inc(&ctx);
    return(ctx);
}

function void
def_config_parser_inc(Config_Parser *ctx){
    Token *t = ctx->token;
    Token *opl = ctx->opl;
    for (t += 1;
         t < opl && (t->kind == TokenBaseKind_Comment ||
                     t->kind == TokenBaseKind_Whitespace);
         t += 1);
    ctx->token = t;
}

function u8*
def_config_parser_get_pos(Config_Parser *ctx){
    return(ctx->data.str + ctx->token->pos);
}

function b32
def_config_parser_recognize_base_kind(Config_Parser *ctx, Token_Base_Kind kind){
    b32 result = false;
    if (ctx->token < ctx->opl){
        result = (ctx->token->kind == kind);
    }
    else if (kind == TokenBaseKind_EOF){
        result = true;
    }
    return(result);
}

function b32
def_config_parser_recognize_cpp_kind(Config_Parser *ctx, Token_Cpp_Kind kind){
    b32 result = false;
    if (ctx->token < ctx->opl){
        result = (ctx->token->sub_kind == kind);
    }
    else if (kind == TokenCppKind_EOF){
        result = true;
    }
    return(result);
}

function b32
def_config_parser_recognize_boolean(Config_Parser *ctx){
    b32 result = false;
    Token *token = ctx->token;
    if (ctx->token < ctx->opl){
        result = (token->sub_kind == TokenCppKind_LiteralTrue ||
                  token->sub_kind == TokenCppKind_LiteralFalse);
    }
    return(result);
}

function b32
def_config_parser_recognize_text(Config_Parser *ctx, String_Const_u8 text){
    String_Const_u8 lexeme = def_config_parser_get_lexeme(ctx);
    return(lexeme.str != 0 && string_match(lexeme, text));
}

function b32
def_config_parser_match_cpp_kind(Config_Parser *ctx, Token_Cpp_Kind kind){
    b32 result = def_config_parser_recognize_cpp_kind(ctx, kind);
    if (result){
        def_config_parser_inc(ctx);
    }
    return(result);
}

function b32
def_config_parser_match_text(Config_Parser *ctx, String_Const_u8 text){
    b32 result = def_config_parser_recognize_text(ctx, text);
    if (result){
        def_config_parser_inc(ctx);
    }
    return(result);
}

function String_Const_u8
def_config_parser_get_lexeme(Config_Parser *ctx){
    String_Const_u8 lexeme = {};
    Token *token = ctx->token;
    if (token < ctx->opl){
        lexeme = SCu8(ctx->data.str + token->pos, token->size);
    }
    return(lexeme);
}

function Config_Integer
def_config_parser_get_int(Config_Parser *ctx){
    Config_Integer config_integer = {};
    String_Const_u8 str = def_config_parser_get_lexeme(ctx);
    if (string_match(string_prefix(str, 2), string_u8_litexpr("0x"))){
        config_integer.is_signed = false;
        config_integer.uinteger = (u32)(string_to_integer(string_skip(str, 2), 16));
    }
    else{
        b32 is_negative = (string_get_character(str, 0) == '-');
        if (is_negative){
            str = string_skip(str, 1);
        }
        config_integer.is_signed = true;
        config_integer.integer = (i32)(string_to_integer(str, 10));
        if (is_negative){
            config_integer.integer *= -1;
        }
    }
    return(config_integer);
}

function b32
def_config_parser_get_boolean(Config_Parser *ctx){
    String_Const_u8 str = def_config_parser_get_lexeme(ctx);
    return(string_match(str, string_u8_litexpr("true")));
}

function Config*
def_config_parser_top(Config_Parser *ctx){
    i32 *version = def_config_parser_version(ctx);

    Config_Assignment *first = 0;
    Config_Assignment *last = 0;
    i32 count = 0;
    for (;!def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_EOF);){
        Config_Assignment *assignment = def_config_parser_assignment(ctx);
        if (assignment != 0){
            zdll_push_back(first, last, assignment);
            count += 1;
        }
    }

    Config *config = push_array(ctx->arena, Config, 1);
    block_zero_struct(config);
    config->version = version;
    config->first = first;
    config->last = last;
    config->count = count;
    config->errors = ctx->errors;
    config->file_name = ctx->file_name;
    config->data = ctx->data;
    return(config);
}

function i32*
def_config_parser_version(Config_Parser *ctx){
    require(def_config_parser_match_text(ctx, str8_lit("version")));

    if (!def_config_parser_match_cpp_kind(ctx, TokenCppKind_ParenOp)){
        def_config_parser_push_error_here(ctx, "expected token '(' for version specifier: 'version(#)'");
        def_config_parser_recover(ctx);
        return(0);
    }

    if (!def_config_parser_recognize_base_kind(ctx, TokenBaseKind_LiteralInteger)){
        def_config_parser_push_error_here(ctx, "expected an integer constant for version specifier: 'version(#)'");
        def_config_parser_recover(ctx);
        return(0);
    }

    Config_Integer value = def_config_parser_get_int(ctx);
    def_config_parser_inc(ctx);

    if (!def_config_parser_match_cpp_kind(ctx, TokenCppKind_ParenCl)){
        def_config_parser_push_error_here(ctx, "expected token ')' for version specifier: 'version(#)'");
        def_config_parser_recover(ctx);
        return(0);
    }

    if (!def_config_parser_match_cpp_kind(ctx, TokenCppKind_Semicolon)){
        def_config_parser_push_error_here(ctx, "expected token ';' for version specifier: 'version(#)'");
        def_config_parser_recover(ctx);
        return(0);
    }

    i32 *ptr = push_array(ctx->arena, i32, 1);
    *ptr = value.integer;
    return(ptr);
}

function Config_Assignment*
def_config_parser_assignment(Config_Parser *ctx){
    u8 *pos = def_config_parser_get_pos(ctx);

    Config_LValue *l = def_config_parser_lvalue(ctx);
    if (l == 0){
        def_config_parser_push_error_here(ctx, "expected an l-value; l-value formats: 'identifier', 'identifier[#]'");
        def_config_parser_recover(ctx);
        return(0);
    }

    if (!def_config_parser_match_cpp_kind(ctx, TokenCppKind_Eq)){
        def_config_parser_push_error_here(ctx, "expected token '=' for assignment: 'l-value = r-value;'");
        def_config_parser_recover(ctx);
        return(0);
    }

    Config_RValue *r = def_config_parser_rvalue(ctx);
    if (r == 0){
        def_config_parser_push_error_here(ctx, "expected an r-value; r-value formats:\n"
                                          "\tconstants (true, false, integers, hexadecimal integers, strings, characters)\n"
                                          "\tany l-value that is set in the file\n"
                                          "\tcompound: '{ compound-element, compound-element, compound-element ...}'\n"
                                          "\ta compound-element is an r-value, and can have a layout specifier\n"
                                          "\tcompound-element with layout specifier: .name = r-value, .integer = r-value");
        def_config_parser_recover(ctx);
        return(0);
    }

    if (!def_config_parser_match_cpp_kind(ctx, TokenCppKind_Semicolon)){
        def_config_parser_push_error_here(ctx, "expected token ';' for assignment: 'l-value = r-value;'");
        def_config_parser_recover(ctx);
        return(0);
    }

    Config_Assignment *assignment = push_array_zero(ctx->arena, Config_Assignment, 1);
    assignment->pos = pos;
    assignment->l = l;
    assignment->r = r;
    return(assignment);
}

function Config_LValue*
def_config_parser_lvalue(Config_Parser *ctx){
    require(def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_Identifier));
    String_Const_u8 identifier = def_config_parser_get_lexeme(ctx);
    def_config_parser_inc(ctx);

    i32 index = 0;
    if (def_config_parser_match_cpp_kind(ctx, TokenCppKind_BrackOp)){
        require(def_config_parser_recognize_base_kind(ctx, TokenBaseKind_LiteralInteger));
        Config_Integer value = def_config_parser_get_int(ctx);
        index = value.integer;
        def_config_parser_inc(ctx);
        require(def_config_parser_match_cpp_kind(ctx, TokenCppKind_BrackCl));
    }

    Config_LValue *lvalue = push_array_zero(ctx->arena, Config_LValue, 1);
    lvalue->identifier = identifier;
    lvalue->index = index;
    return(lvalue);
}

function Config_RValue*
def_config_parser_rvalue(Config_Parser *ctx){
    Config_RValue *rvalue = 0;
    if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_Identifier)){
        Config_LValue *l = def_config_parser_lvalue(ctx);
        require(l != 0);
        rvalue = push_array_zero(ctx->arena, Config_RValue, 1);
        rvalue->type = ConfigRValueType_LValue;
        rvalue->lvalue = l;
    }
    else if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_BraceOp)){
        if (ctx->depth >= config_parser_max_depth){
            def_config_parser_push_error_here(ctx, "compound nesting is too deep");
            return(0);
        }
        def_config_parser_inc(ctx);
        ctx->depth += 1;
        Config_Compound *compound = def_config_parser_compound(ctx);
        ctx->depth -= 1;
        require(compound != 0);
        rvalue = push_array_zero(ctx->arena, Config_RValue, 1);
        rvalue->type = ConfigRValueType_Compound;
        rvalue->compound = compound;
    }
    else if (def_config_parser_recognize_boolean(ctx)){
        b32 b = def_config_parser_get_boolean(ctx);
        def_config_parser_inc(ctx);
        rvalue = push_array_zero(ctx->arena, Config_RValue, 1);
        rvalue->type = ConfigRValueType_Boolean;
        rvalue->boolean = b;
    }
    else if (def_config_parser_recognize_base_kind(ctx, TokenBaseKind_LiteralInteger)){
        Config_Integer value = def_config_parser_get_int(ctx);
        def_config_parser_inc(ctx);
        rvalue = push_array_zero(ctx->arena, Config_RValue, 1);
        rvalue->type = ConfigRValueType_Integer;
        if (value.is_signed){
            rvalue->integer = value.integer;
        }
        else{
            rvalue->uinteger = value.uinteger;
        }
    }
    else if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_LiteralString)){
        String_Const_u8 s = def_config_parser_get_lexeme(ctx);
        def_config_parser_inc(ctx);
        s = string_chop(string_skip(s, 1), 1);
        String_Const_u8 interpreted = string_interpret_escapes(ctx->arena, s);
        rvalue = push_array_zero(ctx->arena, Config_RValue, 1);
        rvalue->type = ConfigRValueType_String;
        rvalue->string = interpreted;
    }
    return(rvalue);
}

function void
config_parser__compound__check(Config_Parser *ctx, Config_Compound *compound){
    b32 implicit_index_allowed = true;
    for (Config_Compound_Element *node = compound->first;
         node != 0;
         node = node->next){
        if (node->l.type != ConfigLayoutType_Unset){
            implicit_index_allowed = false;
        }
        else if (!implicit_index_allowed){
            def_config_parser_push_error(ctx, node->l.pos,
                                         "encountered unlabeled member after one or more labeled members");
        }
    }
}

function Config_Compound*
def_config_parser_compound(Config_Parser *ctx){
    Config_Compound_Element *first = 0;
    Config_Compound_Element *last = 0;
    i32 count = 0;

    Config_Compound_Element *element = def_config_parser_element(ctx);
    require(element != 0);
    zdll_push_back(first, last, element);
    count += 1;

    for (;def_config_parser_match_cpp_kind(ctx, TokenCppKind_Comma);){
        if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_BraceCl)){
            break;
        }
        element = def_config_parser_element(ctx);
        require(element != 0);
        zdll_push_back(first, last, element);
        count += 1;
    }

    require(def_config_parser_match_cpp_kind(ctx, TokenCppKind_BraceCl));

    Config_Compound *compound = push_array(ctx->arena, Config_Compound, 1);
    block_zero_struct(compound);
    compound->first = first;
    compound->last = last;
    compound->count = count;
    config_parser__compound__check(ctx, compound);
    return(compound);
}

function Config_Compound_Element*
def_config_parser_element(Config_Parser *ctx){
    Config_Layout layout = {};
    layout.pos = def_config_parser_get_pos(ctx);
    if (def_config_parser_match_cpp_kind(ctx, TokenCppKind_Dot)){
        if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_Identifier)){
            layout.type = ConfigLayoutType_Identifier;
            layout.identifier = def_config_parser_get_lexeme(ctx);
            def_config_parser_inc(ctx);
        }
        else if (def_config_parser_recognize_base_kind(ctx, TokenBaseKind_LiteralInteger)){
            layout.type = ConfigLayoutType_Integer;
            Config_Integer value = def_config_parser_get_int(ctx);
            layout.integer = value.integer;
            def_config_parser_inc(ctx);
        }
        else{
            return(0);
        }
        require(def_config_parser_match_cpp_kind(ctx, TokenCppKind_Eq));
    }
    Config_RValue *rvalue = def_config_parser_rvalue(ctx);
    require(rvalue != 0);
    Config_Compound_Element *element = push_array(ctx->arena, Config_Compound_Element, 1);
    block_zero_struct(element);
    element->l = layout;
    element->r = rvalue;
    return(element);
}

function Config*
def_config_from_text(Application_Links *app, Arena *arena, String_Const_u8 file_name, String_Const_u8 data){
    Config *parsed = 0;
    Temp_Memory restore_point = begin_temp(arena);
    Token_Array array = token_array_from_text(app, arena, data);
    if (array.tokens != 0){
        Config_Parser ctx = def_config_parser_init(arena, file_name, data, array);
        parsed = def_config_parser_top(&ctx);
        if (parsed == 0){
            end_temp(restore_point);
        }
    }
    return(parsed);
}

function Config_Error*
def_config_push_error(Arena *arena, Config_Error_List *list, String_Const_u8 file_name, u8 *pos, const char *error_text){
    Config_Error *error = push_array(arena, Config_Error, 1);
    zdll_push_back(list->first, list->last, error);
    list->count += 1;
    error->file_name = file_name;
    error->pos = pos;
    error->text = push_string_copy(arena, SCu8(error_text));
    return(error);
}

function Config_Error*
def_config_push_error(Arena *arena, Config *config, u8 *pos, const char *error_text){
    return(def_config_push_error(arena, &config->errors, config->file_name, pos, error_text));
}

function void
def_config_parser_push_error(Config_Parser *ctx, u8 *pos, const char *error_text){
    def_config_push_error(ctx->arena, &ctx->errors, ctx->file_name, pos, error_text);
}

function void
def_config_parser_push_error_here(Config_Parser *ctx, const char *error_text){
    def_config_parser_push_error(ctx, def_config_parser_get_pos(ctx), error_text);
}

function void
def_config_parser_recover(Config_Parser *ctx){
    for (;;){
        if (def_config_parser_match_cpp_kind(ctx, TokenCppKind_Semicolon)){
            break;
        }
        if (def_config_parser_recognize_cpp_kind(ctx, TokenCppKind_EOF)){
            break;
        }
        def_config_parser_inc(ctx);
    }
}

function Config_Get_Result
config_var(Config *config, String_Const_u8 var_name, i32 subscript);

function b32
def_var_dump_rvalue(Arena *scratch, Config *config, Variable_Handle dst, String_ID l_value, Config_RValue *r, i32 depth, i32 *count){
    if (depth > config_parser_max_depth || *count >= config_dump_max_count){
        return(false);
    }
    *count += 1;
    Temp_Memory_Block temp(scratch);
    b32 result = true;

    b32 *boolean = 0;
    i32 *integer = 0;
    String_Const_u8 *string = 0;
    Config_Compound *compound = 0;

    Config_Get_Result get_result = {};

    switch (r->type){
        case ConfigRValueType_LValue:
        {
            Config_LValue *l = r->lvalue;
            if (l != 0){
                get_result = config_var(config, l->identifier, l->index);
                if (get_result.success){
                    switch (get_result.type){
                        case ConfigRValueType_Boolean:
                        {
                            boolean = &get_result.boolean;
                        }break;

                        case ConfigRValueType_Integer:
                        {
                            integer = &get_result.integer;
                        }break;

                        case ConfigRValueType_String:
                        {
                            string = &get_result.string;
                        }break;

                        case ConfigRValueType_Compound:
                        {
                            compound = get_result.compound;
                        }break;
                    }
                }
            }
        }break;

        case ConfigRValueType_Boolean:
        {
            boolean = &r->boolean;
        }break;

        case ConfigRValueType_Integer:
        {
            integer = &r->integer;
        }break;

        case ConfigRValueType_String:
        {
            string = &r->string;
        }break;

        case ConfigRValueType_Compound:
        {
            compound = r->compound;
        }break;
    }

    if (boolean != 0){
        String_ID val = 0;
        if (*boolean){
            val = vars_save_string(str8_lit("true"));
        }
        else{
            val = vars_save_string(str8_lit("false"));
        }
        vars_new_variable(dst, l_value, val);
    }
    else if (integer != 0){
        String_ID val = vars_save_string(push_u8_stringf(scratch, "%d", *integer));
        vars_new_variable(dst, l_value, val);
    }
    else if (string != 0){
        String_ID val = vars_save_string(*string);
        vars_new_variable(dst, l_value, val);
    }
    else if (compound != 0){
        Variable_Handle sub_var = vars_new_variable(dst, l_value);

        i32 implicit_index = 0;
        b32 implicit_allowed = true;

        Config_Compound_Element *node = 0;
        if (compound != 0){
            node = compound->first;
        }
        for (; node != 0;
             node = node->next, implicit_index += 1){
            String_ID sub_l_value = 0;

            switch (node->l.type){
                case ConfigLayoutType_Unset:
                {
                    if (implicit_allowed){
                        sub_l_value = vars_save_string(push_u8_stringf(scratch, "%d", implicit_index));
                    }
                }break;

                case ConfigLayoutType_Identifier:
                {
                    implicit_allowed = false;
                    sub_l_value = vars_save_string(node->l.identifier);
                }break;

                case ConfigLayoutType_Integer:
                {
                    implicit_allowed = false;
                    sub_l_value = vars_save_string(push_u8_stringf(scratch, "%d", node->l.integer));
                }break;
            }

            if (sub_l_value != 0){
                Config_RValue *r = node->r;
                if (r != 0){
                    if (!def_var_dump_rvalue(scratch, config, sub_var, sub_l_value, r, depth + 1, count)){
                        result = false;
                        break;
                    }
                }
            }
        }
    }
    return(result);
}

function Variable_Handle
def_fill_var_from_config(Arena *scratch, Variable_Handle parent, String_ID key, Config *config, b32 *complete){
    Variable_Handle result = vars_get_nil();
    *complete = true;

    if (key != 0){
        String_ID file_name_id = vars_save_string(config->file_name);
        result = vars_new_variable(parent, key, file_name_id);

        Variable_Handle var = result;

        Temp_Memory_Block temp(scratch);
        i32 count = 0;

        if (config->version != 0){
            String_ID version_key = vars_save_string(string_u8_litexpr("version"));
            String_ID version_value = vars_save_string(push_u8_stringf(scratch, "%d", *config->version));
            vars_new_variable(parent, version_key, version_value);
        }

        for (Config_Assignment *node = config->first;
             node != 0;
             node = node->next){
            String_ID l_value = 0;
            Config_LValue *l = node->l;
            if (l != 0){
                String_Const_u8 string = l->identifier;
                if (l->index != 0){
                    string = push_u8_stringf(scratch, "%.*s.%d", string_expand(string), l->index);
                }
                l_value = vars_save_string(string);
            }

            if (l_value != 0){
                Config_RValue *r = node->r;
                if (r != 0){
                    if (!def_var_dump_rvalue(scratch, config, var, l_value, r, 0, &count)){
                        *complete = false;
                        break;
                    }
                }
            }
        }
    }

    return(result);
}

function Variable_Handle
def_fill_var_from_config(Application_Links *app, Variable_Handle parent, String_ID key, Config *config){
    Scratch_Block scratch(app);
    b32 complete = true;
    Variable_Handle result = def_fill_var_from_config(scratch, parent, key, config, &complete);
    if (!complete){
        String8 msg = push_u8_stringf(scratch, "%.*s: the values are too deep or too many; the rest is not loaded\n", string_expand(config->file_name));
        print_message(app, msg);
    }
    return(result);
}

global const u64 def_config_lookup_count = 4;
global String_ID def_config_lookup_table[def_config_lookup_count] = {};

function void
_def_config_table_init(void){
    if (def_config_lookup_table[0] == 0){
        def_config_lookup_table[0] = vars_save_string(str8_lit("ses_config"));
        def_config_lookup_table[1] = vars_save_string(str8_lit("prj_config"));
        def_config_lookup_table[2] = vars_save_string(str8_lit("usr_config"));
        def_config_lookup_table[3] = vars_save_string(str8_lit("def_config"));
    }
}

function Variable_Handle
def_get_config_var(String_ID key){
    _def_config_table_init();

    Variable_Handle result = vars_get_nil();
    Variable_Handle root = vars_get_root();
    for (u64 i = 0; i < def_config_lookup_count; i += 1){
        String_ID block_key = def_config_lookup_table[i];
        Variable_Handle block_var = vars_read_key(root, block_key);
        Variable_Handle var = vars_read_key(block_var, key);
        if (!vars_is_nil(var)){
            result = var;
            break;
        }
    }

    return(result);
}

function void
def_set_config_var(String_ID key, String_ID val){
    _def_config_table_init();
    Variable_Handle root = vars_get_root();
    Variable_Handle block_var = vars_read_key(root, def_config_lookup_table[0]);
	if (vars_is_nil(block_var)){
		block_var = vars_new_variable(root, def_config_lookup_table[0]);
	}
    vars_new_variable(block_var, key, val);
}

function b32
def_get_config_b32(String_ID key){
    Variable_Handle var = def_get_config_var(key);
    String_ID val = vars_string_id_from_var(var);
    b32 result = (val != 0 && val != vars_save_string_lit("false"));
    return(result);
}

function void
def_set_config_b32(String_ID key, b32 val){
    String_ID val_id = val?vars_save_string_lit("true"):vars_save_string_lit("false");
    def_set_config_var(key, val_id);
}

function String_Const_u8
def_get_config_string(Arena *arena, String_ID key){
    Variable_Handle var = def_get_config_var(key);
    String_Const_u8 result = vars_string_from_var(arena, var);
    return(result);
}

function void
def_set_config_string(String_ID key, String_Const_u8 val){
    def_set_config_var(key, vars_save_string(val));
}

function u64
def_get_config_u64(Application_Links *app, String_ID key){
    Scratch_Block scratch(app);
    Variable_Handle var = def_get_config_var(key);
    u64 result = vars_u64_from_var(app, var);
    return(result);
}

function Config_Assignment*
config_lookup_assignment(Config *config, String_Const_u8 var_name, i32 subscript){
    Config_Assignment *assignment = 0;
    for (assignment = config->first;
         assignment != 0;
         assignment = assignment->next){
        Config_LValue *l = assignment->l;
        if (l != 0 && string_match(l->identifier, var_name) && l->index == subscript){
            break;
        }
    }
    return(assignment);
}

function Config_Get_Result
config_evaluate_rvalue(Config *config, Config_Assignment *assignment, Config_RValue *r){
    Config_Get_Result result = {};
    if (r != 0 && !assignment->visited){
        if (r->type == ConfigRValueType_LValue){
            assignment->visited = true;
            Config_LValue *l = r->lvalue;
            result = config_var(config, l->identifier, l->index);
            assignment->visited = false;
        }
        else{
            result.success = true;
            result.pos = assignment->pos;
            result.type = r->type;
            switch (r->type){
                case ConfigRValueType_Boolean:
                {
                    result.boolean = r->boolean;
                }break;

                case ConfigRValueType_Integer:
                {
                    result.integer = r->integer;
                }break;

                case ConfigRValueType_String:
                {
                    result.string = r->string;
                }break;

                case ConfigRValueType_Compound:
                {
                    result.compound = r->compound;
                }break;
            }
        }
    }
    return(result);
}

function Config_Get_Result
config_var(Config *config, String_Const_u8 var_name, i32 subscript){
    Config_Get_Result result = {};
    Config_Assignment *assignment = config_lookup_assignment(config, var_name, subscript);
    if (assignment != 0){
        result = config_evaluate_rvalue(config, assignment, assignment->r);
    }
    return(result);
}

function Config_Get_Result
config_compound_member(Config *config, Config_Compound *compound, String_Const_u8 var_name, i32 index){
    Config_Get_Result result = {};
    i32 implicit_index = 0;
    b32 implicit_index_is_valid = true;
    for (Config_Compound_Element *element = compound->first;
         element != 0;
         element = element->next, implicit_index += 1){
        b32 element_matches_query = false;
        switch (element->l.type){
            case ConfigLayoutType_Unset:
            {
                if (implicit_index_is_valid && index == implicit_index){
                    element_matches_query = true;
                }
            }break;

            case ConfigLayoutType_Identifier:
            {
                implicit_index_is_valid = false;
                if (string_match(element->l.identifier, var_name)){
                    element_matches_query = true;
                }
            }break;

            case ConfigLayoutType_Integer:
            {
                implicit_index_is_valid = false;
                if (element->l.integer == index){
                    element_matches_query = true;
                }
            }break;
        }
        if (element_matches_query){
            Config_Assignment dummy_assignment = {};
            dummy_assignment.pos = element->l.pos;
            result = config_evaluate_rvalue(config, &dummy_assignment, element->r);
            break;
        }
    }
    return(result);
}

function b32
config_compound_string_member(Config *config, Config_Compound *compound,
                              String_Const_u8 var_name, i32 index, String_Const_u8* var_out){
    Config_Get_Result result = config_compound_member(config, compound, var_name, index);
    b32 success = (result.success && result.type == ConfigRValueType_String);
    if (success){
        *var_out = result.string;
    }
    return(success);
}

function Config_Get_Result
config_compound_item(Config *config, Config_Compound *compound, i32 index){
    return(config_compound_member(config, compound, string_u8_litexpr("~"), index));
}

function void
change_mode(Application_Links *app, String_Const_u8 mode){
    fcoder_mode = FCoderMode_Original;
    if (string_match(mode, string_u8_litexpr("5ed"))){
        fcoder_mode = FCoderMode_Original;
    }
    else if (string_match(mode, string_u8_litexpr("notepad-like"))){
        begin_notepad_mode(app);
    }
    else{
        print_message(app, string_u8_litexpr("Unknown mode.\n"));
    }
}

struct Theme_Parse_Notes{
    i32 skipped_names;
    i32 skipped_values;
};
global Theme_Parse_Notes theme_last_notes = {};

function void
theme_note(Application_Links *app, Arena *arena, Config *parsed, u8 *pos, const char *what, String_Const_u8 name){
    Error_Location location = get_error_location(app, parsed->data.str, pos);
    String_Const_u8 text = push_u8_stringf(arena, "%.*s:%d:%d: warning: %s '%.*s', skipped\n",
                                           string_expand(parsed->file_name), location.line_number, location.column_number,
                                           what, string_expand(name));
    print_message(app, text);
}

function b32
theme_is_too_new(Config *parsed){
    return(parsed != 0 && parsed->version != 0 && *parsed->version > THEME_VERSION);
}

function Config*
theme_parse__data(Application_Links *app, Arena *arena, String_Const_u8 file_name, String_Const_u8 data, Arena *color_arena, Color_Table *color_table){
    Config *parsed = def_config_from_text(app, arena, file_name, data);
    block_zero_struct(&theme_last_notes);
    theme_style_defaults(color_table, color_arena);
    if (theme_is_too_new(parsed)){
        String_Const_u8 text = push_u8_stringf(arena, "this theme is version %d and this 5ed reads themes up to version %d",
                                               *parsed->version, THEME_VERSION);
        def_config_push_error(arena, &parsed->errors, parsed->file_name, parsed->data.str, (const char*)text.str);
    }
    if (parsed != 0 && !theme_is_too_new(parsed)){
        for (Config_Assignment *node = parsed->first;
             node != 0;
             node = node->next){
            Scratch_Block scratch(app, arena);
            Config_LValue *l = node->l;
            String_Const_u8 l_name = push_string_copy(scratch, l->identifier);
            Managed_ID id = managed_ids_get(&api_models(app)->managed_id_set, string_u8_litexpr("colors"), l_name);
            Config_Get_Result value = config_var(parsed, l_name, 0);
            if (id != 0 && value.success && value.type == ConfigRValueType_Integer){
                color_table->arrays[id%color_table->count] = make_colors(color_arena, value.uinteger);
            }
            else if (id != 0 && value.success && value.type == ConfigRValueType_Compound){
                local_persist u32 color_array[256];
                i32 counter = 0;
                for (i32 i = 0; counter < 256; i += 1){
                    Config_Get_Result item = config_compound_item(parsed, value.compound, i);
                    if (!item.success){
                        break;
                    }
                    if (item.type == ConfigRValueType_Integer){
                        color_array[counter] = item.uinteger;
                        counter += 1;
                    }
                }
                color_table->arrays[id%color_table->count] = make_colors(color_arena, color_array, counter);
            }
            else if (id == 0){
                theme_last_notes.skipped_names += 1;
                theme_note(app, scratch, parsed, node->pos, "the name", l_name);
            }
            else{
                theme_last_notes.skipped_values += 1;
                theme_note(app, scratch, parsed, node->pos, "the value of", l_name);
            }
        }
    }
    return(parsed);
}

function Config*
theme_parse__buffer(Application_Links *app, Arena *arena, Buffer_ID buffer, Arena *color_arena, Color_Table *color_table){
    String_Const_u8 contents = push_whole_buffer(app, arena, buffer);
    Config *parsed = 0;
    if (contents.str != 0){
        String_Const_u8 file_name = push_buffer_file_name(app, arena, buffer);
        parsed = theme_parse__data(app, arena, file_name, contents, color_arena, color_table);
    }
    return(parsed);
}

function Config*
theme_parse__file_name(Application_Links *app, Arena *arena, char *file_name, Arena *color_arena, Color_Table *color_table){
    Config *parsed = 0;
	FILE* file = fopen(file_name, "rb");
    if (file == 0){
        file = def_search_normal_fopen(arena, file_name, "rb");
    }
    if (file != 0){
        String_Const_u8 data = dump_file_handle(arena, file);
        fclose(file);
        parsed = theme_parse__data(app, arena, SCu8(file_name), data, color_arena, color_table);
    }
    if (parsed == 0){
        Scratch_Block scratch(app, arena);
        String_Const_u8 str = push_u8_stringf(scratch, "Did not find %s, theme not loaded", file_name);
        print_message(app, str);
    }
    return(parsed);
}

// A face for a font file: one that is loaded already, else a new face from `name` as a path, else from
// `fonts/<name>` in the search list. A file that is not found gives 0, since a face that cannot load is fatal.
function Face_ID
face_from_font_name(Application_Links *app, Arena *arena, Face_Description description, String_Const_u8 name){
    description.font.file_name = name;
    Face_ID result = face_id_from_description(app, &description);
    if (result == 0){
        String8 path = {};
        if (string_get_character(name, 0) == '/' &&
            system_quick_file_attributes(arena, name).last_write_time > 0){
            path = name;
        }
        else{
            path = def_search_normal_full_path(arena, push_u8_stringf(arena, "fonts/%.*s", string_expand(name)));
        }
        if (path.size > 0){
            description.font.file_name = path;
            result = face_id_from_description(app, &description);
            if (result == 0){
                result = try_create_new_face(app, &description);
            }
        }
    }
    return(result);
}

// The interface face: `ui_font_name` (empty uses the code font) at `ui_font_size` (0 uses the code size,
// and `-f` wins over both). With neither key set there is no separate face and the chrome uses the code face.
function void
load_ui_face(Application_Links *app, Face_Description code_description, i32 override_font_size){
    Scratch_Block scratch(app);
    ui_face_id = 0;
    String_Const_u8 name = def_get_config_string(scratch, vars_save_string_lit("ui_font_name"));
    i32 size = (i32)def_get_config_u64(app, vars_save_string_lit("ui_font_size"));
    if (name.size == 0 && size == 0){
        return;
    }
    Face_Description description = get_face_description(app, 0);
    description.parameters = code_description.parameters;
    if (override_font_size == 0 && size > 0){
        description.parameters.pt_size = size;
    }
    if (name.size == 0){
        name = description.font.file_name;
    }
    ui_face_id = face_from_font_name(app, scratch, description, name);
    if (ui_face_id == 0){
        print_message(app, push_u8_stringf(scratch, "ui_font_name: could not load %.*s, the interface uses the code font\n",
                                           string_expand(name)));
    }
}

function void
load_config_and_apply(Application_Links *app, Arena *out_arena, i32 override_font_size, b32 override_hinting){
    Scratch_Block scratch(app, out_arena);

    linalloc_clear(out_arena);

    Config *parsed = 0;
    FILE *file = def_search_normal_fopen(scratch, "config.5ed", "rb");
    if (file != 0){
        String_Const_u8 data = dump_file_handle(scratch, file);
        fclose(file);
        if (data.str != 0){
            parsed = def_config_from_text(app, scratch, str8_lit("config.5ed"), data);
        }
    }

    if (parsed != 0){
        String_Const_u8 error_text = config_stringize_errors(app, scratch, parsed);
        if (error_text.str != 0){
            print_message(app, string_u8_litexpr("trying to load config file:\n"));
            print_message(app, error_text);
        }

        if (error_text.str == 0){
            Variable_Handle config_var = def_fill_var_from_config(app, vars_get_root(),
                                                                  vars_save_string_lit("def_config"),
                                                                  parsed);
			vars_print(app, config_var);
            print_message(app, string_u8_litexpr("\n"));
        }
    }
    else{
        print_message(app, string_u8_litexpr("Using default config:\n"));
        Face_Description description = get_face_description(app, 0);
        if (description.font.file_name.str != 0){
            def_set_config_string(vars_save_string_lit("default_font_name"), description.font.file_name);
        }
    }

    String_Const_u8 default_font_name = def_get_config_string(scratch, vars_save_string_lit("default_font_name"));
    if (default_font_name.size == 0){
        default_font_name = string_u8_litexpr("adwaita-mono.ttf");
    }

    String_Const_u8 mode = def_get_config_string(scratch, vars_save_string_lit("mode"));
    change_mode(app, mode);

    b32 lalt_lctrl_is_altgr = def_get_config_b32(vars_save_string_lit("lalt_lctrl_is_altgr"));
    api_models(app)->settings.lctrl_lalt_is_altgr = (b32)(lalt_lctrl_is_altgr != 0);

    String_Const_u8 default_theme_name = def_get_config_string(scratch, vars_save_string_lit("default_theme_name"));
    Color_Table *colors = get_color_table_by_name(default_theme_name);
    set_active_color(colors);

    Face_Description description = {};
    if (override_font_size != 0){
        description.parameters.pt_size = override_font_size;
    }
    else{
        description.parameters.pt_size = (i32)def_get_config_u64(app, vars_save_string_lit("default_font_size"));
    }
    if (description.parameters.pt_size == 0){
        description.parameters.pt_size = 12;
    }

    b32 default_font_hinting = def_get_config_b32(vars_save_string_lit("default_font_hinting"));
    description.parameters.hinting = default_font_hinting || override_hinting;

    Face_Antialiasing_Mode aa_mode = FaceAntialiasingMode_8BitMono;
    String8 aa_mode_string = def_get_config_string(scratch, vars_save_string_lit("default_font_aa_mode"));
    if (string_match(aa_mode_string, str8_lit("8bit"))){
        aa_mode = FaceAntialiasingMode_8BitMono;
    }
    else if (string_match(aa_mode_string, str8_lit("1bit"))){
        aa_mode = FaceAntialiasingMode_1BitMono;
    }
    description.parameters.aa_mode = aa_mode;

    description.font.file_name = default_font_name;
    if (!modify_global_face_by_description(app, description)){
        String8 name_in_fonts_folder = push_u8_stringf(scratch, "fonts/%.*s", string_expand(default_font_name));
        description.font.file_name = def_search_normal_full_path(scratch, name_in_fonts_folder);
        modify_global_face_by_description(app, description);
    }

    load_ui_face(app, description, override_font_size);

    b32 bind_by_physical_key = def_get_config_b32(vars_save_string_lit("bind_by_physical_key"));
    if (bind_by_physical_key){
        system_set_key_mode(KeyMode_Physical);
    }
    else{
        system_set_key_mode(KeyMode_LanguageArranged);
    }
}

function void
load_theme_file_into_live_set(Application_Links *app, char *file_name){
    Arena *arena = &global_theme_arena;
    Color_Table color_table = make_color_table(app, arena);
    Scratch_Block scratch(app, arena);
    Config *config = theme_parse__file_name(app, scratch, file_name, arena, &color_table);
    if (config == 0){
        return;
    }
    String_Const_u8 error_text = config_stringize_errors(app, scratch, config);
    print_message(app, error_text);
    if (theme_is_too_new(config)){
        print_message(app, push_u8_stringf(scratch, "%s: theme not loaded\n", file_name));
        return;
    }

    String_Const_u8 name = SCu8(file_name);
    name = string_front_of_path(name);
    if (string_match(string_postfix(name, 4), string_u8_litexpr(".5ed"))){
        name = string_chop(name, 4);
    }
    save_theme(color_table, name);
    theme_node_set_path(global_theme_list.last, SCu8(file_name));
}

global Dir_Watch theme_watch = {};
global char theme_watch_dir[4096] = {};

function void
theme_path_split(String_Const_u8 path, char *dir, u64 dir_max, char *base, u64 base_max){
    u64 slash = string_find_last(path, '/');
    String_Const_u8 d = (slash < path.size)?string_prefix(path, slash):string_u8_litexpr(".");
    String_Const_u8 b = (slash < path.size)?string_skip(path, slash + 1):path;
    snprintf(dir, dir_max, "%.*s", string_expand(d));
    snprintf(base, base_max, "%.*s", string_expand(b));
}

function void
theme_reload_file(Application_Links *app, Color_Table_Node *first_node){
    Arena *arena = &global_theme_arena;
    Scratch_Block scratch(app, arena);
    char *path = (char*)push_u8_stringf(scratch, "%.*s", string_expand(first_node->path)).str;
    Color_Table color_table = make_color_table(app, arena);
    Config *config = theme_parse__file_name(app, scratch, path, arena, &color_table);
    if (config == 0){
        return;
    }
    String_Const_u8 error_text = config_stringize_errors(app, scratch, config);
    if (error_text.size > 0){
        print_message(app, error_text);
        print_message(app, push_u8_stringf(scratch, "%s: not reloaded, the theme stays as it was\n", path));
        return;
    }
    for (Color_Table_Node *node = global_theme_list.first; node != 0; node = node->next){
        if (string_match(node->path, first_node->path)){
            b32 was_active = (active_color_table.arrays == node->table.arrays);
            node->table = color_table;
            if (was_active){
                active_color_table = node->table;
            }
        }
    }
    print_message(app, push_u8_stringf(scratch, "%s: reloaded\n", path));
    theme_shaders_tick(app, first_node, true);
    animate_in_n_milliseconds(app, 0);
}

function f32
theme_animation_idle_timeout(Application_Links *app){
    Variable_Handle var = def_get_config_var(vars_save_string_lit("animation_idle_timeout"));
    if (vars_is_nil(var)){
        return(120.f);
    }
    Scratch_Block scratch(app);
    String_Const_u8 text = vars_string_from_var(scratch, var);
    if (string_match(text, str8_lit("never"))){
        return(0.f);
    }
    return((f32)vars_u64_from_var(app, var));
}

function void
theme_animation_update(Application_Links *app, Frame_Info frame_info){
    f32 timeout = theme_animation_idle_timeout(app);
    theme_animation_awake = (frame_info.window_focused &&
                             (timeout <= 0.f || frame_info.idle_seconds < timeout));
}

function void
theme_tick(Application_Links *app){
    Color_Table_Node *active = theme_active_node();
    theme_shaders_tick(app, active, false);
    if (active == 0){
        if (theme_watch.active){
            system_dirwatch_close(&theme_watch);
            theme_watch_dir[0] = 0;
        }
        return;
    }
    char dir[4096];
    char base[1024];
    theme_path_split(active->path, dir, sizeof(dir), base, sizeof(base));
    if (!theme_watch.active || strcmp(dir, theme_watch_dir) != 0){
        if (theme_watch.active){
            system_dirwatch_close(&theme_watch);
        }
        theme_watch_dir[0] = 0;
        if (!system_dirwatch_open_depth(dir, 1, &theme_watch)){
            return;
        }
        snprintf(theme_watch_dir, sizeof(theme_watch_dir), "%s", dir);
    }
    char shader_dir[8192];
    snprintf(shader_dir, sizeof(shader_dir), "%s/%.*s", dir, (int)(strlen(base) > 4?strlen(base) - 4:strlen(base)), base);
    b32 changed = false;
    b32 shaders_changed = false;
    char path[4096];
    char event_dir[4096];
    char event_base[1024];
    while (system_dirwatch_next(&theme_watch, path, sizeof(path))){
        theme_path_split(SCu8((u8*)path), event_dir, sizeof(event_dir), event_base, sizeof(event_base));
        if (strcmp(event_dir, dir) == 0 && strcmp(event_base, base) == 0){
            changed = true;
        }
        else if (strcmp(event_dir, shader_dir) == 0 &&
                 (strcmp(event_base, "ui.frag") == 0 || strcmp(event_base, "post.frag") == 0)){
            shaders_changed = true;
        }
    }
    if (changed){
        theme_reload_file(app, active);
    }
    else if (shaders_changed){
        Scratch_Block scratch(app);
        theme_shaders_tick(app, active, true);
        print_message(app, push_u8_stringf(scratch, "%s: shaders read again\n", shader_dir));
    }
}

function void
load_folder_of_themes_into_live_set(Application_Links *app, String_Const_u8 path){
    Scratch_Block scratch(app);

    File_List list = system_get_file_list(scratch, path);
    for (File_Info **ptr = list.infos, **end = list.infos + list.count;
         ptr < end;
         ptr += 1){
        File_Info *info = *ptr;
        if (!HasFlag(info->attributes.flags, FileAttribute_IsDirectory)){
            String_Const_u8 name = info->file_name;
            if (string_match(string_postfix(name, 4), str8_lit(".5ed"))){
                Temp_Memory_Block temp(scratch);
                String_Const_u8 full_name = push_u8_stringf(scratch, "%.*s/%.*s",
                                                            string_expand(path),
                                                            string_expand(name));
                load_theme_file_into_live_set(app, (char*)full_name.str);
            }
        }
    }
}

CUSTOM_COMMAND_SIG(load_theme_current_buffer)
{
    View_ID view = get_active_view(app, Access_ReadVisible);
    Buffer_ID buffer = view_get_buffer(app, view, Access_ReadVisible);

    Scratch_Block scratch(app);
    String_Const_u8 file_name = push_buffer_file_name(app, scratch, buffer);
    if (file_name.size > 0){
        Arena *arena = &global_theme_arena;
        Color_Table color_table = make_color_table(app, arena);
        Config *config = theme_parse__buffer(app, scratch, buffer, arena, &color_table);
        String_Const_u8 error_text = config_stringize_errors(app, scratch, config);
        print_message(app, error_text);

        u64 problem_score = 0;
        if ((u64)color_table.count < defcolor_line_numbers_text){
            problem_score = defcolor_line_numbers_text - color_table.count;
        }
        for (i32 i = 0; i < color_table.count; i += 1){
            if (color_table.arrays[i].count == 0){
                problem_score += 1;
            }
        }

        if (error_text.size > 0 || problem_score >= 10){
            String_Const_u8 string = push_u8_stringf(scratch, "There appears to be a problem parsing %.*s; no theme change applied\n", string_expand(file_name));
            print_message(app, string);
        }
        else{
            String_Const_u8 name = string_front_of_path(file_name);
            if (string_match(string_postfix(name, 4), string_u8_litexpr(".5ed"))){
                name = string_chop(name, 4);
            }
            save_theme(color_table, name);
            theme_node_set_path(global_theme_list.last, file_name);

            Color_Table_Node *node = global_theme_list.last;
            if (node != 0 && string_match(node->name, name)){
                active_color_table = node->table;
            }
        }
    }
}

CUSTOM_COMMAND_SIG(go_to_user_directory)
{
    Scratch_Block scratch(app);
    String_Const_u8 hot = push_hot_directory(app, scratch);
    String8 config_dir = system_get_path(scratch, SystemPath_ConfigDirectory);
    if (config_dir.size > 0){
        String8 quoted = prj_shell_quote(scratch, config_dir);
        String8 cmd = push_u8_stringf(scratch, "mkdir -p -- %.*s", string_expand(quoted));
        exec_system_command(app, 0, buffer_identifier(0), hot, cmd, 0);
        hot_directory_set(&api_models(app)->hot_directory, config_dir);
    }
}
