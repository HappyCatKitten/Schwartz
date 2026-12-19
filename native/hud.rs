//! Desktop overlay. A single instanced draw handles panels, vector glyphs,
//! icons and the reticle after tone mapping. There is no font or UI library.
use schwartz::engine::Engine;
use schwartz::runtime::{Game, EVENT_PICKUP, EVENT_SWITCH, EVENT_THROW};
use schwartz::terrain::STAGE;
#[cfg(not(windows))]
use std::ffi::{c_char, c_void};

pub fn next(level: usize) -> usize {
    #[cfg(feature = "worlds")]
    {
        [1, 2, 4, 3, 0][level]
    }
    #[cfg(not(feature = "worlds"))]
    level
}

pub fn win_label(level: usize) -> &'static str {
    match level {
        #[cfg(feature = "worlds")]
        0 => "Relay online",
        #[cfg(feature = "worlds")]
        1 => "Canyon crossed",
        #[cfg(feature = "worlds")]
        2 => "Range cleared",
        #[cfg(feature = "worlds")]
        4 => "Circuit complete",
        _ => "Challenge complete",
    }
}

type Color = [u8; 4];
const WHITE: Color = [246, 249, 250, 255];
const AMBER: Color = [255, 181, 83, 255];
const CYAN: Color = [58, 234, 255, 255];
const DIM: Color = [183, 195, 205, 255];
const PANEL: Color = [15, 19, 23, 224];
const BORDER: Color = [240, 249, 255, 42];
const KEY: Color = [236, 248, 255, 20];
const INK: Color = [23, 24, 26, 255];

#[repr(C)]
struct Mark {
    // Centre in logical pixels, then half extents.
    rect: [f32; 4],
    // Unit direction, corner radius, inside stroke (zero means solid).
    shape: [f32; 4],
    color: Color,
}

#[derive(Default)]
struct Canvas {
    marks: Vec<Mark>,
    width: f32,
    height: f32,
    scale: f32,
}

impl Canvas {
    fn begin(&mut self, w: u32, h: u32) {
        self.marks.clear();
        let (w, h) = (w as f32, h as f32);
        self.scale = (h / 780.).clamp(0.92, 2.4).min(w / 524.).min(h / 376.);
        self.width = w / self.scale;
        self.height = h / self.scale;
    }
    fn rect(&mut self, bounds: [f32; 4], radius: f32, stroke: f32, color: Color) {
        let [x, y, w, h] = bounds;
        self.marks.push(Mark {
            rect: [x + w * 0.5, y + h * 0.5, w * 0.5, h * 0.5],
            shape: [1., 0., radius, stroke],
            color,
        });
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], weight: f32, color: Color) {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let length = (x * x + y * y).sqrt();
        if length < 0.0001 {
            return;
        }
        let r = weight * 0.5;
        self.marks.push(Mark {
            rect: [a[0] + x * 0.5, a[1] + y * 0.5, length * 0.5 + r, r],
            shape: [x / length, y / length, r, 0.],
            color,
        });
    }
    fn ring(&mut self, x: f32, y: f32, radius: f32, stroke: f32, color: Color) {
        self.rect(
            [x - radius, y - radius, radius * 2., radius * 2.],
            radius,
            stroke,
            color,
        );
    }
    fn panel(&mut self, bounds: [f32; 4], radius: f32, color: Color) {
        self.rect(bounds, radius, 0., color);
        self.rect(bounds, radius, 1., BORDER);
    }
}

mod gl {
    use super::*;
    use std::ptr;

    const VERTEX: &str = r#"#version 330 core
layout(location=0) in vec4 rect;
layout(location=1) in vec4 shape;
layout(location=2) in vec4 tint;
uniform vec3 mapping;
out vec2 local;
flat out vec4 geometry;
flat out vec4 color;
void main(){
    vec2 side = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
    local = side * (rect.zw + vec2(1./mapping.z));
    vec2 pos = rect.xy + mat2(shape.xy, -shape.y, shape.x) * local;
    gl_Position = vec4(pos*mapping.xy + vec2(-1,1), 0,1);
    geometry = vec4(rect.zw,shape.zw);
    color = tint;
}"#;

    const FRAGMENT: &str = r#"#version 330 core
uniform vec3 mapping;
in vec2 local;
flat in vec4 geometry;
flat in vec4 color;
out vec4 outColor;
void main(){
    vec2 d = abs(local) - geometry.xy + geometry.z;
    float dist = min(max(d.x,d.y),0.) + length(max(d,0.)) - geometry.z;
    if(geometry.w>0.) dist = abs(dist + geometry.w*0.5) - geometry.w*0.5;
    float coverage = clamp(0.5 - dist*mapping.z, 0., 1.);
    outColor = vec4(color.rgb, color.a*coverage);
}"#;

