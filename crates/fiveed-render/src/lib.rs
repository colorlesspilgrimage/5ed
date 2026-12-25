//! Batched solid rectangles and FreeType glyphs using one grayscale atlas.
#![deny(clippy::undocumented_unsafe_blocks)]
mod theme;
use freetype::{Face, Library, face::LoadFlag};
use glow::{self as gl, HasContext};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

const SIZE: i32 = 2048;
/// Largest surface the renderer will allocate a post-pass target for.
const MAX_SURFACE: i32 = 16384;
/// Bounds check for one FreeType bitmap before copying it into the atlas.
fn glyph_fits(w: i32, h: i32, pitch: i32, gray: bool, len: usize) -> bool {
    if w < 0 || h < 0 || w >= SIZE || h >= SIZE || pitch != w {
        return false;
    }
    if w > 0 && h > 0 && (!gray || len < (w as usize) * (h as usize)) {
        return false;
    }
    true
}
/// Where a `w` x `h` glyph goes on the atlas, and the pen for the next glyph.
/// `pen` is [x, y, row height so far]. Returns `None` when the glyph does not
/// fit on the current atlas: the caller flushes and clears the atlas, then
/// retries once, and a second `None` means the glyph can never fit.
fn place_glyph(pen: [i32; 3], w: i32, h: i32) -> Option<([i32; 2], [i32; 3])> {
    let [mut x, mut y, mut row] = pen;
    if x + w >= SIZE {
        x = 0;
        y += row;
        row = 0;
    }
    if y + h >= SIZE {
        return None;
    }
    Some(([x, y], [x + w + 1, y, row.max(h + 1)]))
}
fn clamp_surface(w: i32, h: i32) -> (i32, i32) {
    (w.clamp(0, MAX_SURFACE), h.clamp(0, MAX_SURFACE))
}
fn clamp_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.25, 8.)
    } else {
        1.
    }
}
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
struct Font {
    face: Face,
    /// Size in logical pixels.
    size: u32,
    /// Line height and the width of an M in logical pixels.
    height: i32,
    cell: i32,
    /// Ascender in physical pixels at the current scale.
    ascender: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

struct Uniforms {
    screen: Option<gl::UniformLocation>,
    time: Option<gl::UniformLocation>,
    background: Option<gl::UniformLocation>,
}
impl Uniforms {
    fn new(gl: &gl::Context, program: gl::Program) -> Self {
        // SAFETY: `program` belongs to the live context and is only queried,
        // never modified.
        unsafe {
            Self {
                screen: gl.get_uniform_location(program, "screen"),
                time: gl.get_uniform_location(program, "time"),
                background: gl.get_uniform_location(program, "background_color"),
            }
        }
    }
}

/// The GL delete calls used by [`GlGuard`]. Implemented for the real context
/// and, in tests, for a recorder so partial creation cleanup can be asserted
/// without a live GL context.
trait GlDelete {
    type Program;
    type VertexArray;
    type Buffer;
    type Texture;
    fn remove_program(&self, program: Self::Program);
    fn remove_vertex_array(&self, vao: Self::VertexArray);
    fn remove_buffer(&self, buffer: Self::Buffer);
    fn remove_texture(&self, texture: Self::Texture);
}
impl GlDelete for gl::Context {
    type Program = gl::Program;
    type VertexArray = gl::VertexArray;
    type Buffer = gl::Buffer;
    type Texture = gl::Texture;
    fn remove_program(&self, program: Self::Program) {
        // SAFETY: the guard only owns objects created in this live context,
        // which the caller keeps current until drop finishes.
        unsafe { HasContext::delete_program(self, program) }
    }
    fn remove_vertex_array(&self, vao: Self::VertexArray) {
        // SAFETY: as above; the guard owns this VertexArray.
        unsafe { HasContext::delete_vertex_array(self, vao) }
    }
    fn remove_buffer(&self, buffer: Self::Buffer) {
        // SAFETY: as above; the guard owns this Buffer.
        unsafe { HasContext::delete_buffer(self, buffer) }
    }
    fn remove_texture(&self, texture: Self::Texture) {
        // SAFETY: as above; the guard owns this Texture.
        unsafe { HasContext::delete_texture(self, texture) }
    }
}

type GlSet<G> = (
    <G as GlDelete>::Program,
    <G as GlDelete>::VertexArray,
    <G as GlDelete>::Buffer,
    <G as GlDelete>::Texture,
);

/// Owns the GL objects created during `Renderer::new` until all creation
/// succeeds. Dropping it after a failed creation deletes everything already
/// created, in reverse creation order.
struct GlGuard<'a, G: GlDelete> {
    gl: &'a G,
    program: Option<G::Program>,
    vao: Option<G::VertexArray>,
    vbo: Option<G::Buffer>,
    atlas: Option<G::Texture>,
}
impl<'a, G: GlDelete> GlGuard<'a, G> {
    fn new(gl: &'a G) -> Self {
        Self {
            gl,
            program: None,
            vao: None,
            vbo: None,
            atlas: None,
        }
    }
    fn disarm(mut self) -> Result<GlSet<G>, String> {
        if self.program.is_none()
            || self.vao.is_none()
            || self.vbo.is_none()
            || self.atlas.is_none()
        {
            return Err("incomplete GL setup".into());
        }
        match (
            self.program.take(),
            self.vao.take(),
            self.vbo.take(),
            self.atlas.take(),
        ) {
            (Some(program), Some(vao), Some(vbo), Some(atlas)) => Ok((program, vao, vbo, atlas)),
            _ => Err("incomplete GL setup".into()),
        }
    }
}
impl<G: GlDelete> Drop for GlGuard<'_, G> {
    fn drop(&mut self) {
        if let Some(atlas) = self.atlas.take() {
            self.gl.remove_texture(atlas);
        }
        if let Some(vbo) = self.vbo.take() {
            self.gl.remove_buffer(vbo);
        }
        if let Some(vao) = self.vao.take() {
            self.gl.remove_vertex_array(vao);
        }
        if let Some(program) = self.program.take() {
            self.gl.remove_program(program);
        }
    }
}

