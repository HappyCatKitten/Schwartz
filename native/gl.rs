//! Desktop OpenGL 3.3 platform binding. The renderer and GPU layouts are shared
//! with WebGL 2. All entry points run on the thread that owns the GL context.
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;

type Id = u32;
type Data = *const c_void;
const ARRAY: u32 = 0x8892;
const INDEX: u32 = 0x8893;
const UNIFORM: u32 = 0x8a11;
const STATIC: u32 = 0x88e4;
const DYNAMIC: u32 = 0x88e8;
const FLOAT: u32 = 0x1406;
const U32: u32 = 0x1405;
const U8: u32 = 0x1401;
const TEXTURE: u32 = 0x0de1;
const LAYERS: u32 = 0x8c1a;
const FRAMEBUFFER: u32 = 0x8d40;
#[cfg(feature = "transmission")]
const DRAW_FRAMEBUFFER: u32 = 0x8ca9;
#[cfg(feature = "transmission")]
const RENDERBUFFER: u32 = 0x8d41;
const COLOR0: u32 = 0x8ce0;
const DEPTH: u32 = 0x8d00;
const RGBA: u32 = 0x1908;
const RGBA8: u32 = 0x8058;
const RGBA16F: u32 = 0x881a;
const DEPTH24: u32 = 0x81a6;
const LINEAR: i32 = 0x2601;
const NEAREST: i32 = 0x2600;
const EDGE: i32 = 0x812f;
#[cfg(any(feature = "textures", feature = "skies", feature = "flora"))]
const REPEAT: i32 = 0x2901;
const DEPTH_TEST: u32 = 0x0b71;
const COMPILE_STATUS: u32 = 0x8b81;
const LINK_STATUS: u32 = 0x8b82;

#[cfg(windows)]
#[macro_use]
#[path = "windows/bindings.rs"]
mod bindings;
#[cfg(not(windows))]
macro_rules! gl_api {
    ($module:ident { $($item:tt)* }) => {
        #[link(name = "GL")]
        extern "C" { $($item)* }
    };
}

