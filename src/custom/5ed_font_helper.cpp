internal Face_Description
get_buffer_face_description(Application_Links *app, Buffer_ID buffer){
    Face_ID current_id = get_face_id(app, buffer);
    Face_Description description = {};
    if (current_id != 0){
        description = get_face_description(app, current_id);
    }
    return(description);
}

internal b32
face_description_match(Face_Description *a, Face_Description *b){
    b32 result = false;
    if (string_match(a->font.file_name, b->font.file_name) &&
        block_compare(&a->parameters, &b->parameters, sizeof(a->parameters)) == 0){
        result = true;
    }
    return(result);
}

internal Face_ID
face_id_from_description(Application_Links *app, Face_Description *description){
    // next_id_counter is 0 before the font set is made (as in the golden test),
    // so count up to it rather than to next_id_counter - 1, which would wrap.
    Face_ID next_id = api_models(app)->font_set.next_id_counter;
    Face_ID result = 0;
    for (Face_ID id = 1; id < next_id; ++id){
        Face_Description compare = get_face_description(app, id);
        if (face_description_match(&compare, description)){
            result = id;
            break;
        }
    }
    return(result);
}

internal b32
modify_global_face_by_description(Application_Links *app, Face_Description description){
    Face_ID face_id = get_face_id(app, 0);
    return(try_modify_face(app, face_id, &description));
}

internal void
set_buffer_face_by_description(Application_Links *app, Buffer_ID buffer, Face_Description *description){
    Face_ID id = face_id_from_description(app, description);
    if (id == 0){
        id = try_create_new_face(app, description);
    }
    if (id != 0){
        buffer_set_face(app, buffer, id);
    }
}

internal void
set_buffer_face_by_font_load_location(Application_Links *app, Buffer_ID buffer, Font_Load_Location *font){
    Face_Description description = get_buffer_face_description(app, buffer);
    description.font = *font;
    set_buffer_face_by_description(app, buffer, &description);
}
