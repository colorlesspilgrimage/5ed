// OpenGL renderer.

internal void
gl__bind_texture(Render_Target *t, i32 texid){
    if (t->bound_texture != texid){
        glBindTexture(GL_TEXTURE_2D_ARRAY, texid);
        t->bound_texture = texid;
    }
}

internal void
gl__bind_any_texture(Render_Target *t){
    if (t->bound_texture == 0){
        Assert(t->fallback_texture_id != 0);
        glBindTexture(GL_TEXTURE_2D_ARRAY, t->fallback_texture_id);
        t->bound_texture = t->fallback_texture_id;
    }
}

internal u32
gl__get_texture(Vec3_i32 dim, Texture_Kind /*texture_kind*/){
    u32 tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D_ARRAY, tex);
    glTexImage3D(GL_TEXTURE_2D_ARRAY, 0, GL_R8, dim.x, dim.y, dim.z, 0, GL_RED, GL_UNSIGNED_BYTE, 0);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D_ARRAY, GL_TEXTURE_MAX_LEVEL, 0);
    return(tex);
}

internal b32
gl__fill_texture(Texture_Kind /*texture_kind*/, u32 texture, Vec3_i32 p, Vec3_i32 dim, void *data){
    b32 result = false;
    if (texture != 0){
        glBindTexture(GL_TEXTURE_2D_ARRAY, texture);
    }
    if (dim.x > 0 && dim.y > 0 && dim.z > 0){
        glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        glTexSubImage3D(GL_TEXTURE_2D_ARRAY, 0, p.x, p.y, p.z, dim.x, dim.y, dim.z, GL_RED, GL_UNSIGNED_BYTE, data);
    }
    return(result);
}

// While a shader of the theme is built the driver may report errors (in the debug output of a
// debug build too), and that is not a bug of 5ed.
global b32 gl__building_theme_shader = false;

internal void
gl__error_callback(GLenum /*source*/, GLenum /*type*/, GLuint id, GLenum /*severity*/, GLsizei /*length*/, const char */*message*/, const void */*userParam*/){
    switch (id){
        case 131218:
        {
            // NOTE(allen): performance warning, do nothing.
        }break;
        
        default:
        {
            if (!gl__building_theme_shader){
                InvalidPath;
            }
        }break;
    }
}

#include "platform/opengl/5ed_opengl_shaders.h"

internal void
gl__locate(GL_Program *result){
#define GetAttributeLocation(N) result->N = glGetAttribLocation(result->program, #N);
    AttributeList(GetAttributeLocation)
#undef GetAttributeLocation
#define GetUniformLocation(N) result->N = glGetUniformLocation(result->program, #N);
    UniformList(GetUniformLocation)
#undef GetUniformLocation
}

// The plain program. It is part of 5ed, so a failure is a bug.
internal GL_Program
gl__make_program(const char *header, const char *vertex, const char *fragment){
    if (header == 0){
        header = "";
    }
    const char *vertex_sources[] = { header, vertex };
    const char *fragment_sources[] = { header, fragment };
    char log[KB(4)];
    GL_Program result = {};
    if (!gl_build_program(vertex_sources, ArrayCount(vertex_sources), fragment_sources, ArrayCount(fragment_sources),
                          log, sizeof(log), &result.program)){
#if SHIP_MODE
        os_popup_error("Error", "Shader compilation failed.");
#endif
        InvalidPath;
    }
    gl__locate(&result);
    return(result);
}

// A shader of the theme: its text is a whole fragment shader. On failure the log goes to the
// target, for the theme code to print, and the result has no program.
internal b32
gl__make_theme_program(Render_Shader *shader, const char *const *vertex_sources, i32 vertex_count, GLuint *out_program){
    char *source = (char*)malloc(shader->size + 1);
    memcpy(source, shader->text, shader->size);
    source[shader->size] = 0;
    const char *fragment_sources[] = { source };
    gl__building_theme_shader = true;
    b32 ok = gl_build_program(vertex_sources, vertex_count, fragment_sources, ArrayCount(fragment_sources),
                              shader->log, sizeof(shader->log), out_program);
    gl__building_theme_shader = false;
    free(source);
    return(ok);
}

struct GL_Frame{
    GLuint fbo;
    GLuint texture;
    i32 width;
    i32 height;
};

// The frame buffer that the post pass reads. It has the size of the window.
internal b32
gl__frame_ready(GL_Frame *frame, i32 width, i32 height){
    if (frame->fbo != 0 && frame->width == width && frame->height == height){
        return(true);
    }
    if (frame->fbo == 0){
        glGenFramebuffers(1, &frame->fbo);
        glGenTextures(1, &frame->texture);
    }
    glBindTexture(GL_TEXTURE_2D, frame->texture);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, width, height, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glBindFramebuffer(GL_FRAMEBUFFER, frame->fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, frame->texture, 0);
    b32 complete = (glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE);
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    frame->width = width;
    frame->height = height;
    return(complete);
}