gl_api!(wgl {
    fn glCreateShader(stage: u32) -> Id;
    fn glShaderSource(id: Id, n: i32, strings: *const *const c_char, sizes: *const i32);
    fn glCompileShader(id: Id);
    fn glGetShaderiv(id: Id, param: u32, value: *mut i32);
    fn glGetShaderInfoLog(id: Id, n: i32, len: *mut i32, msg: *mut u8);
    fn glDeleteShader(id: Id);
    fn glCreateProgram() -> Id;
    fn glAttachShader(p: Id, id: Id);
    fn glLinkProgram(p: Id);
    fn glGetProgramiv(p: Id, param: u32, value: *mut i32);
    fn glGetProgramInfoLog(p: Id, n: i32, len: *mut i32, msg: *mut u8);
    fn glUseProgram(p: Id);
    fn glGetUniformLocation(p: Id, name: *const c_char) -> i32;
    fn glGetUniformBlockIndex(p: Id, name: *const c_char) -> u32;
    fn glUniformBlockBinding(p: Id, idx: Id, binding: Id);
    fn glUniform1i(loc: i32, v: i32);
    fn glUniform4f(loc: i32, x: f32, y: f32, z: f32, w: f32);
    fn glGenBuffers(n: i32, buffers: *mut Id);
    fn glBindBuffer(target: u32, id: Id);
    fn glBindBufferBase(target: u32, slot: u32, id: Id);
    fn glBufferData(target: u32, len: isize, data: Data, usage: u32);
    fn glDeleteBuffers(n: i32, buffers: *const Id);
    fn glGenVertexArrays(n: i32, arrays: *mut Id);
    fn glBindVertexArray(id: Id);
    fn glDeleteVertexArrays(n: i32, arrays: *const Id);
    fn glEnableVertexAttribArray(index: u32);
    fn glVertexAttribPointer(idx: u32, n: i32, ty: u32, normalized: u8, stride: i32, offset: Data);
    fn glVertexAttribDivisor(idx: u32, div: u32);
    fn glGenFramebuffers(n: i32, ids: *mut Id);
    fn glBindFramebuffer(target: u32, id: Id);
    #[cfg(feature = "transmission")]
    fn glBlitFramebuffer(
        x0: i32, y0: i32, x1: i32, y1: i32,
        dx0: i32, dy0: i32, dx1: i32, dy1: i32,
        mask: u32, filter: u32,
    );
    #[cfg(feature = "transmission")]
    fn glGenRenderbuffers(n: i32, ids: *mut Id);
    #[cfg(feature = "transmission")]
    fn glDeleteRenderbuffers(n: i32, ids: *const Id);
    #[cfg(feature = "transmission")]
    fn glBindRenderbuffer(ty: u32, id: Id);
    #[cfg(feature = "transmission")]
    fn glRenderbufferStorage(ty: u32, format: u32, w: i32, h: i32);
    #[cfg(feature = "transmission")]
    fn glFramebufferRenderbuffer(ty: u32, place: u32, kind: u32, id: Id);
    #[cfg(feature = "transmission")]
    fn glDepthMask(enabled: u8);
    fn glDeleteFramebuffers(n: i32, ids: *const Id);
    fn glFramebufferTexture2D(target: u32, place: u32, ty: u32, tex: Id, level: i32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glDrawBuffers(n: i32, buffers: *const u32);
    fn glReadBuffer(src: u32);
    fn glGenTextures(n: i32, tex: *mut Id);
    fn glDeleteTextures(n: i32, tex: *const Id);
    fn glActiveTexture(unit: u32);
    fn glBindTexture(ty: u32, id: Id);
    fn glTexImage2D(
        ty: u32,
        lvl: i32,
        fmt: i32,
        w: i32,
        h: i32,
        border: i32,
        format: u32,
        source: u32,
        data: Data,
    );
    #[cfg(any(
        feature = "textures",
        feature = "skies",
        feature = "flora",
        feature = "texture_stream"
    ))]
    fn glTexImage3D(
        ty: u32,
        lvl: i32,
        fmt: i32,
        w: i32,
        h: i32,
        n: i32,
        border: i32,
        format: u32,
        source: u32,
        data: Data,
    );
    #[cfg(any(
        feature = "textures",
        feature = "skies",
        feature = "flora",
        feature = "texture_stream"
    ))]
    fn glTexSubImage3D(
        ty: u32,
        lvl: i32,
        x: i32,
        y: i32,
        z: i32,
        w: i32,
        h: i32,
        n: i32,
        format: u32,
        source: u32,
        data: Data,
    );
    fn glTexParameteri(ty: u32, name: u32, value: i32);
    #[cfg(any(feature = "textures", feature = "skies", feature = "flora"))]
    fn glGenerateMipmap(ty: u32);
    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    #[cfg(any(feature = "shadow_pages", feature = "probes", feature = "rect_lights"))]
    fn glScissor(x: i32, y: i32, w: i32, h: i32);
    #[cfg(any(feature = "reflection_maps", feature = "surface_cache"))]
    fn glGetIntegerv(parameter: u32, value: *mut i32);
    #[cfg(any(feature = "texture_stream", feature = "radiance", feature = "reflection_maps"))]
    fn glTexSubImage2D(
        ty: u32,
        level: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        format: u32,
        ty_data: u32,
        data: Data,
    );
    fn glEnable(cap: u32);
    fn glDisable(cap: u32);
    fn glBlendFuncSeparate(src: u32, dst: u32, src_alpha: u32, dst_alpha: u32);
    fn glClear(mask: u32);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glDrawArraysInstanced(mode: u32, first: i32, count: i32, instances: i32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
    fn glDrawElementsInstanced(mode: u32, count: i32, ty: u32, offset: Data, instances: i32);
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, ptr: *mut u8);
    fn glGetString(name: u32) -> *const c_char;
    fn glGetError() -> u32;
    fn glFinish();
    #[cfg(all(windows, feature = "gameplay"))]
    fn glDeleteProgram(p: u32);
    #[cfg(all(windows, feature = "gameplay"))]
    fn glUniform3f(loc: i32, x: f32, y: f32, z: f32);
});
#[cfg(any(feature = "textures", feature = "skies"))]
// Upstream CMake adds an explicit lib prefix to MSVC archives as well.
#[cfg_attr(
    all(windows, target_env = "msvc"),
    link(name = "libwebpdecoder", kind = "static")
)]
#[cfg_attr(
    all(windows, not(target_env = "msvc")),
    link(name = "webpdecoder", kind = "static")
)]
#[cfg_attr(
    not(windows),
    link(name = "libwebp.so.7", kind = "dylib", modifiers = "+verbatim")
)]
extern "C" {
    fn WebPDecodeRGBA(src: *const u8, len: usize, w: *mut i32, h: *mut i32) -> *mut u8;
    fn WebPFree(p: *mut c_void);
}
#[derive(Default)]
struct Program {
    name: Id,
    param: i32,
    inputs: Vec<usize>,
}
#[derive(Default, Clone, Copy)]
struct Geometry {
    array: Id,
    vbo: Id,
    ebo: Id,
    first: u32,
}
#[derive(Default, Clone, Copy)]
struct Target {
    name: Id,
    width: i32,
    height: i32,
    count: usize,
    format: u32,
}
// The probe capture owns a second texture (depth) just past target 31.
// Slots 43–45 hold local shadows, reflection maps and the glass colour copy.
// Exposure adds metering at 46 and two alternating history targets at 47–48.
// Surface cards occupy 49–54, screen probes 55–57 and world reflections 58.
const TARGET_COUNT: usize = if cfg!(feature = "horizon_ao") {
    63
} else if cfg!(feature = "radiosity") {
    61
} else if cfg!(feature = "surface_cache") {
    59
} else if cfg!(feature = "exposure") {
    49
} else if cfg!(feature = "transmission") {
    46
} else if cfg!(feature = "reflection_maps") {
    45
} else if cfg!(feature = "rect_lights") {
    44
} else if cfg!(feature = "material_layers") {
    41
} else {
    32
};
const TEXTURE_COUNT: usize = if TARGET_COUNT == 32 { 33 } else { TARGET_COUNT };
const PROGRAM_COUNT: usize = if cfg!(feature = "horizon_ao") {
    25
} else if cfg!(feature = "radiosity") {
    24
} else if cfg!(feature = "surface_cache") {
    23
} else if cfg!(feature = "exposure") {
    18
} else {
    16
};
struct Device {
    textures: [Id; TEXTURE_COUNT],
    targets: [Target; TARGET_COUNT],
    programs: [Program; PROGRAM_COUNT],
    meshes: Vec<Geometry>,
    globals: Id,
    #[cfg(feature = "card_occluders")]
    card_boxes: Id,
    #[cfg(feature = "card_guides")]
    card_guides: Id,
    instances: Id,
    screen: Id,
    #[cfg(feature = "transmission")]
    glass_depth: Id,
}
impl Device {
    fn new() -> Self {
        Self {
            textures: [0; TEXTURE_COUNT],
            targets: [Target::default(); TARGET_COUNT],
            programs: Default::default(),
            meshes: Vec::new(),
            globals: 0,
            #[cfg(feature = "card_occluders")]
            card_boxes: 0,
            #[cfg(feature = "card_guides")]
            card_guides: 0,
            instances: 0,
            screen: 0,
            #[cfg(feature = "transmission")]
            glass_depth: 0,
        }
    }
}
thread_local! {static GL:RefCell<Device>=RefCell::new(Device::new());}
fn with<R>(f: impl FnOnce(&mut Device) -> R) -> R {
    GL.with(|c| f(&mut c.borrow_mut()))
}

