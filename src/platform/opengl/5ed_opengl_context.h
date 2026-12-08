/*
 * OpenGL context attributes for 5ed.
 *
 * The context is OpenGL 3.3 core, made with EGL (EGL_KHR_create_context, which
 * is part of EGL 1.5). The caller does not free this static list.
 */

#ifndef FIVEED_OPENGL_CONTEXT_H
#define FIVEED_OPENGL_CONTEXT_H

#include <EGL/egl.h>

inline const EGLint *
opengl_context_attrib_list(void){
    static const EGLint attribs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 3,
        EGL_CONTEXT_OPENGL_PROFILE_MASK, EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
        EGL_NONE
    };
    return attribs;
}

#endif