    #[cfg(windows)]
    use schwartz::gpu::host::wgl::*;
    #[cfg(not(windows))]
    #[link(name = "GL")]
    extern "C" {
        fn glCreateShader(stage: u32) -> u32;
        fn glShaderSource(id: u32, n: i32, strings: *const *const c_char, sizes: *const i32);
        fn glCompileShader(id: u32);
        fn glGetShaderiv(id: u32, param: u32, value: *mut i32);
        fn glGetShaderInfoLog(id: u32, n: i32, len: *mut i32, msg: *mut u8);
        fn glDeleteShader(id: u32);
        fn glCreateProgram() -> u32;
        fn glAttachShader(p: u32, id: u32);
        fn glLinkProgram(p: u32);
        fn glGetProgramiv(p: u32, param: u32, value: *mut i32);
        fn glGetProgramInfoLog(p: u32, n: i32, len: *mut i32, msg: *mut u8);
        fn glUseProgram(p: u32);
        fn glDeleteProgram(p: u32);
        fn glGetUniformLocation(p: u32, name: *const c_char) -> i32;
        fn glUniform3f(loc: i32, x: f32, y: f32, z: f32);
        fn glGenBuffers(n: i32, buffers: *mut u32);
        fn glBindBuffer(target: u32, id: u32);
        fn glBufferData(target: u32, len: isize, data: *const c_void, usage: u32);
        fn glDeleteBuffers(n: i32, buffers: *const u32);
        fn glGenVertexArrays(n: i32, arrays: *mut u32);
        fn glBindVertexArray(id: u32);
        fn glDeleteVertexArrays(n: i32, arrays: *const u32);
        fn glEnableVertexAttribArray(index: u32);
        fn glVertexAttribPointer(
            idx: u32,
            n: i32,
            ty: u32,
            normalized: u8,
            stride: i32,
            offset: *const c_void,
        );
        fn glVertexAttribDivisor(idx: u32, div: u32);
        fn glEnable(cap: u32);
        fn glDisable(cap: u32);
        fn glBlendFuncSeparate(src: u32, dst: u32, src_alpha: u32, dst_alpha: u32);
        fn glDrawArraysInstanced(mode: u32, first: i32, count: i32, instances: i32);
    }

    const ARRAY_BUFFER: u32 = 0x8892;
    const BLEND: u32 = 0x0be2;

    pub(super) struct Batch {
        program: u32,
        vao: u32,
        buffer: u32,
        mapping: i32,
    }
    impl Batch {
        pub(super) fn new() -> Result<Self, String> {
            // The desktop window owns the current GL context for this lifetime.
            unsafe {
                let mut batch = Self {
                    program: glCreateProgram(),
                    vao: 0,
                    buffer: 0,
                    mapping: -1,
                };
                let mut ok = 0;
                let mut log = [0u8; 2048];
                let mut len = 0;
                for (stage, source) in [(0x8b31, VERTEX), (0x8b30, FRAGMENT)] {
                    let shader = glCreateShader(stage);
                    glShaderSource(shader, 1, &source.as_ptr().cast(), &(source.len() as i32));
                    glCompileShader(shader);
                    glGetShaderiv(shader, 0x8b81, &mut ok);
                    if ok == 0 {
                        glGetShaderInfoLog(shader, log.len() as i32, &mut len, log.as_mut_ptr());
                        glDeleteShader(shader);
                        return Err(format!(
                            "HUD shader failed: {}",
                            String::from_utf8_lossy(&log[..len as usize])
                        ));
                    }
                    glAttachShader(batch.program, shader);
                    glDeleteShader(shader);
                }
                glLinkProgram(batch.program);
                glGetProgramiv(batch.program, 0x8b82, &mut ok);
                if ok == 0 {
                    glGetProgramInfoLog(
                        batch.program,
                        log.len() as i32,
                        &mut len,
                        log.as_mut_ptr(),
                    );
                    return Err(format!(
                        "HUD link failed: {}",
                        String::from_utf8_lossy(&log[..len as usize])
                    ));
                }
                batch.mapping = glGetUniformLocation(batch.program, c"mapping".as_ptr());
                glGenVertexArrays(1, &mut batch.vao);
                glBindVertexArray(batch.vao);
                glGenBuffers(1, &mut batch.buffer);
                glBindBuffer(ARRAY_BUFFER, batch.buffer);
                let stride = std::mem::size_of::<Mark>() as i32;
                for (index, ty, offset) in [(0, 0x1406, 0usize), (1, 0x1406, 16), (2, 0x1401, 32)] {
                    glVertexAttribPointer(
                        index,
                        4,
                        ty,
                        u8::from(index == 2),
                        stride,
                        ptr::without_provenance(offset),
                    );
                    glEnableVertexAttribArray(index);
                    glVertexAttribDivisor(index, 1);
                }
                glBindVertexArray(0);
                Ok(batch)
            }
        }

