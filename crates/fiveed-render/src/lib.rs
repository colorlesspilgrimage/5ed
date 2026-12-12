//! Batched solid rectangles and FreeType glyphs using one grayscale atlas.
use freetype::{Face, Library, face::LoadFlag};
use glow::{self as gl, HasContext};
use std::{collections::HashMap, path::Path};

const SIZE: i32 = 2048;
const VERTEX: &str = r#"#version 330 core
layout(location=0) in vec2 pos;
layout(location=1) in vec2 uv;
layout(location=2) in vec4 color;
uniform vec2 screen;
out vec4 tint;
out vec2 coord;
void main(){
    gl_Position=vec4(pos/screen*vec2(2,-2)+vec2(-1,1),0,1);
    tint=color;
    coord=uv;
}"#;
const FRAGMENT: &str = r#"#version 330 core
in vec4 tint;
in vec2 coord;
uniform sampler2D atlas;
out vec4 result;
void main(){
    result=vec4(tint.rgb,tint.a*texture(atlas,coord).r);
}"#;

#[derive(Clone, Copy)]
struct Glyph {
    uv: [i32; 2],
    bearing: [i32; 2],
    size: [i32; 2],
    advance: i32,
}
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}

pub struct Renderer {
    gl: gl::Context,
    fonts: [Face; 2],
    program: gl::Program,
    vao: gl::VertexArray,
    vbo: gl::Buffer,
    atlas: gl::Texture,
    glyphs: HashMap<(usize, char), Glyph>,
    pen: [i32; 3],
    vertices: Vec<f32>,
    pub cell: i32,
    pub height: i32,
    pub clip: Rect,
}

