/*
 * 5ed_shader_test.cpp - Compiles the shaders of 5ed and the shaders in ship_files/shaders
 * with the real driver, in a context with no window (EGL, surfaceless). A shader that is broken
 * on purpose must fail with a message. Without such a context the test is skipped (status 77).
 * Usage: test_shaders <source-root>
 */

#include "platform/opengl/5ed_opengl_context.h"
#include <EGL/eglext.h>
#include <GL/gl.h>

// The loader is written for the executable: it uses these two names of the base layer.
#define internal static
typedef int b32;
#include "platform/opengl/5ed_opengl_defines.h"
#include "platform/opengl/5ed_opengl_load.h"
#include "platform/opengl/5ed_opengl_shaders.h"

#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failed = 0;

#define CHECK_FAIL(...) do{ failed = 1; printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); }while(0)

static void*
get_proc(const char *name){
    return((void*)eglGetProcAddress(name));
}

static char*
read_file(const char *path){
    FILE *file = fopen(path, "rb");
    if (file == 0){
        return(0);
    }
    fseek(file, 0, SEEK_END);
    long size = ftell(file);
    fseek(file, 0, SEEK_SET);
    char *text = (char*)malloc((size_t)size + 1);
    size_t got = fread(text, 1, (size_t)size, file);
    text[got] = 0;
    fclose(file);
    return(text);
}

// The text without blank space and without the lines that start with // or #version.
static char*
code_only(const char *text){
    char *out = (char*)malloc(strlen(text) + 1);
    char *p = out;
    const char *line = text;
    while (*line != 0){
        const char *end = strchr(line, '\n');
        size_t length = (end != 0)?(size_t)(end - line):strlen(line);
        const char *first = line;
        while (first < line + length && (*first == ' ' || *first == '\t')){
            first += 1;
        }
        bool skip = (first + 1 < line + length && first[0] == '/' && first[1] == '/') ||
            (strncmp(first, "#version", 8) == 0);
        if (!skip){
            for (size_t i = 0; i < length; i += 1){
                char c = line[i];
                if (c != ' ' && c != '\t' && c != '\r'){
                    *p++ = c;
                }
            }
        }
        line += length;
        if (*line == '\n'){
            line += 1;
        }
    }
    *p = 0;
    return(out);
}

static bool
build_ui(const char *fragment, char *log, int log_size){
    const char *vertex_sources[] = { gl__header, gl__vertex };
    const char *fragment_sources[] = { fragment };
    GLuint program = 0;
    bool ok = gl_build_program(vertex_sources, 2, fragment_sources, 1, log, log_size, &program);
    if (ok){
        glDeleteProgram(program);
    }
    return(ok);
}

static bool
build_post(const char *fragment, char *log, int log_size){
    const char *vertex_sources[] = { gl__post_vertex };
    const char *fragment_sources[] = { fragment };
    GLuint program = 0;
    bool ok = gl_build_program(vertex_sources, 1, fragment_sources, 1, log, log_size, &program);
    if (ok){
        glDeleteProgram(program);
    }
    return(ok);
}

static bool
make_context(void){
    PFNEGLGETPLATFORMDISPLAYEXTPROC get_platform_display = (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (get_platform_display == 0){
        return(false);
    }
    EGLDisplay display = get_platform_display(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, 0);
    EGLint major = 0;
    EGLint minor = 0;
    if (display == EGL_NO_DISPLAY || !eglInitialize(display, &major, &minor)){
        return(false);
    }
    eglBindAPI(EGL_OPENGL_API);
    const EGLint config_attribs[] = { EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT, EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_NONE };
    EGLConfig config = 0;
    EGLint count = 0;
    if (!eglChooseConfig(display, config_attribs, &config, 1, &count) || count == 0){
        return(false);
    }
    EGLContext context = eglCreateContext(display, config, EGL_NO_CONTEXT, opengl_context_attrib_list());
    if (context == EGL_NO_CONTEXT){
        return(false);
    }
    if (!eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, context)){
        return(false);
    }
    return(linux_gl_load_procs(get_proc));
}