        pub(super) fn submit(&self, image: &Canvas) {
            if image.marks.is_empty() {
                return;
            }
            // The main renderer has just drawn to the back buffer with depth
            // testing off. All HUD geometry stays in its own VAO and VBO.
            unsafe {
                glUseProgram(self.program);
                glUniform3f(
                    self.mapping,
                    2. / image.width,
                    -2. / image.height,
                    image.scale,
                );
                glBindVertexArray(self.vao);
                glBindBuffer(ARRAY_BUFFER, self.buffer);
                let bytes = std::mem::size_of_val(image.marks.as_slice());
                glBufferData(
                    ARRAY_BUFFER,
                    bytes as isize,
                    image.marks.as_ptr().cast(),
                    0x88e0,
                );
                glEnable(BLEND);
                glBlendFuncSeparate(0x0302, 0x0303, 1, 0x0303);
                glDrawArraysInstanced(5, 0, 4, image.marks.len() as i32);
                glDisable(BLEND);
                glBindVertexArray(0);
                glUseProgram(0);
            }
        }
    }
    impl Drop for Batch {
        fn drop(&mut self) {
            unsafe {
                glDeleteBuffers(1, &self.buffer);
                glDeleteVertexArrays(1, &self.vao);
                glDeleteProgram(self.program);
            }
        }
    }
}

// An original single-stroke alphabet. Units run from cap line 0 to
// baseline 10. A negative x lifts the pen for a disconnected stroke.
type Point = (i8, i8);
const GAP: Point = (-1, -1);

