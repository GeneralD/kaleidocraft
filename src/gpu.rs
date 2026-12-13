//! Runs filter shaders on the graphics card (OpenGL through eframe's `glow`).
//!
//! A filter is one GLSL text with a `#ifdef VERTEX_SHADER` part and a `#ifdef FRAGMENT_SHADER`
//! part, written in old GLSL words (`attribute`, `varying`, `texture2D`, `gl_FragColor`) so the
//! same text works with every driver. This module turns that text into something the machine's
//! OpenGL accepts, draws the camera picture through it into an off-screen picture and reads
//! the result back (so photos, videos and the preview all see the filtered picture).

use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

/// Which GLSL the graphics driver speaks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flavour {
    /// Desktop OpenGL 3.2+ core (macOS gives this): `#version 150`, no `attribute`/`varying`.
    Core,
    /// Old desktop OpenGL: `#version 120`.
    Legacy,
    /// OpenGL ES 2/3 and WebGL: `#version 100`.
    Es,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Vertex,
    Fragment,
}

/// Turn one filter shader text into the text for one stage of this driver.
pub fn build_source(src: &str, stage: Stage, flavour: Flavour) -> String {
    let mut body = String::with_capacity(src.len() + 512);
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with("#version") || (flavour == Flavour::Legacy && t.starts_with("precision ")) {
            body.push('\n');
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    let stage_define = match stage {
        Stage::Vertex => "#define VERTEX_SHADER 1\n",
        Stage::Fragment => "#define FRAGMENT_SHADER 1\n",
    };
    let head = match (flavour, stage) {
        (Flavour::Core, Stage::Vertex) => "#version 150\n#define attribute in\n#define varying out\n#define texture2D texture\n#define texture2DLod textureLod\n",
        (Flavour::Core, Stage::Fragment) => "#version 150\n#define varying in\n#define texture2D texture\n#define texture2DLod textureLod\nout vec4 kc_FragColor;\n#define gl_FragColor kc_FragColor\n",
        (Flavour::Legacy, _) => "#version 120\n",
        (Flavour::Es, Stage::Vertex) => "#version 100\n",
        (Flavour::Es, Stage::Fragment) => "#version 100\nprecision highp float;\n",
    };
    format!("{head}{stage_define}{body}")
}

struct UniformInfo {
    name: String,
    loc: glow::UniformLocation,
    ty: u32,
    size: i32,
}

struct Program {
    prog: glow::Program,
    uniforms: Vec<UniformInfo>,
}

/// Extra pictures a shader can read besides the camera one.
#[derive(Clone, Copy)]
pub enum Layer {
    /// Where skin, lips, cheeks and brows are (`u_face`).
    Face,
    /// How much each spot belongs to a person (`u_person`).
    Person,
    /// The replacement background (`u_back`).
    Back,
    /// Where eyeshadow, liner and dark circles are (`u_eyes`).
    Eyes,
    /// The eyelashes (`u_lashes`).
    Lashes,
}

/// Sampler names of the layers, in `Layer` order. Each sits on texture unit 1 + its position;
/// every other sampler reads the camera picture on unit 0.
const LAYER_SAMPLERS: [&str; 5] = ["u_face", "u_person", "u_back", "u_eyes", "u_lashes"];

/// Values a filter can set: float / vector uniforms by name.
pub type Params = HashMap<String, Vec<f32>>;

pub struct Gpu {
    gl: Arc<glow::Context>,
    flavour: Flavour,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    fbo: glow::Framebuffer,
    tex_in: glow::Texture,
    tex_out: glow::Texture,
    layers: [glow::Texture; 5],
    in_size: (usize, usize),
    out_size: (usize, usize),
    programs: HashMap<String, Result<Program, String>>,
    scratch: Vec<u8>,
    rgba: Vec<u8>,
}

/// x, y, u, v for a full-screen triangle strip; (u, v) = (0, 0) is the bottom left.
const QUAD: [f32; 16] = [-1.0, -1.0, 0.0, 0.0, 1.0, -1.0, 1.0, 0.0, -1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0];

fn bytes_of(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn flavour_of(gl: &glow::Context) -> Flavour {
    let v = gl.version();
    if v.is_embedded {
        Flavour::Es
    } else if v.major > 3 || (v.major == 3 && v.minor >= 2) {
        Flavour::Core
    } else {
        Flavour::Legacy
    }
}

impl Gpu {
    pub fn new(gl: Arc<glow::Context>) -> Result<Gpu, String> {
        let flavour = flavour_of(&gl);
        // SAFETY: plain OpenGL calls on the context eframe gave us, from the thread that owns it.
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes_of(&QUAD), glow::STATIC_DRAW);
            // location 0 = position, 1 = texture0, 2 = texture1 (same data), 3 = normal (unused)
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, 16, 8);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            let fbo = gl.create_framebuffer()?;
            let tex_in = gl.create_texture()?;
            let tex_out = gl.create_texture()?;
            let layers = [gl.create_texture()?, gl.create_texture()?, gl.create_texture()?, gl.create_texture()?, gl.create_texture()?];
            for t in [tex_in, tex_out].into_iter().chain(layers) {
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            let mut gpu = Gpu { gl, flavour, vao, vbo, fbo, tex_in, tex_out, layers, in_size: (0, 0), out_size: (0, 0), programs: HashMap::new(), scratch: vec![], rgba: vec![] };
            for layer in [Layer::Face, Layer::Person, Layer::Back, Layer::Eyes, Layer::Lashes] {
                gpu.set_layer(layer, 1, 1, 1, &[0]);
            }
            Ok(gpu)
        }
    }

    /// Fill a layer with a picture of 1, 3 or 4 bytes per pixel, top row first. A picture that
    /// does not add up empties the layer, so an old one is never drawn by mistake.
    pub fn set_layer(&mut self, layer: Layer, w: usize, h: usize, channels: usize, data: &[u8]) {
        let fits = w > 0 && h > 0 && data.len() == w * h * channels;
        let (w, h, channels, data) = if fits && matches!(channels, 1 | 3 | 4) { (w, h, channels, data) } else { (1, 1, 1, &[0u8][..]) };
        let (internal, format) = match channels {
            3 => (glow::RGB8, glow::RGB),
            4 => (glow::RGBA8, glow::RGBA),
            _ => (glow::R8, glow::RED),
        };
        // Bottom row first, like the camera picture.
        let flipped: Vec<u8> = data.chunks_exact(w * channels).rev().flatten().copied().collect();
        // SAFETY: uploading into a texture this object owns; `flipped` holds w * h * channels bytes.
        unsafe {
            let gl = &self.gl;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.layers[layer as usize]));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, internal as i32, w as i32, h as i32, 0, format, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&flipped)));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    /// Forget every compiled shader (after the filter files were read again).
    pub fn forget_all(&mut self) {
        // SAFETY: deleting programs this object created.
        unsafe {
            for (_, p) in self.programs.drain() {
                if let Ok(p) = p {
                    self.gl.delete_program(p.prog);
                }
            }
        }
    }

    /// Compile (once per key) and report the driver's complaint when it fails.
    pub fn compile(&mut self, key: &str, source: &str) -> Result<(), String> {
        if !self.programs.contains_key(key) {
            let built = self.build(source);
            self.programs.insert(key.to_string(), built);
        }
        self.programs.get(key).map(|r| r.as_ref().map(|_| ()).map_err(|e| e.clone())).unwrap_or_else(|| Err("not compiled".into()))
    }

    fn build(&self, source: &str) -> Result<Program, String> {
        let gl = &self.gl;
        // SAFETY: standard shader compile/link calls; every object created here is deleted on failure.
        unsafe {
            let prog = gl.create_program()?;
            let mut shaders = vec![];
            for (stage, kind) in [(Stage::Vertex, glow::VERTEX_SHADER), (Stage::Fragment, glow::FRAGMENT_SHADER)] {
                let sh = gl.create_shader(kind)?;
                gl.shader_source(sh, &build_source(source, stage, self.flavour));
                gl.compile_shader(sh);
                if !gl.get_shader_compile_status(sh) {
                    let log = gl.get_shader_info_log(sh);
                    gl.delete_shader(sh);
                    for s in shaders {
                        gl.delete_shader(s);
                    }
                    gl.delete_program(prog);
                    let which = if stage == Stage::Vertex { "vertex" } else { "fragment" };
                    return Err(format!("{which} shader: {}", log.trim()));
                }
                gl.attach_shader(prog, sh);
                shaders.push(sh);
            }
            for (i, n) in ["position", "texture0", "texture1", "normal"].iter().enumerate() {
                gl.bind_attrib_location(prog, i as u32, n);
            }
            gl.link_program(prog);
            for s in shaders {
                gl.detach_shader(prog, s);
                gl.delete_shader(s);
            }
            if !gl.get_program_link_status(prog) {
                let log = gl.get_program_info_log(prog);
                gl.delete_program(prog);
                return Err(format!("link: {}", log.trim()));
            }
            let mut uniforms = vec![];
            for i in 0..gl.get_active_uniforms(prog) {
                if let Some(u) = gl.get_active_uniform(prog, i) {
                    let name = u.name.trim_end_matches("[0]").to_string();
                    if let Some(loc) = gl.get_uniform_location(prog, &u.name) {
                        uniforms.push(UniformInfo { name, loc, ty: u.utype, size: u.size });
                    }
                }
            }
            Ok(Program { prog, uniforms })
        }
    }

    fn resize(&mut self, w: usize, h: usize) {
        // SAFETY: (re)allocating the two textures this object owns.
        unsafe {
            let gl = &self.gl;
            if self.in_size != (w, h) {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.tex_in));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB8 as i32, w as i32, h as i32, 0, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                self.in_size = (w, h);
            }
            if self.out_size != (w, h) {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.tex_out));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                self.out_size = (w, h);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    /// Run the compiled filter `key` over a packed RGB picture (top row first) and write the
    /// result, in the same layout, into `out`.
    pub fn render(&mut self, key: &str, rgb: &[u8], w: usize, h: usize, time: f32, params: &Params, out: &mut Vec<u8>) -> Result<(), String> {
        if w == 0 || h == 0 || rgb.len() < w * h * 3 {
            return Err("empty picture".into());
        }
        if !matches!(self.programs.get(key), Some(Ok(_))) {
            return Err(self.programs.get(key).and_then(|r| r.as_ref().err().cloned()).unwrap_or_else(|| "filter is not compiled".into()));
        }
        self.resize(w, h);
        // GL keeps (0, 0) at the bottom left, the camera picture starts at the top: flip rows on the way in.
        self.scratch.resize(w * h * 3, 0);
        for y in 0..h {
            let src = &rgb[(h - 1 - y) * w * 3..(h - y) * w * 3];
            self.scratch[y * w * 3..(y + 1) * w * 3].copy_from_slice(src);
        }
        let Some(Ok(program)) = self.programs.get(key) else { return Err("filter is not compiled".into()) };
        let gl = &self.gl;
        let (wf, hf) = (w as f32, h as f32);
        // SAFETY: OpenGL calls on our own objects; the surrounding state eframe relies on is put back below.
        unsafe {
            let previous_fbo = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tex_in));
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w as i32, h as i32, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&self.scratch)));

            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(self.tex_out), 0);
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                gl.bind_framebuffer(glow::FRAMEBUFFER, glow_fbo(previous_fbo));
                return Err("off-screen picture is not available on this graphics driver".into());
            }
            gl.viewport(0, 0, w as i32, h as i32);
            for cap in [glow::SCISSOR_TEST, glow::BLEND, glow::DEPTH_TEST, glow::CULL_FACE] {
                gl.disable(cap);
            }
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(program.prog));
            for (unit, texture) in (1u32..).zip(self.layers) {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            gl.active_texture(glow::TEXTURE0);
            for u in &program.uniforms {
                set_uniform(gl, u, wf, hf, time, params);
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);

            self.rgba.resize(w * h * 4, 0);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut self.rgba)));

            gl.use_program(None);
            for unit in (0..=self.layers.len() as u32).rev() {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, glow_fbo(previous_fbo));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
        }
        // RGBA bottom-first -> RGB top-first
        out.resize(w * h * 3, 0);
        for y in 0..h {
            let src = &self.rgba[(h - 1 - y) * w * 4..(h - y) * w * 4];
            let dst = &mut out[y * w * 3..(y + 1) * w * 3];
            for (d, s) in dst.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                d.copy_from_slice(&s[..3]);
            }
        }
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.forget_all();
        // SAFETY: deleting objects created in `new`.
        unsafe {
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_buffer(self.vbo);
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_texture(self.tex_in);
            self.gl.delete_texture(self.tex_out);
            for t in self.layers {
                self.gl.delete_texture(t);
            }
        }
    }
}