pub struct Renderer {
    gl: gl::Context,
    /// Code, interface, then any extra faces.
    fonts: Vec<Font>,
    /// Physical pixels per logical pixel. The UI lays out in logical pixels.
    scale: f32,
    /// Logical offset added to every rectangle and text position.
    origin: (i32, i32),
    /// Physical size of the surface, if the application set one.
    target: (i32, i32),
    program: gl::Program,
    base_uniforms: Uniforms,
    custom: Option<gl::Program>,
    custom_uniforms: Option<Uniforms>,
    post: Option<theme::Post>,
    seconds: f32,
    last: std::time::Instant,
    vao: gl::VertexArray,
    vbo: gl::Buffer,
    atlas: gl::Texture,
    glyphs: HashMap<(usize, u32, char), Glyph>,
    /// Characters that have no glyph, so each is looked up in FreeType once.
    misses: HashSet<(usize, u32, char)>,
    ascii: Vec<[Option<Glyph>; 128]>,
    clip_edges: Option<(Rect, [i32; 4])>,
    pen: [i32; 3],
    vertices: Vec<f32>,
    pub cell: i32,
    pub height: i32,
    pub clip: Rect,
}

impl Renderer {
    pub fn new(gl: gl::Context, code: (&Path, u32), ui: (&Path, u32)) -> Result<Self, String> {
        let library = Library::init().map_err(|e| e.to_string())?;
        let face = |(path, size): (&Path, u32)| -> Result<Font, String> {
            let face = library
                .new_face(path, 0)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Font::new(face, size.clamp(6, 128), 1.)
        };
        let fonts = vec![face(code)?, face(ui)?];
        let face_count = fonts.len();
        let (cell, height) = fonts[0].code_metrics()?;
        let mut guard = GlGuard::new(&gl);
        // SAFETY: the caller keeps the Wayland GL context current for this renderer.
        // Vertex attributes refer to interleaved f32 values in our bound VBO.
        // `guard` owns every object as soon as it is created, so an early `?`
        // deletes the partial set before returning the error.
        let base_uniforms = unsafe {
            let program = theme::link(&gl, VERTEX, FRAGMENT)?;
            guard.program = Some(program);
            let base_uniforms = Uniforms::new(&gl, program);
            gl.use_program(Some(program));
            let vao = gl.create_vertex_array()?;
            guard.vao = Some(vao);
            let vbo = gl.create_buffer()?;
            guard.vbo = Some(vbo);
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(gl::ARRAY_BUFFER, Some(vbo));
            for (index, count, offset) in [(0, 2, 0), (1, 2, 8), (2, 4, 16), (3, 4, 32)] {
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(index, count, gl::FLOAT, false, 48, offset);
            }
            let atlas = gl.create_texture()?;
            guard.atlas = Some(atlas);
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
            base_uniforms
        };
        let (program, vao, vbo, atlas) = guard.disarm()?;
        Ok(Self {
            gl,
            fonts,
            scale: 1.,
            origin: (0, 0),
            target: (0, 0),
            program,
            base_uniforms,
            custom: None,
            custom_uniforms: None,
            post: None,
            seconds: 0.,
            last: std::time::Instant::now(),
            vao,
            vbo,
            atlas,
            glyphs: HashMap::new(),
            misses: HashSet::new(),
            ascii: (0..face_count)
                .map(|_| std::array::from_fn(|_| None))
                .collect(),
            clip_edges: None,
            pen: [1, 0, 1],
            vertices: vec![],
            cell,
            height,
            clip: Rect::new(0, 0, 0, 0),
        })
    }
    /// Start a frame. `w` and `h` are the logical size of the area the UI draws in.
    pub fn begin(&mut self, w: i32, h: i32, background: u32) {
        let (pw, ph) = self.surface(w, h);
        if let Some(mut post) = self.post.take() {
            if post.bind(&self.gl, pw, ph) {
                self.post = Some(post);
            } else {
                post.destroy(&self.gl);
            }
        }
        let now = std::time::Instant::now();
        self.seconds += (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        let (program, uniforms) = match (self.custom, &self.custom_uniforms) {
            (Some(custom), Some(u)) => (custom, u),
            _ => (self.program, &self.base_uniforms),
        };
        self.clip = Rect::new(0, 0, w, h);
        self.clip_edges = None;
        let (w, h) = self.surface(w, h);
        // SAFETY: program and viewport belong to the active context.
        unsafe {
            self.gl.viewport(0, 0, w, h);
            self.gl.use_program(Some(program));
            self.gl.uniform_1_f32(uniforms.time.as_ref(), self.seconds);
            let [_, r, g, b] = background.to_be_bytes().map(|v| v as f32 / 255.);
            self.gl.uniform_3_f32(uniforms.background.as_ref(), r, g, b);
            self.gl
                .uniform_2_f32(uniforms.screen.as_ref(), w as f32, h as f32);
            self.gl.clear(gl::COLOR_BUFFER_BIT);
        }
    }
    pub fn current_size(&self) -> u32 {
        self.fonts[0].size
    }
    pub fn code_size(&mut self, size: u32) -> Result<(), String> {
        let size = size.clamp(6, 128);
        let old = self.fonts[0].size;
        if old == size {
            return Ok(());
        }
        let metrics = self.fonts[0]
            .resize(size, self.scale)
            .and_then(|_| self.fonts[0].code_metrics());
        match metrics {
            Ok((cell, height)) => {
                (self.cell, self.height) = (cell, height);
                self.ascii[0] = std::array::from_fn(|_| None);
                self.misses.clear();
            }
            Err(e) => {
                let _ = self.fonts[0].resize(old, self.scale);
                return Err(e);
            }
        }
        Ok(())
    }
    /// Load another proportional face at `size` logical pixels. Returns the index that
    /// `text_in` takes.
    pub fn add_face(&mut self, path: &Path, size: u32) -> Result<usize, String> {
        let library = Library::init().map_err(|e| e.to_string())?;
        let face = library
            .new_face(path, 0)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.fonts
            .push(Font::new(face, size.clamp(6, 128), self.scale)?);
        self.ascii.push(std::array::from_fn(|_| None));
        Ok(self.fonts.len() - 1)
    }
    /// Physical pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }
    /// Rasterize the faces for a new output scale. Glyphs are drawn at physical pixels
    /// so they stay crisp, and all metrics stay in logical pixels.
    pub fn set_scale(&mut self, scale: f32) -> Result<(), String> {
        let scale = clamp_scale(scale);
        if scale == self.scale {
            return Ok(());
        }
        for font in &mut self.fonts {
            font.resize(font.size, scale)?;
        }
        (self.cell, self.height) = self.fonts[0].code_metrics()?;
        self.scale = scale;
        self.flush();
        self.clear_glyphs();
        self.clip_edges = None;
        Ok(())
    }
    /// The physical size of the surface. Without one, `begin` scales its logical size.
    pub fn set_target(&mut self, w: i32, h: i32) {
        self.target = (w, h);
        self.clip_edges = None
    }
    /// Logical offset of the area the UI draws in, from the top left of the surface.
    pub fn set_origin(&mut self, x: i32, y: i32) {
        self.origin = (x, y);
        self.clip_edges = None
    }
    fn surface(&self, w: i32, h: i32) -> (i32, i32) {
        let (w, h) = if self.target.0 > 0 && self.target.1 > 0 {
            self.target
        } else {
            (self.px(w), self.px(h))
        };
        clamp_surface(w, h)
    }
    /// A logical coordinate in physical pixels.
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    /// Edges of a logical rectangle in physical pixels, with the origin applied.
    fn edges(&self, r: Rect) -> [i32; 4] {
        let (x, y) = (r.x + self.origin.0, r.y + self.origin.1);
        [self.px(x), self.px(y), self.px(x + r.w), self.px(y + r.h)]
    }
    /// Edges of the current clip rectangle, cached until the clip or transform changes.
    fn clip_edges(&mut self) -> [i32; 4] {
        if let Some((r, edges)) = self.clip_edges
            && r == self.clip
        {
            return edges;
        }
        let edges = self.edges(self.clip);
        self.clip_edges = Some((self.clip, edges));
        edges
    }
    fn clear_glyphs(&mut self) {
        self.glyphs.clear();
        self.misses.clear();
        for table in &mut self.ascii {
            *table = std::array::from_fn(|_| None);
        }
        self.pen = [1, 0, 1];
    }
    fn ascii_glyph(&self, index: usize, c: char) -> Option<Glyph> {
        let code = c as usize;
        if code < 128 && index < self.ascii.len() {
            self.ascii[index][code]
        } else {
            None
        }
    }
    fn glyph(&mut self, index: usize, c: char) -> Option<Glyph> {
        if let Some(g) = self.ascii_glyph(index, c) {
            return Some(g);
        }
        let key = (index, if index == 0 { self.fonts[0].size } else { 0 }, c);
        if self.misses.contains(&key) {
            return None;
        }
        if let Some(g) = self.glyphs.get(&key) {
            return Some(*g);
        }
        let font = &self.fonts[index].face;
        if font
            .load_char(c as usize, LoadFlag::RENDER | LoadFlag::NO_HINTING)
            .is_err()
        {
            self.misses.insert(key);
            return None;
        }
        let slot = font.glyph();
        let bitmap = slot.bitmap();
        let (w, h) = (bitmap.width(), bitmap.rows());
        let bearing = [slot.bitmap_left(), slot.bitmap_top()];
        let advance = ((slot.advance().x + 32) / 64) as i32;
        // Only 8-bit coverage can be copied as R8. A one pixel wide mono or
        // LCD bitmap could otherwise pass the pitch check with other data.
        let gray = matches!(bitmap.pixel_mode(), Ok(freetype::bitmap::PixelMode::Gray));
        let bytes = bitmap.buffer();
        if !glyph_fits(w, h, bitmap.pitch(), gray, bytes.len()) {
            self.misses.insert(key);
            return None;
        }
        // A glyph that no longer fits on the current atlas gets one retry on a
        // freshly cleared atlas; a glyph that still cannot fit (for example one
        // as wide or tall as the atlas itself) is rejected instead of recursing
        // forever. Remember that failure so a hostile font cannot force an
        // atlas flush on every frame.
        let mut placed = place_glyph(self.pen, w, h);
        if placed.is_none() {
            self.flush();
            self.clear_glyphs();
            placed = place_glyph(self.pen, w, h);
        }
        let Some(([x, y], next_pen)) = placed else {
            self.misses.insert(key);
            return None;
        };
        let glyph = Glyph {
            uv: [x, y],
            bearing,
            size: [w, h],
            advance,
        };
        if w * h > 0 {
            // SAFETY: 8-bit gray, so one byte per pixel; the pitch equals the
            // width, so the buffer holds exactly w * h bytes; and the rectangle
            // fits within the allocated atlas. UNPACK_ALIGNMENT is 1 and no
            // unpack buffer is bound, so GL copies from this slice before
            // returning. Bind the atlas again so the upload never depends on
            // what another pass left bound.
            unsafe {
                self.gl.bind_texture(gl::TEXTURE_2D_ARRAY, Some(self.atlas));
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
                    gl::PixelUnpackData::Slice(Some(bytes)),
                )
            }
        }
        self.pen = next_pen;
        if (c as usize) < 128 && index < self.ascii.len() {
            self.ascii[index][c as usize] = Some(glyph);
        } else {
            self.glyphs.insert(key, glyph);
        }
        Some(glyph)
    }
    /// Queue a rectangle given in physical pixels, clipped to the logical clip rectangle.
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
        let [cl, ct, cr, cb] = self.clip_edges();
        let left = r.x.max(cl);
        let top = r.y.max(ct);
        let right = (r.x + r.w).min(cr);
        let bottom = (r.y + r.h).min(cb);
        if left >= right || top >= bottom {
            return;
        }
        let [a, red, g, b] = color.to_be_bytes().map(|v| v as f32 / 255.);
        if let Some([u, v]) = uv {
            // A glyph quad: extent.zw are always zero, so build all six
            // vertices in one stack array and copy them once.
            let (lf, tf, rf, bf) = (left as f32, top as f32, right as f32, bottom as f32);
            // SIZE is a power of two, so multiplying by its reciprocal gives
            // the same f32 values as dividing by SIZE.
            const INV: f32 = 1.0 / SIZE as f32;
            let ul = (left - r.x + u) as f32 * INV;
            let ur = (right - r.x + u) as f32 * INV;
            let vt = (top - r.y + v) as f32 * INV;
            let vb = (bottom - r.y + v) as f32 * INV;
            let buf: [f32; 72] = [
                lf, tf, ul, vt, red, g, b, a, 0., 0., 0., 0., //
                rf, tf, ur, vt, red, g, b, a, 0., 0., 0., 0., //
                lf, bf, ul, vb, red, g, b, a, 0., 0., 0., 0., //
                lf, bf, ul, vb, red, g, b, a, 0., 0., 0., 0., //
                rf, tf, ur, vt, red, g, b, a, 0., 0., 0., 0., //
                rf, bf, ur, vb, red, g, b, a, 0., 0., 0., 0., //
            ];
            self.vertices.extend_from_slice(&buf);
            return;
        }
        let dx = r.w as f32 * 0.5;
        let dy = r.h as f32 * 0.5;
        let (cx, cy) = (r.x as f32 + dx, r.y as f32 + dy);
        for (x, y) in [
            (left, top),
            (right, top),
            (left, bottom),
            (left, bottom),
            (right, top),
            (right, bottom),
        ] {
            self.vertices.extend_from_slice(&[
                x as f32, y as f32, cx, cy, red, g, b, a, dx, dy, radius, half,
            ]);
        }
    }
    fn shape(&mut self, r: Rect, color: u32, radius: f32) {
        let [l, t, right, b] = self.edges(r);
        self.quad(Rect::new(l, t, right - l, b - t), None, color, radius)
    }
    pub fn rect(&mut self, r: Rect, color: u32) {
        self.shape(r, color, 0.)
    }
    pub fn rounded(&mut self, r: Rect, color: u32, radius: i32) {
        let radius = radius.min(r.w.min(r.h) / 2).max(0) as f32 * self.scale;
        self.shape(r, color, radius)
    }
    /// A `thickness` pixel band along the inside of `r`, at least one pixel wide.
    pub fn outline(&mut self, r: Rect, color: u32, radius: i32, thickness: i32) {
        let radius = radius.min(r.w.min(r.h) / 2).max(0) as f32 * self.scale;
        let [l, t, right, b] = self.edges(r);
        // The band shader (`abs(sd + half) - half`) peaks at `sd == -half` with `sd` measured
        // to pixel centres, where the pixel inside the edge sits at -1. A half-width below 1
        // therefore never lights a pixel: keep the band at least 2 px wide (half >= 1).
        let band = (thickness.max(1) as f32 * self.scale).round().max(2.);
        self.band(
            Rect::new(l, t, right - l, b - t),
            None,
            color,
            radius,
            band * 0.5,
        )
    }
    /// Width of `text` in pixels, matching the advance `text` returns.
    pub fn measure(&mut self, text: &str, ui: bool) -> i32 {
        self.measure_in(usize::from(ui), text)
    }
    /// Width of `text` in face `index`, in logical pixels.
    pub fn measure_in(&mut self, index: usize, text: &str) -> i32 {
        if index == 0 {
            return text.chars().count() as i32 * self.cell;
        }
        let advance: i32 = text
            .chars()
            .filter_map(|c| self.glyph(index, c))
            .map(|g| g.advance)
            .sum();
        (advance as f32 / self.scale).round() as i32
    }
    /// Line height of the interface font.
    pub fn ui_height(&self) -> i32 {
        self.line_height(1)
    }
    /// Line height of face `index` in logical pixels.
    pub fn line_height(&self, index: usize) -> i32 {
        self.fonts[index].height
    }
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: u32, ui: bool) -> i32 {
        self.text_in(usize::from(ui), x, y, text, color)
    }
    /// Push one glyph quad, clipped to `clip` (left, top, right, bottom in
    /// physical pixels), with the same vertices `band` builds for a glyph.
    fn push_glyph(&mut self, x0: i32, y0: i32, g: Glyph, color: [f32; 4], clip: [i32; 4]) {
        let [cl, ct, cr, cb] = clip;
        let left = x0.max(cl);
        let top = y0.max(ct);
        let right = (x0 + g.size[0]).min(cr);
        let bottom = (y0 + g.size[1]).min(cb);
        if left >= right || top >= bottom {
            return;
        }
        const INV: f32 = 1.0 / SIZE as f32;
        let (lf, tf, rf, bf) = (left as f32, top as f32, right as f32, bottom as f32);
        let ul = (left - x0 + g.uv[0]) as f32 * INV;
        let ur = (right - x0 + g.uv[0]) as f32 * INV;
        let vt = (top - y0 + g.uv[1]) as f32 * INV;
        let vb = (bottom - y0 + g.uv[1]) as f32 * INV;
        let [red, gr, bl, a] = color;
        let buf: [f32; 72] = [
            lf, tf, ul, vt, red, gr, bl, a, 0., 0., 0., 0., //
            rf, tf, ur, vt, red, gr, bl, a, 0., 0., 0., 0., //
            lf, bf, ul, vb, red, gr, bl, a, 0., 0., 0., 0., //
            lf, bf, ul, vb, red, gr, bl, a, 0., 0., 0., 0., //
            rf, tf, ur, vt, red, gr, bl, a, 0., 0., 0., 0., //
            rf, bf, ur, vb, red, gr, bl, a, 0., 0., 0., 0., //
        ];
        self.vertices.extend_from_slice(&buf);
    }
    /// Draw `text` in face `index` with its top left at (x, y). Returns the logical x after it.
    /// Glyphs sit on physical pixels; the code face keeps to the logical cell grid.
    pub fn text_in(&mut self, index: usize, x: i32, y: i32, text: &str, color: u32) -> i32 {
        let ascender = self.fonts[index].ascender;
        let baseline = self.px(y + self.origin.1) + ascender;
        let start = self.px(x + self.origin.0);
        let clip = self.clip_edges();
        let right = clip[2];
        let [a, red, gr, bl] = color.to_be_bytes().map(|v| v as f32 / 255.);
        let color = [red, gr, bl, a];
        // Proportional faces advance by whole physical pixels from the start.
        // A missing glyph still advances the pen: the code face takes one cell
        // per character, and proportional faces fall back to the space advance
        // (or the 'M' cell width when even that glyph is absent). This keeps
        // long runs of missing glyphs from re-scanning the same offset forever
        // and bounds each line to its visible cells.
        let fallback = if index == 0 {
            self.cell
        } else {
            self.glyph(index, ' ')
                .map_or(self.fonts[index].cell, |g| g.advance)
        };
        let mut advance = 0;
        let mut column = 0;
        for c in text.chars() {
            let pen = if index == 0 {
                self.px(x + self.origin.0 + column * self.cell)
            } else {
                start + advance
            };
            if pen >= right {
                break;
            }
            if let Some(g) = self.glyph(index, c) {
                self.push_glyph(pen + g.bearing[0], baseline - g.bearing[1], g, color, clip);
                advance += g.advance;
            } else {
                advance += fallback;
            }
            column += 1;
        }
        if index == 0 {
            x + column * self.cell
        } else {
            x + (advance as f32 / self.scale).round() as i32
        }
    }
    /// Draw a run of characters on the code face, one per logical cell, with
    /// the top left at (x, y). Every input character takes one cell whether or
    /// not its glyph exists, matching a separate `text` call for each cell.
    pub fn text_run(&mut self, x: i32, y: i32, text: &str, color: u32) {
        let ascender = self.fonts[0].ascender;
        let baseline = self.px(y + self.origin.1) + ascender;
        let start = x + self.origin.0;
        let clip = self.clip_edges();
        let right = clip[2];
        let [a, red, gr, bl] = color.to_be_bytes().map(|v| v as f32 / 255.);
        let color = [red, gr, bl, a];
        if text.is_ascii() && self.scale.fract() == 0. {
            // A whole-number scale puts every cell on whole physical pixels,
            // so the pen advances by a constant step without rounding.
            let scale = self.scale as i32;
            let step = self.cell * scale;
            let mut pen = start * scale;
            for &b in text.as_bytes() {
                if pen >= right {
                    break;
                }
                let g = self.ascii[0][b as usize].or_else(|| self.glyph(0, char::from(b)));
                if let Some(g) = g {
                    self.push_glyph(pen + g.bearing[0], baseline - g.bearing[1], g, color, clip);
                }
                pen += step;
            }
        } else if text.is_ascii() {
            let step = self.cell;
            let mut logical = start;
            for &b in text.as_bytes() {
                let pen = self.px(logical);
                if pen >= right {
                    break;
                }
                let g = self.ascii[0][b as usize].or_else(|| self.glyph(0, char::from(b)));
                if let Some(g) = g {
                    self.push_glyph(pen + g.bearing[0], baseline - g.bearing[1], g, color, clip);
                }
                logical += step;
            }
        } else {
            for (column, c) in text.chars().enumerate() {
                let pen = self.px(start + column as i32 * self.cell);
                if pen >= right {
                    break;
                }
                if let Some(g) = self.glyph(0, c) {
                    self.push_glyph(pen + g.bearing[0], baseline - g.bearing[1], g, color, clip);
                }
            }
        }
    }
    pub fn flush(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let count = i32::try_from(self.vertices.len() / 12).unwrap_or(i32::MAX);
        // SAFETY: the bound VAO reads 12 floats per vertex from the VBO, which
        // this call fills with exactly `count` vertices. GL copies the data, so
        // no client memory is retained after the call.
        unsafe {
            self.gl.buffer_data_u8_slice(
                gl::ARRAY_BUFFER,
                bytemuck::cast_slice(&self.vertices),
                gl::STREAM_DRAW,
            );
            self.gl.bind_vertex_array(Some(self.vao));
            self.gl.draw_arrays(gl::TRIANGLES, 0, count);
        }
        self.vertices.clear();
    }
}
impl Font {
    fn new(face: Face, size: u32, scale: f32) -> Result<Self, String> {
        let mut font = Self {
            face,
            size,
            height: 1,
            cell: 1,
            ascender: 1,
        };
        font.resize(size, scale)?;
        Ok(font)
    }
    /// Take the metrics at `size` logical pixels, as at scale 1, then rasterize at the
    /// physical size. The physical size keeps its fraction (26.6 fixed point at 72 dpi).
    fn resize(&mut self, size: u32, scale: f32) -> Result<(), String> {
        let set = |scale: f32| {
            let size = ((size as f32 * scale * 64.).round() as isize).clamp(64, 512 * 64);
            self.face
                .set_char_size(0, size, 72, 72)
                .map_err(|e| e.to_string())
        };
        set(1.)?;
        let metrics = self.face.size_metrics().ok_or("missing font metrics")?;
        self.height = (metrics.height as i32 / 64).max(1);
        self.face
            .load_char('M' as usize, LoadFlag::DEFAULT)
            .map_err(|e| e.to_string())?;
        self.cell = (self.face.glyph().advance().x as i32 / 64).max(1);
        if scale != 1. {
            set(scale)?;
        }
        // The face now sits at the physical scale used for rasterization, so
        // read its ascender there; `text_in` adds it to physical baselines.
        let metrics = self.face.size_metrics().ok_or("missing font metrics")?;
        self.ascender = metrics.ascender as i32 / 64;
        self.size = size;
        Ok(())
    }
    /// Logical cell width and line height of a monospace face.
    fn code_metrics(&self) -> Result<(i32, i32), String> {
        Ok((self.cell, self.height))
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: `fiveed_app::Frame` declares the renderer before the display,
        // so these objects are deleted while the context is still current and
        // its window, surface and Wayland connection are alive.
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

#[cfg(test)]
mod tests {
    use super::{
        GlDelete, GlGuard, MAX_SURFACE, Rect, SIZE, clamp_scale, clamp_surface, glyph_fits,
        place_glyph,
    };
    use std::cell::RefCell;

    #[test]
    fn glyph_upload_bounds_checks_pixels_pitch_mode_and_length() {
        assert!(glyph_fits(8, 12, 8, true, 96));
        assert!(glyph_fits(0, 0, 0, true, 0));
        assert!(!glyph_fits(8, 12, 8, true, 95), "short bitmap buffer");
        assert!(!glyph_fits(8, 12, 8, false, 4096), "not 8-bit gray");
        assert!(!glyph_fits(8, 12, 16, true, 4096), "pitch wider than width");
        assert!(!glyph_fits(-1, 12, -1, true, 4096));
        assert!(!glyph_fits(SIZE, 1, SIZE, true, SIZE as usize));
        assert!(!glyph_fits(1, SIZE, 1, true, SIZE as usize));
    }

    #[test]
    fn surface_dimensions_are_clamped() {
        assert_eq!(clamp_surface(100, 200), (100, 200));
        assert_eq!(clamp_surface(-5, i32::MAX), (0, MAX_SURFACE));
    }

    #[test]
    fn glyph_placement_rejects_a_glyph_that_cannot_fit_even_after_a_reset() {
        // A glyph as wide and tall as the atlas passes the per-bitmap bounds
        // check (`w,h < SIZE`) but only fits at [0, 0], which the pen never
        // visits. Placement must reject it rather than reset and recurse.
        assert!(glyph_fits(
            SIZE - 1,
            SIZE - 1,
            SIZE - 1,
            true,
            ((SIZE - 1) * (SIZE - 1)) as usize
        ));
        assert!(place_glyph([1, 0, 1], SIZE - 1, SIZE - 1).is_none());
        // A normal glyph still places on the fresh pen, matching the old code.
        let (uv, pen) = place_glyph([1, 0, 1], 8, 12).unwrap();
        assert_eq!(uv, [1, 0]);
        assert_eq!(pen, [10, 0, 13]);
        // A glyph that only wraps horizontally starts a fresh row of height h + 1.
        let (uv, pen) = place_glyph([SIZE - 1, 0, 40], 8, 12).unwrap();
        assert_eq!(uv, [0, 40]);
        assert_eq!(pen, [9, 40, 13]);
    }

    #[test]
    fn scales_and_rectangles_are_clamped_and_intersected() {
        assert_eq!(clamp_scale(1.0), 1.0);
        assert_eq!(clamp_scale(0.0), 0.25);
        assert_eq!(clamp_scale(100.0), 8.0);
        assert_eq!(clamp_scale(f32::NAN), 1.0);
        assert_eq!(clamp_scale(f32::INFINITY), 1.0);
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(b), Rect::new(5, 5, 5, 5));
        assert_eq!(a.intersect(Rect::new(20, 20, 5, 5)).w, 0);
    }

    #[derive(Default)]
    struct MockGl {
        log: RefCell<Vec<&'static str>>,
    }
    impl GlDelete for MockGl {
        type Program = u32;
        type VertexArray = u32;
        type Buffer = u32;
        type Texture = u32;
        fn remove_program(&self, _: Self::Program) {
            self.log.borrow_mut().push("program");
        }
        fn remove_vertex_array(&self, _: Self::VertexArray) {
            self.log.borrow_mut().push("vertex_array");
        }
        fn remove_buffer(&self, _: Self::Buffer) {
            self.log.borrow_mut().push("buffer");
        }
        fn remove_texture(&self, _: Self::Texture) {
            self.log.borrow_mut().push("texture");
        }
    }

    #[test]
    fn partial_gl_setup_is_cleaned_up_on_error_and_disarmed_on_success() {
        let gl = MockGl::default();
        {
            let mut guard = GlGuard::new(&gl);
            guard.program = Some(1);
            guard.vao = Some(2);
            guard.vbo = Some(3);
            // Simulate failure before the atlas was created.
        }
        assert_eq!(*gl.log.borrow(), ["buffer", "vertex_array", "program"]);

        let gl = MockGl::default();
        {
            let mut guard = GlGuard::new(&gl);
            guard.program = Some(1);
            assert!(guard.disarm().is_err());
        }
        assert_eq!(*gl.log.borrow(), ["program"]);

        let gl = MockGl::default();
        let guard = GlGuard::new(&gl);
        let _ = guard;
        assert!(gl.log.borrow().is_empty());

        let gl = MockGl::default();
        let mut guard = GlGuard::new(&gl);
        guard.program = Some(1);
        guard.vao = Some(2);
        guard.vbo = Some(3);
        guard.atlas = Some(4);
        let resources = guard.disarm().unwrap();
        assert_eq!(resources, (1, 2, 3, 4));
        assert!(gl.log.borrow().is_empty());
    }
}