#[rustfmt::skip]
fn glyph(ch:u8) -> (u8,&'static [Point]) {
    match ch {
        b'A'=>(8,&[(0,10),(4,0),(8,10),GAP,(2,6),(6,6)]),
        b'B'=>(7,&[(0,10),(0,0),(5,0),(7,1),(7,3),(5,5),(0,5),GAP,(5,5),(7,6),(7,9),(5,10),(0,10)]),
        b'C'=>(8,&[(8,2),(7,1),(5,0),(3,0),(1,1),(0,3),(0,7),(1,9),(3,10),(5,10),(7,9),(8,8)]),
        b'D'=>(8,&[(0,0),(4,0),(6,1),(8,3),(8,7),(6,9),(4,10),(0,10),(0,0)]),
        b'E'=>(7,&[(7,0),(0,0),(0,10),(7,10),GAP,(0,5),(6,5)]),
        b'F'=>(7,&[(7,0),(0,0),(0,10),GAP,(0,5),(6,5)]),
        b'G'=>(8,&[(8,2),(7,1),(5,0),(3,0),(1,1),(0,3),(0,7),(1,9),(3,10),(5,10),(7,9),(8,7),(8,5),(5,5)]),
        b'H'=>(8,&[(0,0),(0,10),GAP,(8,0),(8,10),GAP,(0,5),(8,5)]),
        b'I'=>(1,&[(0,0),(0,10)]),
        b'J'=>(6,&[(6,0),(6,8),(5,10),(2,10),(0,8)]),
        b'K'=>(7,&[(0,0),(0,10),GAP,(7,0),(0,7),GAP,(3,4),(7,10)]),
        b'L'=>(6,&[(0,0),(0,10),(6,10)]),
        b'M'=>(10,&[(0,10),(0,0),(5,8),(10,0),(10,10)]),
        b'N'=>(8,&[(0,10),(0,0),(8,10),(8,0)]),
        b'O'=>(8,&[(3,0),(5,0),(7,1),(8,3),(8,7),(7,9),(5,10),(3,10),(1,9),(0,7),(0,3),(1,1),(3,0)]),
        b'P'=>(7,&[(0,10),(0,0),(5,0),(7,1),(7,4),(5,5),(0,5)]),
        b'Q'=>(8,&[(3,0),(5,0),(7,1),(8,3),(8,7),(7,9),(5,10),(3,10),(1,9),(0,7),(0,3),(1,1),(3,0),GAP,(5,7),(8,10)]),
        b'R'=>(7,&[(0,10),(0,0),(5,0),(7,1),(7,4),(5,5),(0,5),GAP,(4,5),(7,10)]),
        b'S'=>(7,&[(7,1),(5,0),(2,0),(0,1),(0,3),(2,4),(5,5),(7,6),(7,9),(5,10),(2,10),(0,9)]),
        b'T'=>(8,&[(0,0),(8,0),GAP,(4,0),(4,10)]),
        b'U'=>(8,&[(0,0),(0,7),(1,9),(3,10),(5,10),(7,9),(8,7),(8,0)]),
        b'V'=>(8,&[(0,0),(4,10),(8,0)]),
        b'W'=>(12,&[(0,0),(3,10),(6,2),(9,10),(12,0)]),
        b'X'=>(8,&[(0,0),(8,10),GAP,(0,10),(8,0)]),
        b'Y'=>(8,&[(0,0),(4,5),(8,0),GAP,(4,5),(4,10)]),
        b'Z'=>(7,&[(0,0),(7,0),(0,10),(7,10)]),
        b'a'=>(6,&[(0,4),(2,3),(4,3),(6,4),(6,10),GAP,(6,6),(2,6),(0,7),(0,9),(2,10),(4,10),(6,8)]),
        b'b'=>(6,&[(0,0),(0,10),GAP,(0,5),(2,3),(4,3),(6,5),(6,8),(4,10),(2,10),(0,8)]),
        b'c'=>(6,&[(6,4),(4,3),(2,3),(0,5),(0,8),(2,10),(4,10),(6,9)]),
        b'd'=>(6,&[(6,0),(6,10),GAP,(6,5),(4,3),(2,3),(0,5),(0,8),(2,10),(4,10),(6,8)]),
        b'e'=>(6,&[(0,6),(6,6),(6,5),(4,3),(2,3),(0,5),(0,8),(2,10),(4,10),(6,9)]),
        b'f'=>(4,&[(4,0),(2,0),(1,1),(1,10),GAP,(0,3),(4,3)]),
        b'g'=>(6,&[(6,3),(6,11),(4,13),(2,13),(0,12),GAP,(6,5),(4,3),(2,3),(0,5),(0,8),(2,10),(4,10),(6,8)]),
        b'h'=>(6,&[(0,0),(0,10),GAP,(0,5),(2,3),(4,3),(6,5),(6,10)]),
        b'i'=>(0,&[(0,0),(0,0),GAP,(0,3),(0,10)]),
        b'j'=>(2,&[(2,0),(2,0),GAP,(2,3),(2,12),(1,13),(0,13)]),
        b'k'=>(6,&[(0,0),(0,10),GAP,(6,3),(0,8),GAP,(2,6),(6,10)]),
        b'l'=>(0,&[(0,0),(0,10)]),
        b'm'=>(10,&[(0,3),(0,10),GAP,(0,5),(2,3),(4,3),(5,5),(5,10),GAP,(5,5),(7,3),(9,3),(10,5),(10,10)]),
        b'n'=>(6,&[(0,3),(0,10),GAP,(0,5),(2,3),(4,3),(6,5),(6,10)]),
        b'o'=>(6,&[(2,3),(4,3),(6,5),(6,8),(4,10),(2,10),(0,8),(0,5),(2,3)]),
        b'p'=>(6,&[(0,3),(0,13),GAP,(0,5),(2,3),(4,3),(6,5),(6,8),(4,10),(2,10),(0,8)]),
        b'q'=>(6,&[(6,3),(6,13),GAP,(6,5),(4,3),(2,3),(0,5),(0,8),(2,10),(4,10),(6,8)]),
        b'r'=>(4,&[(0,3),(0,10),GAP,(0,5),(2,3),(4,3)]),
        b's'=>(6,&[(6,4),(4,3),(2,3),(0,4),(0,5),(2,6),(4,7),(6,8),(6,9),(4,10),(2,10),(0,9)]),
        b't'=>(4,&[(1,1),(1,9),(2,10),(4,10),GAP,(0,3),(4,3)]),
        b'u'=>(6,&[(0,3),(0,8),(2,10),(4,10),(6,8),GAP,(6,3),(6,10)]),
        b'v'=>(6,&[(0,3),(3,10),(6,3)]),
        b'w'=>(10,&[(0,3),(2,10),(5,4),(8,10),(10,3)]),
        b'x'=>(6,&[(0,3),(6,10),GAP,(6,3),(0,10)]),
        b'y'=>(6,&[(6,3),(2,12),(1,13),(0,13),GAP,(0,3),(3,10)]),
        b'z'=>(6,&[(0,3),(6,3),(0,10),(6,10)]),
        b'0'=>(7,&[(2,0),(5,0),(7,2),(7,8),(5,10),(2,10),(0,8),(0,2),(2,0)]),
        b'1'=>(7,&[(1,2),(4,0),(4,10),GAP,(1,10),(7,10)]),
        b'2'=>(7,&[(0,2),(2,0),(5,0),(7,2),(7,4),(0,10),(7,10)]),
        b'3'=>(7,&[(0,1),(2,0),(5,0),(7,2),(7,3),(5,5),(2,5),GAP,(5,5),(7,7),(7,8),(5,10),(2,10),(0,9)]),
        b'4'=>(7,&[(5,10),(5,0),(0,7),(7,7)]),
        b'5'=>(7,&[(7,0),(1,0),(0,5),(2,4),(5,4),(7,6),(7,8),(5,10),(2,10),(0,9)]),
        b'6'=>(7,&[(7,1),(5,0),(3,0),(1,2),(0,5),(0,8),(2,10),(5,10),(7,8),(7,6),(5,4),(2,4),(0,6)]),
        b'7'=>(7,&[(0,0),(7,0),(2,10)]),
        b'8'=>(7,&[(2,0),(5,0),(7,2),(7,3),(5,5),(2,5),(0,7),(0,8),(2,10),(5,10),(7,8),(7,7),(5,5),GAP,(2,5),(0,3),(0,2),(2,0)]),
        b'9'=>(7,&[(0,9),(2,10),(4,10),(6,8),(7,5),(7,2),(5,0),(2,0),(0,2),(0,4),(2,6),(5,6),(7,4)]),
        b'/'=>(5,&[(0,11),(5,-1)]),
        b':'=>(1,&[(0,3),(0,3),GAP,(0,9),(0,9)]),
        b'.'=>(1,&[(0,10),(0,10)]),
        b','=>(2,&[(1,9),(0,12)]),
        b'!'=>(1,&[(0,0),(0,6),GAP,(0,10),(0,10)]),
        b'?'=>(7,&[(0,2),(2,0),(5,0),(7,2),(7,3),(4,6),(4,7),GAP,(4,10),(4,10)]),
        b'\''=>(1,&[(1,0),(0,3)]),
        b'('=>(3,&[(3,-1),(1,1),(0,4),(0,6),(1,9),(3,11)]),
        b')'=>(3,&[(0,-1),(2,1),(3,4),(3,6),(2,9),(0,11)]),
        b'&'=>(8,&[(8,10),(1,3),(1,1),(2,0),(4,0),(5,1),(5,3),(0,7),(0,9),(2,10),(4,10),(8,5)]),
        b'-'=>(5,&[(0,6),(5,6)]),
        _=>(2,&[]),
    }
}

