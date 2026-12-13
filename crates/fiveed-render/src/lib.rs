//! Batched solid rectangles and FreeType glyphs using one grayscale atlas.
mod theme;
use freetype::{Face, Library, face::LoadFlag};
use glow::{self as gl, HasContext};
use std::{collections::HashMap, path::Path};

const SIZE: i32 = 2048;
const VERTEX: &str = r#"#version 330 core
layout(location=0) in vec2 pos;
layout(location=1) in vec2 tex;
layout(location=2) in vec4 color;
layout(location=3) in vec4 extent;
uniform vec2 screen;
smooth out vec4 fragment_color;
smooth out vec3 uvw;
smooth out vec2 xy;
smooth out vec2 adjusted_half_dim;
smooth out float half_thickness;
void main(){
    gl_Position=vec4(pos/screen*vec2(2,-2)+vec2(-1,1),0,1);
    fragment_color=color;
    uvw=vec3(tex,extent.z);
    xy=pos;
    // As the C++ renderer: edge pixels are fully covered, not half.
    adjusted_half_dim=extent.xy-vec2(extent.z)+vec2(0.5);
    half_thickness=extent.w;
}"#;
const FRAGMENT: &str = include_str!("../../../ship_files/shaders/ui.frag");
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
    /// The overlap of both rectangles, empty when they do not meet.
    pub fn intersect(self, o: Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let w = (self.x + self.w).min(o.x + o.w) - x;
        let h = (self.y + self.h).min(o.y + o.h) - y;
        Rect::new(x, y, w.max(0), h.max(0))
    }
}