// Builds each .frag file of a folder. In the folder of the plain shaders, ui.frag has to be the plain
// fragment shader too. Returns the number of files, or -1 when the folder cannot be opened.
static int
check_shader_dir(const char *dir_path, bool plain_folder, char *log, size_t log_size){
    DIR *dir = opendir(dir_path);
    if (dir == 0){
        return(-1);
    }
    int count = 0;
    for (struct dirent *entry = readdir(dir); entry != 0; entry = readdir(dir)){
        const char *name = entry->d_name;
        size_t length = strlen(name);
        if (length < 6 || strcmp(name + length - 5, ".frag") != 0){
            continue;
        }
        char path[8192];
        snprintf(path, sizeof(path), "%s/%s", dir_path, name);
        char *text = read_file(path);
        if (text == 0){
            CHECK_FAIL("cannot read %s", path);
            continue;
        }
        bool is_ui = (strncmp(name, "ui", 2) == 0);
        bool ok = is_ui?build_ui(text, log, log_size):build_post(text, log, log_size);
        if (!ok){
            CHECK_FAIL("%s does not build: %s", path, log);
        }
        else{
            printf("PASS: %s builds\n", path);
        }
        count += 1;
        if (plain_folder && strcmp(name, "ui.frag") == 0){
            // The shipped copy is the plain shader, up to comments and blank space.
            char *shipped = code_only(text);
            char *plain = code_only(gl__fragment);
            if (strcmp(shipped, plain) != 0){
                CHECK_FAIL("ship_files/shaders/ui.frag is not the plain fragment shader");
            }
            else{
                printf("PASS: ui.frag is the plain fragment shader\n");
            }
            free(shipped);
            free(plain);
        }
        free(text);
    }
    closedir(dir);
    return(count);
}

int
main(int argc, char **argv){
    if (argc != 2){
        printf("FAIL: usage test_shaders <source-root>\n");
        return 1;
    }
    if (!make_context()){
        printf("SKIP: no OpenGL 3.3 context without a window\n");
        return 77;
    }
    char log[4096];
    
    // The shaders of 5ed itself. The plain fragment shader has no #version line of its own: it
    // takes the header.
    {
        const char *vertex_sources[] = { gl__header, gl__vertex };
        const char *fragment_sources[] = { gl__header, gl__fragment };
        GLuint program = 0;
        if (!gl_build_program(vertex_sources, 2, fragment_sources, 2, log, sizeof(log), &program)){
            CHECK_FAIL("the plain shaders do not build: %s", log);
        }
        else{
            glDeleteProgram(program);
            printf("PASS: the plain shaders build\n");
        }
    }
    
    // A shader that is broken on purpose fails and says why, with a line number.
    {
        const char *broken = "#version 330 core\nout vec4 out_color;\nvoid main(void){\n    out_color = nope;\n}\n";
        if (build_post(broken, log, sizeof(log))){
            CHECK_FAIL("a broken shader built");
        }
        else if (strstr(log, "nope") == 0 || strstr(log, "4") == 0){
            CHECK_FAIL("the message of a broken shader names neither the name nor the line: %s", log);
        }
        else{
            printf("PASS: a broken shader fails with a message\n");
        }
        // A shader with no main function fails to link.
        if (build_ui("#version 330 core\nout vec4 out_color;\n", log, sizeof(log))){
            CHECK_FAIL("a shader with no main function built");
        }
        else{
            printf("PASS: a shader with no main function fails\n");
        }
    }
    
    // The shaders that 5ed ships, and the ones in the folders of the shipped themes.
    char dir_path[4096];
    snprintf(dir_path, sizeof(dir_path), "%s/ship_files/shaders", argv[1]);
    int count = check_shader_dir(dir_path, true, log, sizeof(log));
    if (count < 0){
        CHECK_FAIL("cannot open %s", dir_path);
        return(1);
    }
    if (count < 3){
        CHECK_FAIL("only %d shaders in %s", count, dir_path);
    }
    snprintf(dir_path, sizeof(dir_path), "%s/ship_files/themes", argv[1]);
    DIR *themes = opendir(dir_path);
    if (themes == 0){
        CHECK_FAIL("cannot open %s", dir_path);
        return(1);
    }
    int theme_shaders = 0;
    for (struct dirent *entry = readdir(themes); entry != 0; entry = readdir(themes)){
        if (entry->d_name[0] == '.' || strstr(entry->d_name, ".5ed") != 0){
            continue;
        }
        char sub[8192];
        snprintf(sub, sizeof(sub), "%s/%s", dir_path, entry->d_name);
        int n = check_shader_dir(sub, false, log, sizeof(log));
        if (n > 0){
            theme_shaders += n;
        }
    }
    closedir(themes);
    if (theme_shaders < 1){
        CHECK_FAIL("no shaders in the theme folders of %s", dir_path);
    }
    linux_gl_clear_procs();
    return(failed);
}