fn glyph_code(ch: char) -> u8 {
    match ch {
        '’' | '‘' => b'\'',
        '–' | '—' => b'-',
        c if c.is_ascii() => c as u8,
        _ => b'?',
    }
}

fn measure(value: &str, size: f32) -> f32 {
    let ems: f32 = value
        .chars()
        .map(|ch| glyph(glyph_code(ch)).0 as f32 + 3.25)
        .sum();
    (ems - 3.25).max(0.) * size * 0.1
}

impl Canvas {
    fn text(&mut self, value: &str, x: f32, cy: f32, size: f32, color: Color) {
        let step = size * 0.1;
        let pen = (step * 1.55).max(1.13 / self.scale);
        let mut left = x;
        let top = cy - 5. * step;
        for ch in value.chars().map(glyph_code) {
            let (width, points) = glyph(ch);
            let mut last = None;
            for &(u, v) in points {
                if u < 0 {
                    last = None;
                    continue;
                }
                let p = [left + u as f32 * step, top + v as f32 * step];
                if let Some(q) = last {
                    if q == p {
                        self.ring(p[0], p[1], pen * 0.62, 0., color);
                    } else {
                        self.line(q, p, pen, color);
                    }
                }
                last = Some(p);
            }
            left += (width as f32 + 3.25) * step;
        }
    }

    fn centered(&mut self, value: &str, cx: f32, cy: f32, size: f32, color: Color) {
        self.text(value, cx - measure(value, size) * 0.5, cy, size, color);
    }

    fn key(&mut self, key: &str, x: f32, y: f32, amber: bool) -> f32 {
        let w = key_width(key);
        self.panel([x, y - 12., w, 24.], 5., if amber { AMBER } else { KEY });
        self.centered(key, x + w * 0.5, y, 8.2, if amber { INK } else { WHITE });
        w
    }

    fn binding(&mut self, key: &str, label: &str, x: f32, y: f32, amber: bool) -> f32 {
        let width = self.key(key, x, y, amber);
        self.text(label, x + width + 8., y, 9.7, WHITE);
        width + 8. + measure(label, 9.7)
    }
}

fn key_width(key: &str) -> f32 {
    (measure(key, 8.2) + 15.).max(24.)
}

impl Canvas {
    fn check(&mut self, x: f32, y: f32) {
        self.line([x - 6., y], [x - 2., y + 4.], 2.3, CYAN);
        self.line([x - 2., y + 4.], [x + 7., y - 5.], 2.3, CYAN);
    }