#define GLOffset(S,m) ((void*)(OffsetOfMember(S,m)))

internal void
gl_render(Render_Target *t){
    Font_Set *font_set = (Font_Set*)t->font_set;
    
    local_persist b32 first_opengl_call = true;
    local_persist u32 attribute_buffer = 0;
    local_persist GL_Program stock_program = {};
    local_persist GL_Program gpu_program = {};
    local_persist GL_Post_Program post_program = {};
    local_persist GL_Frame frame = {};
    local_persist u32 ui_seen = 0;
    local_persist u32 post_seen = 0;
    local_persist f32 time_seconds = 0.f;
    
    if (first_opengl_call){
        first_opengl_call = false;
        
#if !SHIP_MODE
        glEnable(GL_DEBUG_OUTPUT);
        glEnable(GL_DEBUG_OUTPUT_SYNCHRONOUS);
        if (glDebugMessageControl){
            glDebugMessageControl(GL_DONT_CARE, GL_DONT_CARE, GL_DEBUG_SEVERITY_NOTIFICATION, 0, 0, false);
            glDebugMessageControl(GL_DONT_CARE, GL_DONT_CARE, GL_DEBUG_SEVERITY_LOW, 0, 0, false);
            glDebugMessageControl(GL_DONT_CARE, GL_DONT_CARE, GL_DEBUG_SEVERITY_MEDIUM, 0, 0, true);
            glDebugMessageControl(GL_DONT_CARE, GL_DONT_CARE, GL_DEBUG_SEVERITY_HIGH, 0, 0, true);
        }
        
        if (glDebugMessageCallback){
            glDebugMessageCallback(gl__error_callback, 0);
        }
#endif
        
        GLuint dummy_vao = 0;
        glGenVertexArrays(1, &dummy_vao);
        glBindVertexArray(dummy_vao);
        
        glGenBuffers(1, &attribute_buffer);
        glBindBuffer(GL_ARRAY_BUFFER, attribute_buffer);
        
        glEnable(GL_SCISSOR_TEST);
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        
        stock_program = gl__make_program(gl__header, gl__vertex, gl__fragment);
        gpu_program = stock_program;
        glUseProgram(gpu_program.program);
        
        {
            t->fallback_texture_id = gl__get_texture(V3i32(2, 2, 1), TextureKind_Mono);
            u8 white_block[] = { 0xFF, 0xFF, 0xFF, 0xFF, };
            gl__fill_texture(TextureKind_Mono, 0, V3i32(0, 0, 0), V3i32(2, 2, 1), white_block);
        }
    }
    
    i32 width = t->width;
    i32 height = t->height;
    
    // The shaders of the theme. A change is compiled here, at the start of the frame. A shader
    // that fails leaves the plain one in use and the log for the theme code to print.
    if (t->ui_shader.generation != ui_seen){
        ui_seen = t->ui_shader.generation;
        if (gpu_program.program != stock_program.program){
            glDeleteProgram(gpu_program.program);
        }
        gpu_program = stock_program;
        t->ui_shader.failed = false;
        t->ui_shader.log[0] = 0;
        if (t->ui_shader.size > 0){
            const char *vertex_sources[] = { gl__header, gl__vertex };
            GL_Program candidate = {};
            if (gl__make_theme_program(&t->ui_shader, vertex_sources, ArrayCount(vertex_sources), &candidate.program)){
                gl__locate(&candidate);
                gpu_program = candidate;
            }
            else{
                t->ui_shader.failed = true;
            }
        }
        t->ui_shader.handled = ui_seen;
        glUseProgram(gpu_program.program);
    }
    if (t->post_shader.generation != post_seen){
        post_seen = t->post_shader.generation;
        if (post_program.program != 0){
            glDeleteProgram(post_program.program);
        }
        post_program = {};
        t->post_shader.failed = false;
        t->post_shader.log[0] = 0;
        if (t->post_shader.size > 0){
            const char *vertex_sources[] = { gl__post_vertex };
            if (gl__make_theme_program(&t->post_shader, vertex_sources, ArrayCount(vertex_sources), &post_program.program)){
                post_program.frame = glGetUniformLocation(post_program.program, "frame");
                post_program.size = glGetUniformLocation(post_program.program, "size");
                post_program.time = glGetUniformLocation(post_program.program, "time");
            }
            else{
                t->post_shader.failed = true;
            }
        }
        t->post_shader.handled = post_seen;
    }
    time_seconds += t->literal_dt;
    
    // With a post shader the frame is drawn into a texture first.
    b32 use_post = (post_program.program != 0);
    if (use_post && !gl__frame_ready(&frame, width, height)){
        use_post = false;
        glDeleteProgram(post_program.program);
        post_program = {};
        t->post_shader.failed = true;
        snprintf(t->post_shader.log, sizeof(t->post_shader.log), "the frame buffer is not complete, the post shader is not used\n");
    }
    glBindFramebuffer(GL_FRAMEBUFFER, use_post?frame.fbo:0);
    
    glViewport(0, 0, width, height);
    glScissor(0, 0, width, height);
    glClearColor(1.f, 0.f, 1.f, 1.f);
    glClear(GL_COLOR_BUFFER_BIT);
    
    glBindTexture(GL_TEXTURE_2D, 0);
    t->bound_texture = 0;
    
    for (Render_Free_Texture *free_texture = t->free_texture_first;
         free_texture != 0;
         free_texture = free_texture->next){
        glDeleteTextures(1, &free_texture->tex_id);
    }
    t->free_texture_first = 0;
    t->free_texture_last = 0;
    
    for (Render_Group *group = t->group_first;
         group != 0;
         group = group->next){
        Rect_i32 box = Ri32(group->clip_box);
        
        Rect_i32 scissor_box = {
            box.x0, height - box.y1, box.x1 - box.x0, box.y1 - box.y0,
        };
        scissor_box.x0 = clamp_bot(0, scissor_box.x0);
        scissor_box.y0 = clamp_bot(0, scissor_box.y0);
        scissor_box.x1 = clamp_bot(0, scissor_box.x1);
        scissor_box.y1 = clamp_bot(0, scissor_box.y1);
        glScissor(scissor_box.x0, scissor_box.y0, scissor_box.x1, scissor_box.y1);
        
        i32 vertex_count = group->vertex_list.vertex_count;
        if (vertex_count > 0){
            Face *face = font_set_face_from_id(font_set, group->face_id);
            if (face != 0){
                gl__bind_texture(t, face->texture);
            }
            else{
                gl__bind_any_texture(t);
            }
            
            glBufferData(GL_ARRAY_BUFFER, vertex_count*sizeof(Render_Vertex), 0, GL_STREAM_DRAW);
            i32 cursor = 0;
            for (Render_Vertex_Array_Node *node = group->vertex_list.first;
                 node != 0;
                 node = node->next){
                i32 size = node->vertex_count*sizeof(*node->vertices);
                glBufferSubData(GL_ARRAY_BUFFER, cursor, size, node->vertices);
                cursor += size;
            }
            
            glEnableVertexAttribArray(gpu_program.vertex_p);
            glEnableVertexAttribArray(gpu_program.vertex_t);
            glEnableVertexAttribArray(gpu_program.vertex_c);
            glEnableVertexAttribArray(gpu_program.vertex_ht);
            
            glVertexAttribPointer(gpu_program.vertex_p, 2, GL_FLOAT, true, sizeof(Render_Vertex),
                                  GLOffset(Render_Vertex, xy));
            glVertexAttribPointer(gpu_program.vertex_t, 3, GL_FLOAT, true, sizeof(Render_Vertex),
                                  GLOffset(Render_Vertex, uvw));
            glVertexAttribIPointer(gpu_program.vertex_c, 1, GL_UNSIGNED_INT, sizeof(Render_Vertex),
                                   GLOffset(Render_Vertex, color));
            glVertexAttribPointer(gpu_program.vertex_ht, 1, GL_FLOAT, true, sizeof(Render_Vertex),
                                  GLOffset(Render_Vertex, half_thickness));
            
            glUniform2f(gpu_program.view_t, width/2.f, height/2.f);
            f32 m[4] = {
                2.f/width, 0.f,
                0.f, -2.f/height,
            };
            glUniformMatrix2fv(gpu_program.view_m, 1, GL_FALSE, m);
            glUniform1i(gpu_program.sampler, 0);
            glUniform1f(gpu_program.time, time_seconds);
            
            glDrawArrays(GL_TRIANGLES, 0, vertex_count);
            glDisableVertexAttribArray(gpu_program.vertex_p);
            glDisableVertexAttribArray(gpu_program.vertex_t);
            glDisableVertexAttribArray(gpu_program.vertex_c);
            glDisableVertexAttribArray(gpu_program.vertex_ht);
        }
    }
    
    if (use_post){
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        glViewport(0, 0, width, height);
        glDisable(GL_SCISSOR_TEST);
        glDisable(GL_BLEND);
        glUseProgram(post_program.program);
        glBindTexture(GL_TEXTURE_2D, frame.texture);
        glUniform1i(post_program.frame, 0);
        glUniform2f(post_program.size, (f32)width, (f32)height);
        glUniform1f(post_program.time, time_seconds);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        glBindTexture(GL_TEXTURE_2D, 0);
        glEnable(GL_SCISSOR_TEST);
        glEnable(GL_BLEND);
        glUseProgram(gpu_program.program);
    }
    
    glFlush();
}
