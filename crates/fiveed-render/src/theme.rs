//! Theme programs and the optional second pass over the finished frame.
use super::*;

const POST_VERTEX: &str = r#"#version 330 core
out vec2 uv;
void main(){
    uv = vec2(float((gl_VertexID<<1)&2), float(gl_VertexID&2));
    gl_Position = vec4(uv*2.0-1.0,0.0,1.0);
}"#;

fn check_shader_source(fragment: &str) -> Result<(), String> {
    if fragment.contains('\0') {
        return Err("NUL in shader".into());
    }
    Ok(())
}

pub(super) fn link(gl: &gl::Context, vertex: &str, fragment: &str) -> Result<gl::Program, String> {
    check_shader_source(fragment)?;
    // SAFETY: sources live until shader_source copies them. The context
    // remains current for creation, linking and cleanup on all error paths.
    unsafe {
        let program = gl.create_program()?;
        let compile = || {
            for (ty, src) in [(gl::VERTEX_SHADER, vertex), (gl::FRAGMENT_SHADER, fragment)] {
                let shader = gl.create_shader(ty)?;
                gl.shader_source(shader, src);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let msg = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(msg);
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            Ok(program)
        };
        let result = compile();
        if result.is_err() {
            gl.delete_program(program)
        }
        result
    }
}

pub(super) struct Post {
    program: gl::Program,
    // The fullscreen triangle uses gl_VertexID only. Drawing it with the
    // renderer's VAO would leave attributes enabled over a VBO that may hold
    // fewer than three vertices, which is an out of bounds fetch.
    empty: gl::VertexArray,
    target: gl::Framebuffer,
    frame: gl::Texture,
    size: (i32, i32),
    // Uniform locations, queried once at creation instead of every frame.
    frame_loc: Option<gl::UniformLocation>,
    time_loc: Option<gl::UniformLocation>,
    size_loc: Option<gl::UniformLocation>,
}
impl Post {
    fn create(gl: &gl::Context, src: &str) -> Result<Self, String> {
        let program = link(gl, POST_VERTEX, src)?;
        // SAFETY: both resources are allocated in the live renderer's context.
        unsafe {
            let target = gl
                .create_framebuffer()
                .inspect_err(|_| gl.delete_program(program))?;
            let frame = gl.create_texture().inspect_err(|_| {
                gl.delete_framebuffer(target);
                gl.delete_program(program)
            })?;
            let empty = gl.create_vertex_array().inspect_err(|_| {
                gl.delete_texture(frame);
                gl.delete_framebuffer(target);
                gl.delete_program(program)
            })?;
            gl.bind_texture(gl::TEXTURE_2D, Some(frame));
            for (attr, value) in [
                (gl::TEXTURE_MIN_FILTER, gl::LINEAR),
                (gl::TEXTURE_MAG_FILTER, gl::LINEAR),
                (gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE),
                (gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(gl::TEXTURE_2D, attr, value as i32)
            }
            gl.bind_texture(gl::TEXTURE_2D, None);
            let frame_loc = gl.get_uniform_location(program, "frame");
            let time_loc = gl.get_uniform_location(program, "time");
            let size_loc = gl.get_uniform_location(program, "size");
            Ok(Self {
                program,
                empty,
                target,
                frame,
                size: (0, 0),
                frame_loc,
                time_loc,
                size_loc,
            })
        }
    }
    pub(super) fn bind(&mut self, gl: &gl::Context, w: i32, h: i32) -> bool {
        // A zero sized attachment is incomplete. Keep the pass for the next
        // real size instead of dropping it while the window is minimized.
        let (w, h) = (w.max(1), h.max(1));
        // SAFETY: the attachment is allocated without client memory. Only a
        // complete framebuffer can be used to draw the first pass.
        unsafe {
            gl.bind_framebuffer(gl::FRAMEBUFFER, Some(self.target));
            if self.size != (w, h) {
                gl.bind_texture(gl::TEXTURE_2D, Some(self.frame));
                gl.tex_image_2d(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA8 as i32,
                    w,
                    h,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    gl::PixelUnpackData::Slice(None),
                );
                gl.framebuffer_texture_2d(
                    gl::FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D,
                    Some(self.frame),
                    0,
                );
                gl.bind_texture(gl::TEXTURE_2D, None);
                if gl.check_framebuffer_status(gl::FRAMEBUFFER) != gl::FRAMEBUFFER_COMPLETE {
                    gl.bind_framebuffer(gl::FRAMEBUFFER, None);
                    return false;
                }
                self.size = (w, h);
            }
        }
        true
    }
    fn present(&self, gl: &gl::Context, seconds: f32, vao: gl::VertexArray) {
        // SAFETY: the fullscreen triangle uses only gl_VertexID, drawn with a
        // VAO that has no enabled attributes, and a live texture. Detach the
        // framebuffer before sampling that texture.
        unsafe {
            gl.bind_framebuffer(gl::FRAMEBUFFER, None);
            gl.bind_vertex_array(Some(self.empty));
            gl.disable(gl::BLEND);
            gl.use_program(Some(self.program));
            gl.bind_texture(gl::TEXTURE_2D, Some(self.frame));
            gl.uniform_1_i32(self.frame_loc.as_ref(), 0);
            gl.uniform_1_f32(self.time_loc.as_ref(), seconds);
            gl.uniform_2_f32(
                self.size_loc.as_ref(),
                self.size.0 as f32,
                self.size.1 as f32,
            );
            gl.draw_arrays(gl::TRIANGLES, 0, 3);
            gl.bind_texture(gl::TEXTURE_2D, None);
            gl.bind_vertex_array(Some(vao));
            gl.enable(gl::BLEND)
        }
    }
    pub(super) fn destroy(self, gl: &gl::Context) {
        // SAFETY: the post pass exclusively owns all four objects.
        unsafe {
            gl.delete_vertex_array(self.empty);
            gl.delete_framebuffer(self.target);
            gl.delete_texture(self.frame);
            gl.delete_program(self.program)
        }
    }
}

impl Renderer {
    pub fn set_shaders(&mut self, ui: Option<&str>, post: Option<&str>) -> Vec<String> {
        let mut errors = Vec::new();
        if let Some(old) = self.post.take() {
            old.destroy(&self.gl)
        }
        if let Some(old) = self.custom.take() {
            // SAFETY: this program is owned by this renderer.
            unsafe { self.gl.delete_program(old) }
        }
        if let Some(src) = ui {
            match link(&self.gl, VERTEX, src) {
                Ok(p) => self.custom = Some(p),
                Err(e) => errors.push(format!("ui.frag: {e}")),
            }
        }
        if let Some(src) = post {
            match Post::create(&self.gl, src) {
                Ok(p) => self.post = Some(p),
                Err(e) => errors.push(format!("post.frag: {e}")),
            }
        }
        errors
    }
    pub fn finish(&mut self) {
        self.flush();
        if let Some(post) = &self.post {
            post.present(&self.gl, self.seconds, self.vao)
        }
    }
    /// After `finish`, draw over the whole surface (`w` by `h` logical pixels) with the
    /// base program and no origin, outside the theme's second pass. The window's own title
    /// bar uses this. Call `flush` when done.
    pub fn overlay(&mut self, w: i32, h: i32) {
        self.origin = (0, 0);
        self.clip = Rect::new(0, 0, w, h);
        let (pw, ph) = self.surface(w, h);
        // SAFETY: the base program and viewport belong to the active context.
        unsafe {
            self.gl.viewport(0, 0, pw, ph);
            self.gl.use_program(Some(self.program));
            self.gl
                .uniform_2_f32(self.base_uniforms.screen.as_ref(), pw as f32, ph as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::check_shader_source;

    #[test]
    fn shader_sources_with_nul_are_rejected_before_gl_calls() {
        assert!(check_shader_source("#version 330 core\nvoid main() {}").is_ok());
        let err = check_shader_source("bad\0shader").unwrap_err();
        assert!(err.contains("NUL"), "{err}");
    }
}