    fn objective(&mut self, game: &Game, level: usize) {
        let state = game.state;
        let flight = game.player.flying && !game.course;
        let range = level == STAGE as usize;
        let label = if state.completed {
            win_label(level)
        } else if flight {
            "Free flight"
        } else if state.near_switch != 0 {
            "E to activate"
        } else if !state.has_goal && state.total == 0 {
            "Explore"
        } else if range {
            "Targets"
        } else if game.course && state.collected < state.total {
            "Checkpoints"
        } else if state.collected == state.total {
            "Reach the gate"
        } else {
            "Power cells"
        };
        let size = 10.5;
        let count = if flight || state.completed || state.total == 0 {
            String::new()
        } else {
            format!("{} / {}", state.collected, state.total)
        };
        let end = 44. + measure(label, size);
        let width = end
            + if count.is_empty() {
                19.
            } else {
                40. + measure(&count, 10.)
            };
        let m = 25.;
        let (x, y) = (m + 24., m + 22.);
        self.panel([m, m, width, 44.], 9., PANEL);
        if state.completed {
            self.check(x, y);
        } else if flight {
            let arrow = [
                [x - 8., y + 1.],
                [x + 8., y - 7.],
                [x + 2., y + 8.],
                [x - 1., y + 2.],
                [x - 8., y + 1.],
            ];
            for pair in arrow.windows(2) {
                self.line(pair[0], pair[1], 1.7, CYAN);
            }
        } else if range {
            self.ring(x, y, 8., 1.7, CYAN);
            self.ring(x, y, 3.8, 1.5, CYAN);
        } else {
            for s in [-1., 1.] {
                self.line([x, y - 8.], [x + 6.5 * s, y], 1.6, CYAN);
                self.line([x + 6.5 * s, y], [x, y + 8.], 1.6, CYAN);
            }
            self.line([x, y - 1.6], [x, y + 1.6], 3.7, CYAN);
        }
        self.text(label, m + 44., y, size, WHITE);
        if !count.is_empty() {
            self.text(&count, m + end + 21., y, 10., AMBER);
        }
    }

    fn flight_info(&mut self, game: &Game) {
        let Some([a, b, distance, angle]) = game.waypoint(self.width / self.height) else {
            return;
        };
        let m = 25.;
        let info = format!(
            "{:05.2} s   /   {:02.0} m/s",
            game.elapsed(),
            game.player.velocity.len()
        );
        self.panel([m, 75., measure(&info, 10.) + 32., 32.], 7., PANEL);
        self.text(&info, m + 16., 91., 10., WHITE);
        if distance < 5. && angle < 0. {
            return;
        }
        let x = (1. + a) * self.width * 0.5;
        let y = (1. + b) * self.height * 0.5;
        if angle >= 0. {
            let (s, c) = angle.sin_cos();
            for side in [-1., 1.] {
                self.line(
                    [x - 7. * c + side * 7. * s, y - 7. * s - side * 7. * c],
                    [x + 5. * c, y + 5. * s],
                    3.,
                    CYAN,
                );
            }
        } else {
            self.ring(x, y, 6., 1.4, CYAN);
        }
        let label = format!("{distance:.0} m");
        self.text(&label, x - measure(&label, 9.) * 0.5, y + 22., 9., WHITE);
    }

    fn reticle(&mut self, range: bool, shot: f32, hit: f32) {
        let x = self.width * 0.5;
        let y = self.height * 0.5;
        self.ring(x, y, 3.45, 0., [0, 0, 0, 112]);
        self.ring(x, y, 2.25, 0., WHITE);
        if range {
            let r = 5.7 + shot * 16.;
            for (dx, dy) in [(0., 1.), (1., 0.), (0., -1.), (-1., 0.)] {
                let p = [x + dx * r, y + dy * r];
                let q = [x + dx * (r + 3.7), y + dy * (r + 3.7)];
                self.line(p, q, 3.1, [0, 0, 0, 105]);
                self.line(p, q, 1.6, WHITE);
            }
        }
        if hit > 0. {
            let mut flash = CYAN;
            flash[3] = (255. * (hit * 3.).min(1.)) as u8;
            self.ring(x, y, 22. - hit * 25., 1.65, flash);
        }
    }

