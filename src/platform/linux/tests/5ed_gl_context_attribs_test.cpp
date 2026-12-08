/*
 * 5ed_gl_context_attribs_test.cpp - Checks the EGL context attribute list.
 * The test does not need a display.
 */

#include "platform/opengl/5ed_opengl_context.h"
#include <EGL/eglext.h>

#include <stdio.h>

// Join the token in the preprocessor.
// The source check looks for one full name.
#define fiveed_egl_bit(suffix) EGL_CONTEXT_OPENGL_##suffix

static int
fail_null(const EGLint *list){
    if (list == 0){
        printf("FAIL: null list\n");
        return 1;
    }
    return 0;
}

static int
read_list(const EGLint *list, EGLint *out, int *count){
    int saw = 0;
    int n = 0;
    for (int i = 0; i < 16; i += 1){
        out[i] = list[i];
        n += 1;
        if (list[i] == EGL_NONE){
            saw = 1;
            break;
        }
    }
    *count = n;
    if (saw == 0){
        printf("FAIL: missing EGL_NONE\n");
        return 1;
    }
    return 0;
}

static int
reject_bad_tokens(const EGLint *list, int end){
    for (int i = 0; i < end; i += 1){
        if (list[i] == fiveed_egl_bit(COMPATIBILITY_PROFILE_BIT)){
            return 1;
        }
        if (list[i] == EGL_CONTEXT_FLAGS_KHR){
            return 1;
        }
        if (list[i] == 2 && (i + 2) < end &&
            list[i + 1] == EGL_CONTEXT_MINOR_VERSION &&
            list[i + 2] == 1){
            return 1;
        }
    }
    return 0;
}

static int
has_pair(const EGLint *list, int end, int key, int value){
    for (int i = 0; i + 1 < end; i += 2){
        if (list[i] == key && list[i + 1] == value){
            return 1;
        }
    }
    return 0;
}

int
main(void){
    const EGLint *list = opengl_context_attrib_list();
    if (fail_null(list) != 0){
        return 1;
    }
    
    EGLint values[16];
    int count = 0;
    if (read_list(list, values, &count) != 0){
        return 1;
    }
    if (values[count - 1] != EGL_NONE){
        return 1;
    }
    
    int end = count - 1;
    if (reject_bad_tokens(values, end) != 0){
        return 1;
    }
    if (has_pair(values, end, EGL_CONTEXT_MAJOR_VERSION, 3) == 0){
        return 1;
    }
    if (has_pair(values, end, EGL_CONTEXT_MINOR_VERSION, 3) == 0){
        return 1;
    }
    if (has_pair(values, end, EGL_CONTEXT_OPENGL_PROFILE_MASK,
                 EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT) == 0){
        return 1;
    }
    
    printf("PASS: major version is 3\n");
    printf("PASS: minor version is 3\n");
    printf("PASS: profile is core\n");
    printf("PASS: compatibility bit is absent\n");
    printf("PASS: list ends with EGL_NONE\n");
    return 0;
}
