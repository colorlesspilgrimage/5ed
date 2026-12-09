/*
 * The shaders of 5ed and the code that builds a program from sources.
 *
 * The renderer (5ed_opengl_render.cpp) and the shader check (tests/5ed_shader_test.cpp) include
 * this file, so both build programs the same way. Include it after GL/gl.h and after
 * platform/opengl/5ed_opengl_load.h. It needs nothing from the base layer.
 *
 * A theme can replace the fragment shader of the pass that draws rectangles and text (ui) and
 * can add a pass over the finished frame (post). A theme shader is a whole GLSL 3.30 core source
 * with its own #version line, so the line numbers of the driver's messages are the lines of the
 * file. docs/themes.md lists what a shader gets.
 */

#ifndef FIVEED_OPENGL_SHADERS_H
#define FIVEED_OPENGL_SHADERS_H

static const char *gl__header = R"foo(#version 330 core
        )foo";

static const char *gl__vertex = R"foo(
        uniform vec2 view_t;
        uniform mat2x2 view_m;
        in vec2 vertex_p;
        in vec3 vertex_t;
        in uint vertex_c;
        in float vertex_ht;
        smooth out vec4 fragment_color;
        smooth out vec3 uvw;
        smooth out vec2 xy;
        smooth out vec2 adjusted_half_dim;
        smooth out float half_thickness;
        void main(void)
        {
        gl_Position = vec4(view_m*(vertex_p - view_t), 0.0, 1.0);
         fragment_color.b = (float((vertex_c     )&0xFFu))/255.0;
        fragment_color.g = (float((vertex_c>> 8u)&0xFFu))/255.0;
        fragment_color.r = (float((vertex_c>>16u)&0xFFu))/255.0;
        fragment_color.a = (float((vertex_c>>24u)&0xFFu))/255.0;
        uvw = vertex_t;
        vec2 center = vertex_t.xy;
        vec2 half_dim = abs(vertex_p - center);
        adjusted_half_dim = half_dim - vertex_t.zz + vec2(0.5, 0.5);
        half_thickness = vertex_ht;
        xy = vertex_p;
        }
        )foo";

static const char *gl__fragment = R"foo(
        smooth in vec4 fragment_color;
        smooth in vec3 uvw;
        smooth in vec2 xy;
        smooth in vec2 adjusted_half_dim;
        smooth in float half_thickness;
        uniform sampler2DArray sampler;
        out vec4 out_color;
        
        float rectangle_sd(vec2 p, vec2 b){
        vec2 d = abs(p) - b;
        return(length(max(d, vec2(0.0, 0.0))) + min(max(d.x, d.y), 0.0));
        }
        
        void main(void)
        {
        float has_thickness = (step(0.49, half_thickness));
        float does_not_have_thickness = 1.0 - has_thickness;
        
        float sample_value = texture(sampler, uvw).r;
        sample_value *= does_not_have_thickness;
        
        vec2 center = uvw.xy;
        float roundness = uvw.z;
        float sd = rectangle_sd(xy - center, adjusted_half_dim);
        sd = sd - roundness;
        sd = abs(sd + half_thickness) - half_thickness;
        float shape_value = 1.0 - smoothstep(-1.0, 0.0, sd);
        shape_value *= has_thickness;
        
        out_color = vec4(fragment_color.xyz, fragment_color.a*(sample_value + shape_value));
        }
        )foo";

// The vertex shader of the pass over the finished frame: one triangle that covers the window.
// uv is 0,0 at the bottom left and 1,1 at the top right.
static const char *gl__post_vertex = R"foo(#version 330 core
        out vec2 uv;
        void main(void)
        {
        vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
        uv = p;
        gl_Position = vec4(p*2.0 - 1.0, 0.0, 1.0);
        }
        )foo";

#define AttributeList(X) \
X(vertex_p) \
X(vertex_t) \
X(vertex_c) \
X(vertex_ht)

#define UniformList(X) \
X(view_t) \
X(view_m) \
X(sampler) \
X(time)

struct GL_Program{
    GLuint program;
#define GetAttributeLocation(N) GLint N;
    AttributeList(GetAttributeLocation)
#undef GetAttributeLocation
#define GetUniformLocation(N) GLint N;
    UniformList(GetUniformLocation)
#undef GetUniformLocation
};

// The uniforms of a post shader.
struct GL_Post_Program{
    GLuint program;
    GLint frame;
    GLint size;
    GLint time;
};

// Compiles and links the sources. On success it returns true and the program. On failure it
// returns false, the log of the driver is in log (at most log_size bytes, with a final 0) and
// nothing is left allocated.
static bool
gl_build_program(const char *const *vertex_sources, int vertex_count,
                 const char *const *fragment_sources, int fragment_count,
                 char *log, int log_size, GLuint *out_program){
    if (log_size > 0){
        log[0] = 0;
    }
    GLuint vertex_shader = glCreateShader(GL_VERTEX_SHADER);
    glShaderSource(vertex_shader, vertex_count, vertex_sources, 0);
    glCompileShader(vertex_shader);
    
    GLuint fragment_shader = glCreateShader(GL_FRAGMENT_SHADER);
    glShaderSource(fragment_shader, fragment_count, fragment_sources, 0);
    glCompileShader(fragment_shader);
    
    GLuint program = glCreateProgram();
    glAttachShader(program, vertex_shader);
    glAttachShader(program, fragment_shader);
    glLinkProgram(program);
    
    GLint success = 0;
    glGetProgramiv(program, GL_LINK_STATUS, &success);
    if (!success && log_size > 0){
        // The messages of the three steps, one after the other.
        GLsizei used = 0;
        GLsizei got = 0;
        glGetShaderInfoLog(vertex_shader, log_size - 1, &got, log);
        used += got;
        if (used < log_size - 1){
            glGetShaderInfoLog(fragment_shader, log_size - 1 - used, &got, log + used);
            used += got;
        }
        if (used < log_size - 1){
            glGetProgramInfoLog(program, log_size - 1 - used, &got, log + used);
            used += got;
        }
        log[used] = 0;
    }
    glDetachShader(program, vertex_shader);
    glDetachShader(program, fragment_shader);
    glDeleteShader(vertex_shader);
    glDeleteShader(fragment_shader);
    if (!success){
        glDeleteProgram(program);
        return(false);
    }
    *out_program = program;
    return(true);
}

#endif