pub struct Renderer {
    gl: gl::Context,
    fonts: [Face; 2],
    program: gl::Program,
    custom: Option<gl::Program>,
    post: Option<theme::Post>,
    seconds: f32,
    last: std::time::Instant,
    vao: gl::VertexArray,
    vbo: gl::Buffer,
    atlas: gl::Texture,
    glyphs: HashMap<(usize, u32, char), Glyph>,
    code_size: u32,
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
            let program = theme::link(&gl, VERTEX, FRAGMENT)?;
            gl.use_program(Some(program));
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(gl::ARRAY_BUFFER, Some(vbo));
            for (index, count, offset) in [(0, 2, 0), (1, 2, 8), (2, 4, 16), (3, 4, 32)] {
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(index, count, gl::FLOAT, false, 48, offset);
            }
            let atlas = gl.create_texture()?;
            gl.bind_texture(gl::TEXTURE_2D_ARRAY, Some(atlas));
            for attr in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(gl::TEXTURE_2D_ARRAY, attr, gl::NEAREST as i32)
            }
            gl.pixel_store_i32(gl::UNPACK_ALIGNMENT, 1);
            gl.tex_image_3d(
                gl::TEXTURE_2D_ARRAY,
                0,
                gl::R8 as i32,
                SIZE,
                SIZE,
                1,
                0,
                gl::RED,
                gl::UNSIGNED_BYTE,
                gl::PixelUnpackData::Slice(None),
            );
            gl.enable(gl::BLEND);
            gl.blend_func(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            Ok(Self {
                gl,
                fonts,
                program,
                custom: None,
                post: None,
                seconds: 0.,
                last: std::time::Instant::now(),
                vao,
                vbo,
                atlas,
                glyphs: HashMap::new(),
                code_size: code.1.clamp(6, 128),
                pen: [1, 0, 1],
                vertices: vec![],
                cell,
                height,
                clip: Rect::new(0, 0, 0, 0),
            })
        }
    }
    pub fn begin(&mut self, w: i32, h: i32, background: u32) {
        if let Some(post) = &mut self.post
            && !post.bind(&self.gl, w, h)
        {
            self.post.take().unwrap().destroy(&self.gl)
        }
        let now = std::time::Instant::now();
        self.seconds += (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        let program = self.custom.unwrap_or(self.program);
        self.clip = Rect::new(0, 0, w, h);
        // SAFETY: program and viewport belong to the active context.
        unsafe {
            self.gl.viewport(0, 0, w, h);
            self.gl.use_program(Some(program));
            let uniform = |name| self.gl.get_uniform_location(program, name);
            self.gl
                .uniform_1_f32(uniform("time").as_ref(), self.seconds);
            let [_, r, g, b] = background.to_be_bytes().map(|v| v as f32 / 255.);
            self.gl
                .uniform_3_f32(uniform("background_color").as_ref(), r, g, b);
            let screen = uniform("screen");
            self.gl.uniform_2_f32(screen.as_ref(), w as f32, h as f32);
            self.gl.clear(gl::COLOR_BUFFER_BIT);
        }
    }
    pub fn current_size(&self) -> u32 {
        self.code_size
    }
    pub fn code_size(&mut self, size: u32) -> Result<(), String> {
        let size = size.clamp(6, 128);
        if self.code_size == size {
            return Ok(());
        }
        let font = &self.fonts[0];
        font.set_pixel_sizes(0, size).map_err(|e| e.to_string())?;
        if let Err(e) = font.load_char('M' as usize, LoadFlag::DEFAULT) {
            let _ = font.set_pixel_sizes(0, self.code_size);
            return Err(e.to_string());
        }
        self.cell = (font.glyph().advance().x as i32 / 64).max(1);
        self.height =
            (font.size_metrics().ok_or("missing font metrics")?.height as i32 / 64).max(1);
        self.code_size = size;
        Ok(())
    }
    fn glyph(&mut self, index: usize, c: char) -> Option<Glyph> {
        let key = (index, if index == 0 { self.code_size } else { 0 }, c);
        if let Some(g) = self.glyphs.get(&key) {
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
                self.gl.tex_sub_image_3d(
                    gl::TEXTURE_2D_ARRAY,
                    0,
                    x,
                    y,
                    0,
                    w,
                    h,
                    1,
                    gl::RED,
                    gl::UNSIGNED_BYTE,
                    gl::PixelUnpackData::Slice(Some(bitmap.buffer())),
                )
            }
        }
        self.pen = [x + w + 1, y, row.max(h + 1)];
        self.glyphs.insert(key, glyph);
        Some(glyph)
    }
    fn quad(&mut self, r: Rect, uv: Option<[i32; 2]>, color: u32, radius: f32) {
        let fill = if uv.is_some() {
            0.
        } else {
            r.w.max(r.h) as f32 * 0.5
        };
        self.band(r, uv, color, radius, fill)
    }
    /// Push one quad. `half` is half the width of the band inside the edge: 0 samples the atlas,
    /// half the larger side fills the rectangle and anything between draws an outline.
    fn band(&mut self, r: Rect, uv: Option<[i32; 2]>, color: u32, radius: f32, half: f32) {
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
            let (u, v, dx, dy) = if let Some([u, v]) = uv {
                (
                    (x - r.x + u) as f32 / SIZE as f32,
                    (y - r.y + v) as f32 / SIZE as f32,
                    0.,
                    0.,
                )
            } else {
                let dx = r.w as f32 * 0.5;
                let dy = r.h as f32 * 0.5;
                (r.x as f32 + dx, r.y as f32 + dy, dx, dy)
            };
            self.vertices
                .extend_from_slice(&[x as f32, y as f32, u, v, red, g, b, a, dx, dy, radius, half]);
        }
    }
    pub fn rect(&mut self, r: Rect, color: u32) {
        self.quad(r, None, color, 0.)
    }
    pub fn rounded(&mut self, r: Rect, color: u32, radius: i32) {
        self.quad(r, None, color, radius.min(r.w.min(r.h) / 2).max(0) as f32)
    }
    /// A `thickness` pixel band along the inside of `r`, at least one pixel wide.
    pub fn outline(&mut self, r: Rect, color: u32, radius: i32, thickness: i32) {
        let radius = radius.min(r.w.min(r.h) / 2).max(0) as f32;
        self.band(r, None, color, radius, thickness.max(1) as f32 * 0.5)
    }
    /// Width of `text` in pixels, matching the advance `text` returns.
    pub fn measure(&mut self, text: &str, ui: bool) -> i32 {
        if !ui {
            return text.chars().count() as i32 * self.cell;
        }
        text.chars()
            .filter_map(|c| self.glyph(1, c))
            .map(|g| g.advance)
            .sum()
    }
    /// Line height of the interface font.
    pub fn ui_height(&self) -> i32 {
        self.fonts[1]
            .size_metrics()
            .map_or(self.height, |m| (m.height as i32 / 64).max(1))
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
                    0.,
                );
                x += if ui { g.advance } else { self.cell };
            }
        }
        x
    }
    pub fn flush(&mut self) {
        // SAFETY: one vertex per 11 floats, no indices or client memory retained.
        unsafe {
            self.gl.buffer_data_u8_slice(
                gl::ARRAY_BUFFER,
                bytemuck::cast_slice(&self.vertices),
                gl::STREAM_DRAW,
            );
            self.gl
                .draw_arrays(gl::TRIANGLES, 0, (self.vertices.len() / 12) as i32);
        }
        self.vertices.clear();
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: the app drops its renderer before dropping the display.
        unsafe {
            if let Some(p) = self.post.take() {
                p.destroy(&self.gl)
            }
            if let Some(p) = self.custom.take() {
                self.gl.delete_program(p)
            }
            self.gl.delete_texture(self.atlas);
            self.gl.delete_buffer(self.vbo);
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}