unsafe fn sampler(ty: u32, min: i32, mag: i32, s: i32, t: i32) {
    glTexParameteri(ty, 0x2801, min);
    glTexParameteri(ty, 0x2800, mag);
    glTexParameteri(ty, 0x2802, s);
    glTexParameteri(ty, 0x2803, t);
}
#[cfg(any(feature = "textures", feature = "skies", feature = "flora"))]
unsafe fn array(d: &mut Device, slot: usize, w: i32, h: i32, count: i32) {
    glGenTextures(1, &mut d.textures[slot]);
    glBindTexture(LAYERS, d.textures[slot]);
    glTexImage3D(
        LAYERS,
        0,
        RGBA8 as i32,
        w,
        h,
        count,
        0,
        RGBA,
        U8,
        ptr::null(),
    );
    sampler(
        LAYERS,
        0x2703,
        LINEAR,
        if slot < 3 { REPEAT } else { EDGE },
        if slot < 2 { REPEAT } else { EDGE },
    );
}
#[cfg(any(feature = "textures", feature = "skies"))]
unsafe fn webp(d: &mut Device, slot: usize, layers: &[&[u8]]) {
    let (w, h) = if slot == 2 {
        (4096, 1024)
    } else {
        (1024, 1024)
    };
    array(d, slot, w, h, layers.len() as i32);
    for (i, data) in layers.iter().enumerate() {
        let (mut width, mut height) = (0, 0);
        let pixels = WebPDecodeRGBA(data.as_ptr(), data.len(), &mut width, &mut height);
        assert!(
            !pixels.is_null() && (width, height) == (w, h),
            "Invalid embedded material"
        );
        glTexSubImage3D(LAYERS, 0, 0, 0, i as i32, w, h, 1, RGBA, U8, pixels.cast());
        WebPFree(pixels.cast());
    }
    glGenerateMipmap(LAYERS);
}
/// Allocate only the core GL objects for hosts supplying their own assets.
pub fn init_device(width: i32, height: i32) {
    with(|d| unsafe {
        let name = glGetString(0x1f01);
        assert!(!name.is_null(), "An active OpenGL context is required");
        println!("Renderer  {}", CStr::from_ptr(name).to_string_lossy());
        glGenBuffers(1, &mut d.instances);
        glGenBuffers(1, &mut d.globals);
        #[cfg(feature = "card_occluders")]
        glGenBuffers(1, &mut d.card_boxes);
        #[cfg(feature = "card_guides")]
        glGenBuffers(1, &mut d.card_guides);
        glGenVertexArrays(1, &mut d.screen);
        d.targets[0] = Target {
            width,
            height,
            ..Target::default()
        };
    })
}
pub fn init(width: i32, height: i32) {
    #[cfg(any(feature = "textures", feature = "skies"))]
    macro_rules! asset {
        ($file:literal) => {
            include_bytes!(concat!("../assets/", $file, ".webp")).as_slice()
        };
    }
    init_device(width, height);
    #[cfg(any(feature = "textures", feature = "skies", feature = "flora"))]
    with(|d| unsafe {
        #[cfg(feature = "textures")]
        webp(
            d,
            0,
            &[
                asset!("a0"),
                asset!("a1"),
                asset!("a2"),
                asset!("a3"),
                asset!("a4"),
                asset!("a5"),
                asset!("a6"),
            ],
        );
        #[cfg(feature = "textures")]
        webp(
            d,
            1,
            &[
                asset!("n0"),
                asset!("n1"),
                asset!("n2"),
                asset!("n3"),
                asset!("n4"),
                asset!("n5"),
                asset!("n6"),
            ],
        );
        #[cfg(feature = "skies")]
        webp(d, 2, &[asset!("sky0"), asset!("sky1")]);
        #[cfg(feature = "flora")]
        {
            let atlas = crate::flora::atlas();
            array(d, 3, 512, 512, 2);
            glTexSubImage3D(
                LAYERS,
                0,
                0,
                0,
                0,
                512,
                512,
                2,
                RGBA,
                U8,
                atlas.as_ptr().cast(),
            );
            glGenerateMipmap(LAYERS);
        }
        assert_eq!(glGetError(), 0, "GL initialization");
    });
}
/// Use an explicit RGBA8 framebuffer for hidden WGL captures. An occluded
/// Win32 window does not guarantee readable pixels in its default buffer.
#[cfg(windows)]
pub fn offscreen() -> Result<(), String> {
    with(|d| {
        let target = &mut d.targets[0];
        if target.name != 0 || target.width <= 0 || target.height <= 0 {
            return Err("Initialize one output target before offscreen rendering.".into());
        }
        // SAFETY: The current context owns this output for its full lifetime.
        // Keep it independent of texture unit zero, used for material arrays.
        unsafe {
            let mut color = 0;
            glGenTextures(1, &mut color);
            glBindTexture(TEXTURE, color);
            glTexImage2D(
                TEXTURE,
                0,
                RGBA8 as i32,
                target.width,
                target.height,
                0,
                RGBA,
                U8,
                ptr::null(),
            );
            sampler(TEXTURE, NEAREST, NEAREST, EDGE, EDGE);
            glBindTexture(TEXTURE, 0);
            glGenFramebuffers(1, &mut target.name);
            glBindFramebuffer(FRAMEBUFFER, target.name);
            glFramebufferTexture2D(FRAMEBUFFER, COLOR0, TEXTURE, color, 0);
            let status = glCheckFramebufferStatus(FRAMEBUFFER);
            glBindFramebuffer(FRAMEBUFFER, 0);
            if status != 0x8cd5 || color == 0 || target.name == 0 {
                glDeleteFramebuffers(1, &target.name);
                glDeleteTextures(1, &color);
                target.name = 0;
                return Err(format!(
                    "Incomplete WGL output framebuffer (0x{status:04x})."
                ));
            }
        }
        Ok(())
    })
}