    fn hints(&mut self, game: &Game, locked: bool, level: usize) {
        let control = if locked {
            ("Click", "Throw")
        } else {
            ("Click", "Look")
        };
        let bindings = if game.course {
            [
                ("WASD", "Fly"),
                ("Shift", "Boost"),
                ("Q / E", "Altitude"),
                ("R", "Return"),
                ("P", "Pause"),
            ]
        } else if game.player.flying {
            [
                control,
                ("WASD", "Fly"),
                ("Q / E", "Altitude"),
                ("F", "Land"),
                ("P", "Pause"),
            ]
        } else if game.player.swimming {
            [
                control,
                ("WASD", "Swim"),
                ("Space", "Swim up"),
                ("R", "Respawn"),
                ("P", "Pause"),
            ]
        } else if level == STAGE as usize {
            [
                control,
                ("X", "Throw"),
                ("WASD", "Move"),
                ("P", "Pause"),
                ("", ""),
            ]
        } else if locked {
            [
                ("WASD", "Move"),
                ("Shift", "Sprint"),
                ("Space", "Jump"),
                ("Click", "Throw"),
                ("P", "Pause"),
            ]
        } else {
            [
                control,
                ("WASD", "Move"),
                ("Space", "Jump"),
                ("X", "Throw"),
                ("P", "Pause"),
            ]
        };
        let mut count = 0;
        let mut width = 16.;
        for (key, label) in bindings {
            if key.is_empty() {
                break;
            }
            let w = key_width(key) + 8. + measure(label, 9.7) + 18.;
            if width + w > self.width - 24. {
                break;
            }
            width += w;
            count += 1;
        }
        let mut x = (self.width - width) * 0.5;
        let y = self.height - 50.;
        self.panel([x, y - 22., width, 44.], 9., PANEL);
        x += 16.;
        for (key, label) in &bindings[..count] {
            x += self.binding(key, label, x, y, false) + 18.;
        }
    }

    fn message(&mut self, label: &str, life: f32) {
        let w = measure(label, 10.5) + 36.;
        let y = 0.135 * self.height;
        let fade = (life * 4.).min(1.);
        let first = self.marks.len();
        self.panel([(self.width - w) * 0.5, y - 19., w, 38.], 8., PANEL);
        self.centered(label, self.width * 0.5, y, 10.5, WHITE);
        for m in &mut self.marks[first..] {
            m.color[3] = (m.color[3] as f32 * fade) as u8;
        }
    }

    // Keep user-authored text inside the pause card. The X11 title and
    // terminal retain the full strings even for very long objectives.
    fn caption_line(&mut self, value: &str, x: f32, y: f32, size: f32, color: Color) {
        let mut width = 0.;
        for (i, ch) in value.char_indices() {
            let advance = (glyph(glyph_code(ch)).0 as f32 + 3.25) * size * 0.1;
            if width + advance > 397. {
                self.text(&value[..i], x, y, size, color);
                self.text("...", x + width, y, size, color);
                return;
            }
            width += advance;
        }
        self.text(value, x, y, size, color);
    }

    fn pause(
        &mut self,
        game: &Game,
        caption: super::Caption,
        #[cfg(feature = "audio")] muted: bool,
    ) {
        self.rect([0., 0., self.width, self.height], 0., 0., [5, 9, 13, 121]);
        let x = (self.width - 464.) * 0.5;
        let y = (self.height - 350.) * 0.5;
        self.panel([x, y, 464., 350.], 16., [17, 20, 24, 248]);
        self.text("Paused", x + 26., y + 30., 18., WHITE);
        if caption.objective.is_empty() {
            self.caption_line(caption.title, x + 26., y + 57., 10.5, DIM);
        } else {
            self.caption_line(caption.title, x + 26., y + 49., 10., CYAN);
            self.caption_line(caption.objective, x + 26., y + 64., 8.6, DIM);
        }
        let time = clock(game.state.time);
        self.text(&time, x + 438. - measure(&time, 11.), y + 31., 11., AMBER);
        for line in [77., 291.] {
            self.rect([x + 26., y + line, 412., 1.], 0., 0., BORDER);
        }
        let resume = if game.state.completed {
            "Replay"
        } else {
            "Respawn"
        };
        #[cfg(feature = "audio")]
        let sound_key = ("M", if muted { "Sound on" } else { "Mute sound" });
        #[cfg(not(feature = "audio"))]
        let sound_key = ("Click", "Look or throw");
        #[cfg(feature = "worlds")]
        let world_key = ("1 2 3 4", "Switch world");
        #[cfg(not(feature = "worlds"))]
        let world_key = ("Arrows", "Look");
        #[cfg(feature = "taa")]
        let render_key = ("T", "Anti-aliasing");
        #[cfg(not(feature = "taa"))]
        let render_key = ("E", "Interact");
        let controls = [
            [("WASD", "Move"), world_key],
            [("Shift", "Sprint"), ("G", "Quality")],
            [("Space", "Jump"), ("V", "Render view")],
            [("X", "Throw"), render_key],
            [("F", "Free flight"), sound_key],
            [("Q / E", "Altitude"), ("H", "Hide HUD")],
            [("R", resume), ("F11", "Fullscreen")],
        ];
        for (row, columns) in controls.into_iter().enumerate() {
            for (col, (key, label)) in columns.into_iter().enumerate() {
                self.binding(
                    key,
                    label,
                    x + 26. + col as f32 * 213.,
                    y + 99. + row as f32 * 28.5,
                    false,
                );
            }
        }
        self.binding("P", "Resume", x + 26., y + 320., true);
        self.binding("Esc", "Quit", x + 239., y + 320., false);
    }