impl Renderer {
    pub fn new(gl: gl::Context, code: (&Path, u32), ui: (&Path, u32)) -> Result<Self, String> {
        let library = Library::init().map_err(|e| e.to_string())?;
        let face = |(path, size): (&Path, u32)| -> Result<Face, String> {
            let face = library
                .new_face(path, 0)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            face.set_pixel_sizes(0, size.clamp(6, 128))
                .map_err(|e| e.to_string())?;
            Ok(face)
        };
        let fonts = [face(code)?, face(ui)?];
        fonts[0]
            .load_char('M' as usize, LoadFlag::DEFAULT)
            .map_err(|e| e.to_string())?;
        let cell = (fonts[0].glyph().advance().x as i32 / 64).max(1);
        let height = (fonts[0]
            .size_metrics()
            .ok_or("missing font metrics")?
            .height as i32
            / 64)
            .max(1);
        // SAFETY: the caller keeps the Wayland GL context current for this renderer.
        // Vertex attributes refer to interleaved f32 values in our bound VBO.
        unsafe {
            let program = gl.create_program()?;
            for (ty, src) in [(gl::VERTEX_SHADER, VERTEX), (gl::FRAGMENT_SHADER, FRAGMENT)] {
                let shader = gl.create_shader(ty)?;
                gl.shader_source(shader, src);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            gl.use_program(Some(program));
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(gl::ARRAY_BUFFER, Some(vbo));
            for (index, count, offset) in [(0, 2, 0), (1, 2, 8), (2, 4, 16)] {
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(index, count, gl::FLOAT, false, 32, offset);
            }
            let atlas = gl.create_texture()?;
            gl.bind_texture(gl::TEXTURE_2D, Some(atlas));
            for attr in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(gl::TEXTURE_2D, attr, gl::NEAREST as i32)
            }
            gl.pixel_store_i32(gl::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                gl::TEXTURE_2D,
                0,
                gl::R8 as i32,
                SIZE,
                SIZE,
                0,
                gl::RED,
                gl::UNSIGNED_BYTE,
                gl::PixelUnpackData::Slice(None),
            );
            gl.tex_sub_image_2d(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                1,
                1,
                gl::RED,
                gl::UNSIGNED_BYTE,
                gl::PixelUnpackData::Slice(Some(&[255])),
            );
            gl.enable(gl::BLEND);
            gl.blend_func(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            Ok(Self {
                gl,
                fonts,
                program,
                vao,
                vbo,
                atlas,
                glyphs: HashMap::new(),
                pen: [1, 0, 1],
                vertices: vec![],
                cell,
                height,
                clip: Rect::new(0, 0, 0, 0),
            })
        }
    }
    pub fn begin(&mut self, w: i32, h: i32) {
        self.clip = Rect::new(0, 0, w, h);
        // SAFETY: program and viewport belong to the active context.
        unsafe {
            self.gl.viewport(0, 0, w, h);
            let screen = self.gl.get_uniform_location(self.program, "screen");
            self.gl.uniform_2_f32(screen.as_ref(), w as f32, h as f32);
            self.gl.clear(gl::COLOR_BUFFER_BIT);
        }
    }
    fn glyph(&mut self, index: usize, c: char) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&(index, c)) {
            return Some(*g);
        }
        let font = &self.fonts[index];
        font.load_char(c as usize, LoadFlag::RENDER | LoadFlag::NO_HINTING)
            .ok()?;
        let slot = font.glyph();
        let bitmap = slot.bitmap();
        let (w, h) = (bitmap.width(), bitmap.rows());
        if w >= SIZE || h >= SIZE || w < 0 || h < 0 || bitmap.pitch() != w {
            return None;
        }
        let [mut x, mut y, mut row] = self.pen;
        if x + w >= SIZE {
            x = 0;
            y += row;
            row = 0
        }
        if y + h >= SIZE {
            self.flush();
            self.glyphs.clear();
            self.pen = [1, 0, 1];
            return self.glyph(index, c);
        }
        let glyph = Glyph {
            uv: [x, y],
            bearing: [slot.bitmap_left(), slot.bitmap_top()],
            size: [w, h],
            advance: ((slot.advance().x + 32) / 64) as i32,
        };
        if w * h > 0 {
            // SAFETY: one byte per pixel, pitch equals width, and the rectangle
            // fits within the allocated atlas. GL copies before returning.
            unsafe {
                self.gl.tex_sub_image_2d(
                    gl::TEXTURE_2D,
                    0,
                    x,
                    y,
                    w,
                    h,
                    gl::RED,
                    gl::UNSIGNED_BYTE,
                    gl::PixelUnpackData::Slice(Some(bitmap.buffer())),
                )
            }
        }
        self.pen = [x + w + 1, y, row.max(h + 1)];
        self.glyphs.insert((index, c), glyph);
        Some(glyph)
    }
    fn quad(&mut self, r: Rect, uv: Option<[i32; 2]>, color: u32) {
        let left = r.x.max(self.clip.x);
        let top = r.y.max(self.clip.y);
        let right = (r.x + r.w).min(self.clip.x + self.clip.w);
        let bottom = (r.y + r.h).min(self.clip.y + self.clip.h);
        if left >= right || top >= bottom {
            return;
        }
        let [a, red, g, b] = color.to_be_bytes().map(|v| v as f32 / 255.);
        for (x, y) in [
            (left, top),
            (right, top),
            (left, bottom),
            (left, bottom),
            (right, top),
            (right, bottom),
        ] {
            let (u, v) = uv.map_or((0.5, 0.5), |[u, v]| {
                ((x - r.x + u) as f32, (y - r.y + v) as f32)
            });
            self.vertices.extend_from_slice(&[
                x as f32,
                y as f32,
                u / SIZE as f32,
                v / SIZE as f32,
                red,
                g,
                b,
                a,
            ]);
        }
    }
    pub fn rect(&mut self, r: Rect, color: u32) {
        self.quad(r, None, color)
    }
    pub fn text(&mut self, mut x: i32, y: i32, text: &str, color: u32, ui: bool) -> i32 {
        let index = usize::from(ui);
        let baseline = y + self.fonts[index].size_metrics().unwrap().ascender as i32 / 64;
        for c in text.chars() {
            if x >= self.clip.x + self.clip.w {
                break;
            }
            if let Some(g) = self.glyph(index, c) {
                self.quad(
                    Rect::new(
                        x + g.bearing[0],
                        baseline - g.bearing[1],
                        g.size[0],
                        g.size[1],
                    ),
                    Some(g.uv),
                    color,
                );
                x += if ui { g.advance } else { self.cell };
            }
        }
        x
    }
    pub fn flush(&mut self) {
        // SAFETY: one vertex per 8 floats, no indices or client memory retained.
        unsafe {
            self.gl.buffer_data_u8_slice(
                gl::ARRAY_BUFFER,
                bytemuck::cast_slice(&self.vertices),
                gl::STREAM_DRAW,
            );
            self.gl
                .draw_arrays(gl::TRIANGLES, 0, (self.vertices.len() / 8) as i32);
        }
        self.vertices.clear();
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: the app drops its renderer before dropping the display.
        unsafe {
            self.gl.delete_texture(self.atlas);
            self.gl.delete_buffer(self.vbo);
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}