/// Forget all per-context names before releasing the owning WGL context.
#[cfg(windows)]
pub fn clear_windows_context() {
    with(|d| *d = Device::new());
    wgl::clear_current();
    #[cfg(feature = "mesh_replay")]
    replay::replay_gl::clear_current();
}

pub fn resize(w: i32, h: i32) {
    with(|d| {
        d.targets[0].width = w;
        d.targets[0].height = h;
    });
}
pub fn sync() {
    unsafe {
        glFinish();
    }
}
pub fn check() -> u32 {
    unsafe { glGetError() }
}
pub fn readback() -> (i32, i32, Vec<u8>) {
    read_target(0)
}
pub fn read_target(slot: u32) -> (i32, i32, Vec<u8>) {
    with(|d| {
        let Target {
            width,
            height,
            name,
            ..
        } = d.targets[slot as usize];
        assert!(width > 0 && height > 0 && width <= 16384 && height <= 16384);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        unsafe {
            glBindFramebuffer(FRAMEBUFFER, name);
            glReadPixels(0, 0, width, height, RGBA, U8, pixels.as_mut_ptr());
        }
        (width, height, pixels)
    })
}

pub(crate) unsafe fn program(index: u32, vs: *const u8, vlen: usize, fs: *const u8, flen: usize) {
    let p = glCreateProgram();
    let mut msg = vec![0u8; 8192];
    let mut ok = 0;
    for (stage, source, len) in [(0x8b31, vs, vlen), (0x8b30, fs, flen)] {
        let shader = glCreateShader(stage);
        let header = b"#version 330 core\n";
        let sources = [header.as_ptr().cast(), source.cast()];
        let lengths = [header.len() as i32, len as i32];
        glShaderSource(shader, 2, sources.as_ptr(), lengths.as_ptr());
        glCompileShader(shader);
        glGetShaderiv(shader, COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut used = 0;
            glGetShaderInfoLog(shader, msg.len() as i32, &mut used, msg.as_mut_ptr());
            panic!(
                "Shader {index} failed to compile: {}",
                String::from_utf8_lossy(&msg[..used as usize])
            );
        }
        glAttachShader(p, shader);
        glDeleteShader(shader);
    }
    glLinkProgram(p);
    glGetProgramiv(p, LINK_STATUS, &mut ok);
    if ok == 0 {
        let mut used = 0;
        glGetProgramInfoLog(p, msg.len() as i32, &mut used, msg.as_mut_ptr());
        panic!(
            "Program {index} failed to link: {}",
            String::from_utf8_lossy(&msg[..used as usize])
        );
    }
    glUseProgram(p);
    let idx = glGetUniformBlockIndex(p, c"Globals".as_ptr());
    if idx != u32::MAX {
        glUniformBlockBinding(p, idx, 0);
    }
    #[cfg(feature = "card_occluders")]
    {
        let idx = glGetUniformBlockIndex(p, c"CardBoxes".as_ptr());
        if idx != u32::MAX {
            glUniformBlockBinding(p, idx, 1);
        }
    }
    #[cfg(feature = "card_guides")]
    {
        let idx = glGetUniformBlockIndex(p, c"CardGuides".as_ptr());
        if idx != u32::MAX {
            glUniformBlockBinding(p, idx, 2);
        }
    }
    let mut prog = Program {
        name: p,
        param: glGetUniformLocation(p, c"uPass".as_ptr()),
        inputs: vec![],
    };
    for slot in 0..TARGET_COUNT {
        let name = format!("t{slot}\0");
        let loc = glGetUniformLocation(p, name.as_ptr().cast());
        if loc >= 0 {
            glUniform1i(loc, prog.inputs.len() as i32);
            prog.inputs.push(slot);
        }
    }
    with(|d| d.programs[index as usize] = prog);
}
pub(crate) unsafe fn mesh(id: u32, v: *const u8, vlen: usize, i: *const u32, ilen: usize) {
    let id = id as usize;
    with(|d| {
        if id >= d.meshes.len() {
            d.meshes.resize(id + 1, Geometry::default());
        }
        let m = &mut d.meshes[id];
        if m.array == 0 {
            glGenVertexArrays(1, &mut m.array);
            glGenBuffers(1, &mut m.vbo);
            glGenBuffers(1, &mut m.ebo);
            glBindVertexArray(m.array);
            glBindBuffer(ARRAY, m.vbo);
            let mut off = 0usize;
            for (a, n) in [3, 3, 2, 4].into_iter().enumerate() {
                glEnableVertexAttribArray(a as u32);
                glVertexAttribPointer(a as u32, n, FLOAT, 0, 48, off as Data);
                off += n as usize * 4;
            }
            for a in 4..9 {
                glEnableVertexAttribArray(a);
                glVertexAttribDivisor(a, 1);
            }
            m.first = u32::MAX;
        }
        glBindVertexArray(m.array);
        glBindBuffer(ARRAY, m.vbo);
        if i.is_null() {
            glBufferData(ARRAY, vlen as isize, v.cast(), DYNAMIC);
            return;
        }
        glBufferData(ARRAY, vlen as isize, v.cast(), STATIC);
        glBindBuffer(INDEX, m.ebo);
        glBufferData(INDEX, ilen as isize * 4, i.cast(), STATIC);
    });
}
pub(crate) unsafe fn release(id: u32) {
    with(|d| {
        let m = std::mem::take(&mut d.meshes[id as usize]);
        glDeleteBuffers(1, &m.vbo);
        glDeleteBuffers(1, &m.ebo);
        glDeleteVertexArrays(1, &m.array);
    });
}
pub(crate) unsafe fn target(id: u32, width: u32, height: u32, format: u32) {
    let (w, h) = (width as i32, height as i32);
    let slot = id as usize;
    with(|d| {
        let f = &mut d.targets[slot];
        if (f.width, f.height, f.format) == (w, h, format) {
            return;
        }
        if f.name != 0 {
            glDeleteFramebuffers(1, &f.name);
            #[cfg(feature = "transmission")]
            if slot == 19 && d.glass_depth != 0 {
                glDeleteRenderbuffers(1, &d.glass_depth);
                d.glass_depth = 0;
            }
            glDeleteTextures(f.count as i32, d.textures[slot..].as_ptr());
        }
        f.width = w;
        f.height = h;
        f.format = format;
        f.count = match format {
            super::G_BUFFER => 4,
            super::CAPTURE => 2,
            _ => 1,
        };
        assert!(slot + f.count <= d.textures.len());
        glGenFramebuffers(1, &mut f.name);
        glBindFramebuffer(FRAMEBUFFER, f.name);
        glGenTextures(f.count as i32, d.textures[slot..].as_mut_ptr());
        #[cfg(feature = "rect_lights")]
        let local = format == super::LOCAL_DEPTH;
        #[cfg(not(feature = "rect_lights"))]
        let local = false;
        let depth_only = format == super::SHADOW || local;
        for i in 0..f.count {
            let depth = depth_only || i == 3 || (format == super::CAPTURE && i == 1);
            let name = d.textures[slot + i];
            glBindTexture(TEXTURE, name);
            let (internal, external, ty, place) = if depth {
                (DEPTH24, 0x1902, U32, DEPTH)
            } else if format == super::G_BUFFER || format == super::COLOR8 {
                (RGBA8, RGBA, U8, COLOR0 + i as u32)
            } else {
                (RGBA16F, RGBA, FLOAT, COLOR0)
            };
            glTexImage2D(
                TEXTURE,
                0,
                internal as i32,
                w,
                h,
                0,
                external,
                ty,
                ptr::null(),
            );
            let filter = if format == super::G_BUFFER || local {
                NEAREST
            } else {
                LINEAR
            };
            sampler(TEXTURE, filter, filter, EDGE, EDGE);
            if format == super::SHADOW {
                glTexParameteri(TEXTURE, 0x884c, 0x884e);
                glTexParameteri(TEXTURE, 0x884d, 0x0203);
            }
            glFramebufferTexture2D(FRAMEBUFFER, place, TEXTURE, name, 0);
        }
        if format == super::G_BUFFER {
            #[cfg(feature = "material_layers")]
            {
                // Slots 9/25 already own depth. Keep the optional layer
                // attachment at the same independent slot as the web hosts.
                let extra = &mut d.textures[if slot == 6 { 39 } else { 40 }];
                if *extra == 0 {
                    glGenTextures(1, extra);
                }
                glBindTexture(TEXTURE, *extra);
                glTexImage2D(TEXTURE, 0, RGBA8 as i32, w, h, 0, RGBA, U8, ptr::null());
                sampler(TEXTURE, NEAREST, NEAREST, EDGE, EDGE);
                glFramebufferTexture2D(FRAMEBUFFER, COLOR0 + 3, TEXTURE, *extra, 0);
                glDrawBuffers(4, [COLOR0, COLOR0 + 1, COLOR0 + 2, COLOR0 + 3].as_ptr());
            }
            #[cfg(not(feature = "material_layers"))]
            glDrawBuffers(3, [COLOR0, COLOR0 + 1, COLOR0 + 2].as_ptr());
        }
        if depth_only {
            glDrawBuffers(1, &0);
            glReadBuffer(0);
        }
        assert_eq!(
            glCheckFramebufferStatus(FRAMEBUFFER),
            0x8cd5,
            "Incomplete target {id}"
        );
        glBindFramebuffer(FRAMEBUFFER, 0);
    });
}
#[cfg(feature = "texture_stream")]
pub(crate) unsafe fn tile_field(w: u32, h: u32, layers: u32) {
    with(|d| {
        let handle = &mut d.textures[29];
        if *handle == 0 {
            glGenTextures(1, handle);
        }
        glBindTexture(LAYERS, *handle);
        glTexImage3D(
            LAYERS,
            0,
            RGBA8 as i32,
            w as i32,
            h as i32,
            layers as i32,
            0,
            RGBA,
            U8,
            ptr::null(),
        );
        sampler(LAYERS, LINEAR, LINEAR, EDGE, EDGE);
    });
}
#[cfg(feature = "texture_stream")]
pub(crate) unsafe fn tile_upload(x: u32, y: u32, layer: u32, bytes: *const u8) {
    let edge = crate::texture_stream::STRIDE as i32;
    with(|d| {
        glBindTexture(LAYERS, d.textures[29]);
        glTexSubImage3D(
            LAYERS,
            0,
            x as i32,
            y as i32,
            layer as i32,
            edge,
            edge,
            1,
            RGBA,
            U8,
            bytes.cast(),
        );
    })
}
#[cfg(any(feature = "reflection_maps", feature = "surface_cache"))]
pub(crate) unsafe fn max_texture_size() -> u32 {
    let mut limit = 0;
    glGetIntegerv(0x0d33, &mut limit); // GL_MAX_TEXTURE_SIZE
    limit.max(0) as u32
}
#[cfg(any(
    feature = "texture_stream",
    feature = "radiance",
    feature = "reflection_maps"
))]
pub(crate) unsafe fn upload_rgba8(slot: u32, w: u32, h: u32, bytes: *const u8) {
    with(|d| {
        let slot = slot as usize;
        let f = &mut d.targets[slot];
        let tex = &mut d.textures[slot];
        if *tex == 0 {
            glGenTextures(1, tex);
        }
        glBindTexture(TEXTURE, *tex);
        if f.width != w as i32 || f.height != h as i32 {
            f.width = w as i32;
            f.height = h as i32;
            glTexImage2D(
                TEXTURE,
                0,
                RGBA8 as i32,
                f.width,
                f.height,
                0,
                RGBA,
                U8,
                bytes.cast(),
            );
            let filter = if cfg!(feature = "reflection_maps") && slot == 44 {
                LINEAR
            } else {
                NEAREST
            };
            sampler(TEXTURE, filter, filter, EDGE, EDGE);
        } else {
            glTexSubImage2D(TEXTURE, 0, 0, 0, f.width, f.height, RGBA, U8, bytes.cast());
        }
    })
}
#[cfg(feature = "card_occluders")]
pub(crate) unsafe fn card_boxes(bytes: *const u8, size: usize) {
    with(|d| {
        glBindBuffer(UNIFORM, d.card_boxes);
        glBufferData(UNIFORM, size as isize, bytes.cast(), DYNAMIC);
        glBindBufferBase(UNIFORM, 1, d.card_boxes);
    });
}
#[cfg(feature = "card_guides")]
pub(crate) unsafe fn card_guides(bytes: *const u8, size: usize) {
    with(|d| {
        glBindBuffer(UNIFORM, d.card_guides);
        glBufferData(UNIFORM, size as isize, bytes.cast(), DYNAMIC);
        glBindBufferBase(UNIFORM, 2, d.card_guides);
    });
}
pub(crate) unsafe fn submit(global: *const u8, bytes: usize, instances: *const u8, size: usize) {
    with(|d| {
        glBindBuffer(UNIFORM, d.globals);
        glBufferData(UNIFORM, bytes as isize, global.cast(), DYNAMIC);
        glBindBufferBase(UNIFORM, 0, d.globals);
        glBindBuffer(ARRAY, d.instances);
        glBufferData(ARRAY, size as isize, instances.cast(), DYNAMIC);
    });
}
// The composed HDR target is already bound for both reading and drawing.
// Only change the draw binding for the copy, then shade into the original.
#[cfg(feature = "transmission")]
unsafe fn copy_for_glass(d: &mut Device, target: Target) {
    let copy = d.targets[45];
    let (w, h) = (target.width, target.height);
    assert_eq!((w, h), (copy.width, copy.height), "Glass copy size");
    assert!(copy.name != 0 && copy.name != target.name);
    if d.glass_depth == 0 {
        glGenRenderbuffers(1, &mut d.glass_depth);
        glBindRenderbuffer(RENDERBUFFER, d.glass_depth);
        glRenderbufferStorage(RENDERBUFFER, DEPTH24, w, h);
        glFramebufferRenderbuffer(FRAMEBUFFER, DEPTH, RENDERBUFFER, d.glass_depth);
        glBindRenderbuffer(RENDERBUFFER, 0);
        assert_eq!(glCheckFramebufferStatus(FRAMEBUFFER), 0x8cd5, "Glass depth");
    }
    glDisable(0x0c11); // GL_SCISSOR_TEST
    glBindFramebuffer(DRAW_FRAMEBUFFER, copy.name);
    glBlitFramebuffer(0, 0, w, h, 0, 0, w, h, 0x4000, NEAREST as u32);
    glBindFramebuffer(DRAW_FRAMEBUFFER, target.name);
    glDepthMask(1);
    glDisable(0x0be2); // GL_BLEND
    glDisable(0x0b44); // GL_CULL_FACE
}

