//! Little-endian primitives shared by the engine's private field adapters.
//! No casts of byte slices to typed memory or platform-sized fields.
use crate::{
    math::{v, Quat, V3},
    scene::{Camera, PARTITION_LIMIT},
};

pub(crate) type Result<T> = std::result::Result<T, String>;
pub(crate) const MAX_CLOCK: f32 = 1.0e8;
pub(crate) const MAX_POSITION: f32 = PARTITION_LIMIT + 4096.;

pub(crate) fn require(ok: bool, message: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}
pub(crate) fn valid_q(q: Quat) -> bool {
    (0.999..=1.001).contains(&(q.xyz.len2() + q.w * q.w))
}
pub(crate) fn within(x: V3, extent: f32) -> bool {
    x.finite() && x.abs().max_component() <= extent
}

#[derive(Default)]
pub(crate) struct Writer(pub Vec<u8>);
impl Writer {
    pub fn word(&mut self, n: u32) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    pub fn tag(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    pub fn bool(&mut self, b: bool) {
        self.word(u32::from(b));
    }
    pub fn scalar(&mut self, n: f32) {
        self.word(n.to_bits());
    }
    pub fn vec(&mut self, p: V3) {
        for n in p.array() {
            self.scalar(n);
        }
    }
    pub fn quat(&mut self, q: Quat) {
        self.vec(q.xyz);
        self.scalar(q.w);
    }
    pub fn camera(&mut self, c: Camera) {
        for n in c.encode() {
            self.scalar(n);
        }
    }
    pub fn instant(&mut self, time: Option<f32>) -> Result<()> {
        if let Some(t) = time {
            require(
                (0.0..=MAX_CLOCK).contains(&t),
                "invalid checkpoint timestamp",
            )?;
            self.scalar(t);
        } else {
            self.scalar(-1.);
        }
        Ok(())
    }
}

pub(crate) struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n).ok_or("truncated checkpoint")?;
        self.0 = rest;
        Ok(part)
    }
    pub fn end(self) -> Result<()> {
        require(self.0.is_empty(), "unexpected checkpoint data")
    }
    pub fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn tag(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn count(&mut self, limit: usize) -> Result<usize> {
        let n = self.word()? as usize;
        require(n <= limit, "checkpoint count exceeds limit")?;
        Ok(n)
    }
    pub fn bool(&mut self) -> Result<bool> {
        match self.word()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("invalid checkpoint flag".into()),
        }
    }
    pub fn scalar(&mut self) -> Result<f32> {
        let n = f32::from_bits(self.word()?);
        require(n.is_finite(), "nonfinite checkpoint value")?;
        Ok(n)
    }
    pub fn vec(&mut self) -> Result<V3> {
        Ok(v(self.scalar()?, self.scalar()?, self.scalar()?))
    }
    pub fn quat(&mut self) -> Result<Quat> {
        let q = Quat {
            xyz: self.vec()?,
            w: self.scalar()?,
        };
        require(valid_q(q), "invalid checkpoint rotation")?;
        Ok(q)
    }
    pub fn camera(&mut self) -> Result<Camera> {
        Ok(Camera {
            pos: self.vec()?,
            yaw: self.scalar()?,
            pitch: self.scalar()?,
            fov: self.scalar()?,
        })
    }
    pub fn instant(&mut self) -> Result<Option<f32>> {
        let t = self.scalar()?;
        if t == -1. {
            return Ok(None);
        }
        require(
            (0.0..=MAX_CLOCK).contains(&t),
            "invalid checkpoint timestamp",
        )?;
        Ok(Some(t))
    }
}

// Stable FNV-1a identifier for level recipes and collider layouts. For
// accidental mismatches only. Every game field is also checked separately.
pub(crate) struct Tag(pub u64);
impl Default for Tag {
    fn default() -> Self {
        Self(0xcbf29ce484222325)
    }
}
impl Tag {
    pub fn word(&mut self, n: u32) {
        for byte in n.to_le_bytes() {
            self.0 = (self.0 ^ byte as u64).wrapping_mul(0x100000001b3);
        }
    }
    pub fn scalar(&mut self, n: f32) {
        self.word(n.to_bits());
    }
    pub fn tag(&mut self, n: u64) {
        self.word(n as u32);
        self.word((n >> 32) as u32);
    }
    pub fn vec(&mut self, p: V3) {
        for n in p.array() {
            self.scalar(n);
        }
    }
    pub fn quat(&mut self, q: Quat) {
        self.vec(q.xyz);
        self.scalar(q.w);
    }
}

// CRC-32C, skipping the checksum slot itself at offset 12.
const TABLE: [u32; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut n = i as u32;
        let mut j = 0;
        while j < 8 {
            n = (n >> 1) ^ if n & 1 == 1 { 0x82f63b78 } else { 0 };
            j += 1;
        }
        t[i] = n;
        i += 1;
    }
    t
};
pub(super) fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes[..12].iter().chain(&bytes[16..]) {
        crc = (crc >> 8) ^ TABLE[(b ^ crc as u8) as usize];
    }
    !crc
}