fn glow_fbo(id: i32) -> Option<glow::Framebuffer> {
    std::num::NonZeroU32::new(id as u32).map(glow::NativeFramebuffer)
}

fn is_time_name(n: &str) -> bool {
    matches!(n, "time" | "iTime" | "u_time" | "uTime")
}

/// Give a uniform its value: the filter's own setting first, then a sensible default
/// (the camera picture for every sampler, identity matrices, picture size, white colours).
///
/// # Safety
/// The program owning `u` must be the one currently in use.
unsafe fn set_uniform(gl: &glow::Context, u: &UniformInfo, w: f32, h: f32, time: f32, params: &Params) {
    let given = params.get(&u.name).map(|v| v.as_slice());
    let is_size = u.name.ends_with("Size") || u.name.ends_with("Resolution") || u.name == "resolution";
    let is_color = u.name.ends_with("Color") || u.name.ends_with("color");
    if u.size > 1 && u.ty != glow::SAMPLER_2D {
        return; // arrays are left at the driver's zero
    }
    unsafe {
        match u.ty {
            glow::SAMPLER_2D => {
                let unit = LAYER_SAMPLERS.iter().position(|n| *n == u.name).map_or(0, |i| i as i32 + 1);
                gl.uniform_1_i32(Some(&u.loc), unit);
            }
            glow::FLOAT => {
                let v = if is_time_name(&u.name) { time } else { given.and_then(|g| g.first().copied()).unwrap_or(1.0) };
                gl.uniform_1_f32(Some(&u.loc), v);
            }
            glow::FLOAT_VEC2 => {
                let d = if is_size { [w, h] } else { [0.0, 0.0] };
                let v = given.filter(|g| g.len() >= 2).map(|g| [g[0], g[1]]).unwrap_or(d);
                gl.uniform_2_f32(Some(&u.loc), v[0], v[1]);
            }
            glow::FLOAT_VEC3 => {
                let d = if is_color { [1.0; 3] } else { [0.0; 3] };
                let v = given.filter(|g| g.len() >= 3).map(|g| [g[0], g[1], g[2]]).unwrap_or(d);
                gl.uniform_3_f32(Some(&u.loc), v[0], v[1], v[2]);
            }
            glow::FLOAT_VEC4 => {
                let d = if is_size { [w, h, 1.0 / w, 1.0 / h] } else if is_color { [1.0; 4] } else { [0.0; 4] };
                let v = given.filter(|g| g.len() >= 4).map(|g| [g[0], g[1], g[2], g[3]]).unwrap_or(d);
                gl.uniform_4_f32(Some(&u.loc), v[0], v[1], v[2], v[3]);
            }
            glow::FLOAT_MAT3 => gl.uniform_matrix_3_f32_slice(Some(&u.loc), false, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            glow::FLOAT_MAT4 => gl.uniform_matrix_4_f32_slice(Some(&u.loc), false, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            glow::INT | glow::BOOL => gl.uniform_1_i32(Some(&u.loc), given.and_then(|g| g.first().copied()).unwrap_or(0.0) as i32),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = "uniform sampler2D u_camera;\nvarying vec2 varTex0;\n#ifdef VERTEX_SHADER\nattribute vec4 position;\nvoid main(){gl_Position=position;}\n#endif\n#ifdef FRAGMENT_SHADER\nvoid main(){gl_FragColor=texture2D(u_camera,varTex0);}\n#endif\n";

    #[test]
    fn core_vertex_stage_renames_old_words() {
        let s = build_source(SHADER, Stage::Vertex, Flavour::Core);
        assert!(s.starts_with("#version 150\n"));
        assert!(s.contains("#define attribute in"));
        assert!(s.contains("#define varying out"));
        assert!(s.contains("#define VERTEX_SHADER 1"));
    }

    #[test]
    fn core_fragment_stage_gets_an_output() {
        let s = build_source(SHADER, Stage::Fragment, Flavour::Core);
        assert!(s.contains("out vec4 kc_FragColor;"));
        assert!(s.contains("#define gl_FragColor kc_FragColor"));
        assert!(s.contains("#define FRAGMENT_SHADER 1"));
    }

    #[test]
    fn legacy_keeps_the_old_words_and_drops_precision_lines() {
        let s = build_source("precision highp float;\nvoid main(){}", Stage::Fragment, Flavour::Legacy);
        assert!(s.starts_with("#version 120\n"));
        assert!(!s.contains("precision highp"));
    }

    #[test]
    fn own_version_line_is_dropped() {
        let s = build_source("#version 300 es\nvoid main(){}", Stage::Fragment, Flavour::Core);
        assert_eq!(s.matches("#version").count(), 1);
    }
}