    fn victory(&mut self, level: usize, time: f32, throws: u32) {
        let x = (self.width - 400.) * 0.5;
        let y = self.height - 143.;
        self.panel([x, y, 400., 118.], 13., [15, 19, 23, 242]);
        self.check(x + 28., y + 27.);
        self.text(win_label(level), x + 47., y + 27., 15., WHITE);
        let duration = clock(time);
        self.text(
            &duration,
            x + 380. - measure(&duration, 10.5),
            y + 27.,
            10.5,
            DIM,
        );
        let detail = match level {
            #[cfg(feature = "worlds")]
            0 => "3 power cells".to_owned(),
            #[cfg(feature = "worlds")]
            1 => "5 power cells".to_owned(),
            #[cfg(feature = "worlds")]
            2 => format!("5 targets / {throws} throws"),
            #[cfg(feature = "worlds")]
            4 => format!("15 checkpoints / {time:.2} s"),
            _ => format!("{throws} throws"),
        };
        self.text(&detail, x + 20., y + 54., 10., DIM);
        self.binding(
            "Enter",
            if next(level) == level {
                "Play again"
            } else {
                super::world_name(next(level))
            },
            x + 20.,
            y + 89.,
            true,
        );
        self.binding("R", "Replay", x + 277., y + 89., false);
    }
}

fn clock(seconds: f32) -> String {
    let s = seconds as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub struct Hud {
    canvas: Canvas,
    batch: gl::Batch,
    pub visible: bool,
    hints: f32,
    message: Option<(&'static str, f32)>,
    won: Option<(f32, u32)>,
    shot: f32,
    hit: f32,
    flying: bool,
    swimming: bool,
}

impl Hud {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            canvas: Canvas::default(),
            batch: gl::Batch::new()?,
            visible: true,
            hints: 8.,
            message: None,
            won: None,
            shot: 0.,
            hit: 0.,
            flying: false,
            swimming: false,
        })
    }

    pub fn reset(&mut self, level: usize) {
        self.won = None;
        self.hints = 8.;
        self.hit = 0.;
        self.shot = 0.;
        self.message = None;
        self.flying = false;
        self.swimming = false;
        if level == STAGE as usize {
            self.notify("Aim above distant targets");
        }
    }

    pub fn notify(&mut self, label: &'static str) {
        self.message = Some((label, 1.85));
    }

    pub fn draw(
        &mut self,
        engine: &Engine,
        locked: bool,
        delta: f32,
        caption: super::Caption,
        #[cfg(feature = "audio")] muted: bool,
    ) {
        let Some(game) = engine.game.as_ref() else {
            return;
        };
        let state = game.state;
        let level = super::world_index(&engine.scene);
        if let Some((_, life)) = &mut self.message {
            *life -= delta;
            if *life <= 0. {
                self.message = None;
            }
        }
        if !engine.paused {
            self.hints = (self.hints - delta).max(0.);
            self.hit = (self.hit - delta).max(0.);
            self.shot = (self.shot - delta).max(0.);
            if state.events & EVENT_THROW != 0 {
                self.shot = 0.21;
            }
            if state.events & EVENT_PICKUP != 0 {
                self.hit = 0.42;
                if !state.completed {
                    self.notify(if level == STAGE as usize {
                        "Target hit"
                    } else if state.collected == state.total {
                        "Gate powered"
                    } else if game.course {
                        "Checkpoint"
                    } else {
                        "Power cell collected"
                    });
                }
            }
            if state.events & EVENT_SWITCH != 0 && level == STAGE as usize {
                self.notify("Targets reset");
            }
            if self.flying != game.player.flying || self.swimming != game.player.swimming {
                self.flying = game.player.flying;
                self.swimming = game.player.swimming;
                self.hints = 6.;
            }
            if state.completed {
                self.won.get_or_insert((game.elapsed(), state.thrown));
            } else {
                self.won = None;
            }
        }
        if !self.visible {
            return;
        }
        self.canvas
            .begin(engine.options.width, engine.options.height);
        if engine.paused {
            self.canvas.pause(
                game,
                caption,
                #[cfg(feature = "audio")]
                muted,
            );
        } else {
            self.canvas.objective(game, level);
            if game.course && !state.completed {
                self.canvas.flight_info(game);
            }
            self.canvas
                .reticle(level == STAGE as usize, self.shot, self.hit);
            if let Some((time, throws)) = self.won {
                // Leave the scene visible during the gate's activation pulse.
                if (1.1..9.).contains(&(state.time - time)) {
                    self.canvas.victory(level, time, throws);
                }
            } else if self.hints > 0. || !locked {
                self.canvas.hints(game, locked, level);
            }
            if let Some((label, life)) = self.message {
                self.canvas.message(label, life);
            }
        }
        self.batch.submit(&self.canvas);
    }
}
