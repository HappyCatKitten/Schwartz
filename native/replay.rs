//! Optional desktop backend for replaying captured indexed geometry against a
//! fixed RGBA8 + D32F/S8 target. Requires GL 4.5 or ARB_clip_control.
use super::*;
use std::marker::PhantomData;
use std::rc::Rc;

gl_api!(replay_gl {
    fn glClipControl(origin: u32, depth: u32);
    fn glDepthFunc(mode: u32);
    fn glClearDepth(depth: f64);
    fn glClearStencil(value: i32);
    fn glGenRenderbuffers(n: i32, ids: *mut Id);
    fn glBindRenderbuffer(kind: u32, id: Id);
    fn glRenderbufferStorage(kind: u32, format: u32, w: i32, h: i32);
    fn glFramebufferRenderbuffer(target: u32, place: u32, kind: u32, id: Id);
    fn glDeleteRenderbuffers(n: i32, ids: *const Id);
    fn glGenQueries(n: i32, ids: *mut Id);
    fn glBeginQuery(target: u32, id: Id);
    fn glEndQuery(target: u32);
    fn glGetQueryObjectuiv(id: Id, field: u32, value: *mut u32);
    fn glDeleteQueries(n: i32, ids: *const Id);
});

const RENDERBUFFER: u32 = 0x8d41;
const DEPTH_STENCIL_ATTACHMENT: u32 = 0x821a;
const DEPTH32F_STENCIL8: u32 = 0x8cad;
const SAMPLES_PASSED: u32 = 0x8914;

/// Four consecutive vec4 attributes per vertex. Locations 0 through 3 are
/// clip position, world position plus roughness, normal plus metallic, and
/// albedo plus emission. Owns the depth buffer and two geometry buffers.
/// Drop before destroying the GL context on this thread.
pub struct Replay {
    program: Id,
    target: Id,
    depth: Id,
    mesh: Geometry,
    count: i32,
    _thread: PhantomData<Rc<()>>,
}
impl Replay {
    pub fn new(program: Id, target: Id, vertices: &[u8], indices: &[u8]) -> Result<Self, String> {
        #[cfg(windows)]
        replay_gl::load_current()?;
        let n = vertices.len() / 64;
        if vertices.is_empty()
            || !vertices.len().is_multiple_of(64)
            || indices.is_empty()
            || !indices.len().is_multiple_of(12)
            || vertices.len() > 1 << 30
            || indices.len() > 1 << 30
        {
            return Err("Invalid mesh layout".into());
        }
        if indices
            .as_chunks::<4>()
            .0
            .iter()
            .any(|b| u32::from_ne_bytes(*b) as usize >= n)
        {
            return Err("Mesh index out of bounds".into());
        }
        let info = with(|d| {
            let pipeline = d.programs.get(program as usize)?;
            let info = d.targets.get(target as usize)?;
            (pipeline.name != 0 && info.format == super::super::COLOR8 && info.name != 0)
                .then_some(*info)
        })
        .ok_or("Initialize a shader and a color target first")?;
        let mut result = Self {
            program,
            target,
            depth: 0,
            mesh: Geometry::default(),
            count: (indices.len() / 4) as i32,
            _thread: PhantomData,
        };
        // SAFETY: Vertex and index lengths, index bounds and strides were
        // validated above. GL copies these slices before either is released.
        unsafe {
            glBindFramebuffer(FRAMEBUFFER, info.name);
            glGenRenderbuffers(1, &mut result.depth);
            glBindRenderbuffer(RENDERBUFFER, result.depth);
            glRenderbufferStorage(RENDERBUFFER, DEPTH32F_STENCIL8, info.width, info.height);
            glFramebufferRenderbuffer(
                FRAMEBUFFER,
                DEPTH_STENCIL_ATTACHMENT,
                RENDERBUFFER,
                result.depth,
            );
            if glCheckFramebufferStatus(FRAMEBUFFER) != 0x8cd5 {
                return Err("Incomplete replay framebuffer".into());
            }
            let mesh = &mut result.mesh;
            glGenVertexArrays(1, &mut mesh.array);
            glGenBuffers(1, &mut mesh.vbo);
            glGenBuffers(1, &mut mesh.ebo);
            glBindVertexArray(mesh.array);
            glBindBuffer(ARRAY, mesh.vbo);
            glBufferData(
                ARRAY,
                vertices.len() as isize,
                vertices.as_ptr().cast(),
                STATIC,
            );
            glBindBuffer(INDEX, mesh.ebo);
            glBufferData(
                INDEX,
                indices.len() as isize,
                indices.as_ptr().cast(),
                STATIC,
            );
            for slot in 0..4 {
                glEnableVertexAttribArray(slot);
                glVertexAttribPointer(slot, 4, FLOAT, 0, 64, (slot as usize * 16) as Data);
            }
            glClipControl(0x8ca2, 0x935f); // upper left, zero to one
            glDepthFunc(0x0201); // less
            glClearDepth(1.);
            glClearStencil(0);
            glClearColor(0., 0., 0., 1.);
            for flag in [0x0bd0, 0x0be2, 0x0b44, 0x0b90] {
                glDisable(flag);
            }
            let err = glGetError();
            if err != 0 {
                return Err(format!(
                    "OpenGL replay setup failed ({err:#x}). Check ARB_clip_control."
                ));
            }
        }
        Ok(result)
    }
    pub fn draw(&self) {
        super::super::pass(
            self.program,
            self.target,
            super::super::GEOMETRY | super::super::PRESERVE,
            [0.; 4],
        );
        unsafe {
            glClear(0x4500); // color, depth and stencil
            glBindVertexArray(self.mesh.array);
            glDrawElementsInstanced(4, self.count, U32, ptr::null(), 1);
        }
    }
    /// Run separately from benchmark timings.
    pub fn passing_samples(&self) -> u32 {
        let (mut id, mut samples) = (0, 0);
        unsafe {
            glGenQueries(1, &mut id);
            glBeginQuery(SAMPLES_PASSED, id);
            self.draw();
            glEndQuery(SAMPLES_PASSED);
            glGetQueryObjectuiv(id, 0x8866, &mut samples);
            glDeleteQueries(1, &id);
        }
        samples
    }
}
impl Drop for Replay {
    fn drop(&mut self) {
        unsafe {
            glDeleteRenderbuffers(1, &self.depth);
            glDeleteVertexArrays(1, &self.mesh.array);
            glDeleteBuffers(1, &self.mesh.vbo);
            glDeleteBuffers(1, &self.mesh.ebo);
            glClipControl(0x8ca1, 0x935e);
            glClearColor(0., 0., 0., 0.);
            glEnable(0x0bd0);
        }
    }
}