pub(crate) unsafe fn pass(shader: u32, target: u32, flags: u32, x: f32, y: f32, z: f32, w: f32) {
    with(|d| {
        let f = d.targets[target as usize];
        glBindFramebuffer(FRAMEBUFFER, f.name);
        #[cfg(feature = "transmission")]
        let flags = if flags & super::GLASS_COPY != 0 {
            debug_assert_eq!(target, 19);
            copy_for_glass(d, f);
            flags | super::DEPTH_ONLY
        } else {
            flags
        };
        glViewport(0, 0, f.width, f.height);
        #[cfg(feature = "radiosity")]
        if shader == 23 {
            glViewport(0, y as i32, f.width, z as i32);
        }
        #[cfg(feature = "shadow_pages")]
        if target == 27 {
            let tile = x as i32 - 2;
            let side = w as i32;
            let (left, bottom) = (tile % 8 * side, tile / 8 * side);
            glViewport(left, bottom, side, side);
            glEnable(0x0C11); // GL_SCISSOR_TEST protects other cached pages.
            glScissor(left, bottom, side, side);
        }
        #[cfg(feature = "probes")]
        if target == 31 {
            let face = x as i32;
            let side = f.width / 3;
            let (left, bottom) = (face % 3 * side, face / 3 * side);
            glViewport(left, bottom, side, side);
            glEnable(0x0C11);
            glScissor(left, bottom, side, side);
        }
        let p = &d.programs[shader as usize];
        glUseProgram(p.name);
        glUniform4f(p.param, x, y, z, w);
        for (i, &input) in p.inputs.iter().enumerate() {
            let mut slot = if input == 30 { x as usize } else { input };
            #[cfg(feature = "radiosity")]
            if input == 59 {
                slot = x as usize;
            }
            if flags & super::MIRROR != 0 && (6..=9).contains(&slot) {
                slot += 16;
            }
            #[cfg(feature = "material_layers")]
            if flags & super::MIRROR != 0 && slot == 39 {
                slot = 40;
            }
            glActiveTexture(0x84c0 + i as u32);
            #[cfg(feature = "rect_lights")]
            if target == 43 && slot == 43 {
                glBindTexture(TEXTURE, 0);
                continue;
            }
            glBindTexture(
                if slot < 4 || slot == 29 {
                    LAYERS
                } else {
                    TEXTURE
                },
                d.textures[slot],
            );
        }
        if flags & super::GEOMETRY != 0 {
            glEnable(DEPTH_TEST);
            #[cfg(feature = "rect_lights")]
            if target == 43 {
                // Light indices and shadow tile indices are independent.
                let tile = y as i32;
                let side = z as i32;
                let (left, bottom) = (tile % 4 * side, tile / 4 * side);
                glViewport(left, bottom, side, side);
                glEnable(0x0C11);
                glScissor(left, bottom, side, side);
            }
            if flags & super::PRESERVE == 0 {
                glClear(if flags & super::DEPTH_ONLY != 0 {
                    0x100
                } else {
                    0x4100
                });
            }
            #[cfg(any(feature = "shadow_pages", feature = "probes"))]
            if target == 27 || target == 31 {
                glDisable(0x0C11);
            }
            #[cfg(feature = "rect_lights")]
            if target == 43 {
                glDisable(0x0C11);
            }
        } else {
            glDisable(DEPTH_TEST);
            glBindVertexArray(d.screen);
            if flags & super::PROCEDURAL != 0 {
                glDisable(0x0bd0); // GL_DITHER
                glDisable(0x0be2); // GL_BLEND
                glDisable(0x0b44); // GL_CULL_FACE
                glClearColor(0., 0., 0., 1.);
                glClear(0x4000);
                for i in 0..z as i32 {
                    glDrawArraysInstanced(4, i * x as i32 * y as i32, x as i32, y as i32);
                }
                glClearColor(0., 0., 0., 0.);
                glEnable(0x0bd0);
            } else if flags & super::BLEND != 0 {
                glEnable(0x0be2);
                glBlendFuncSeparate(1, 1, 0, 1);
                glDrawArrays(4, 0, x as i32);
                glDisable(0x0be2);
            } else {
                glDrawArrays(4, 0, 3);
            }
        }
    });
}
pub(crate) unsafe fn draws(ptr: *const u32, count: usize) {
    let list = std::slice::from_raw_parts(ptr.cast::<super::Draw>(), count);
    with(|d| {
        for cmd in list {
            let m = &mut d.meshes[cmd.geometry as usize];
            glBindVertexArray(m.array);
            if m.first != cmd.first {
                for a in 0..5 {
                    let offset = 80 * cmd.first + 16 * a;
                    glVertexAttribPointer(4 + a, 4, FLOAT, 0, 80, offset as usize as Data);
                }
                m.first = cmd.first;
            }
            glDrawElementsInstanced(
                4,
                cmd.indices as i32,
                U32,
                (cmd.offset as usize * 4) as Data,
                cmd.count as i32,
            );
        }
    });
}
pub(crate) unsafe fn finish() {}

#[cfg(feature = "mesh_replay")]
#[path = "replay.rs"]
pub mod replay;
