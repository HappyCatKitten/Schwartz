//! Validate a typed strided window into the embedded binary buffer once, before
//! the decoder touches any elements. No copies, alignment casts or unsafe reads.
use super::{json::Value, Load, MAX_INDICES, MAX_VERTICES};

#[derive(Clone, Copy)]
pub(super) struct Accessor<'a> {
    data: &'a [u8],
    pub count: usize,
    stride: usize,
    width: usize,
    packed: usize,
    #[cfg(feature = "animation")]
    signed: bool,
}

impl<'a> Accessor<'a> {
    pub fn new(root: &Value, bin: &'a [u8], index: usize, semantic: &str) -> Load<Self> {
        let field = root.item("accessors", index)?;
        if field.get("sparse")?.is_some() {
            return Err("sparse accessors are unsupported".into());
        }
        let shape = field.required("type")?.text()?;
        let component = field.required("componentType")?.index()?;
        let normalized = field.get("normalized")?.map_or(Ok(false), Value::boolean)?;
        let components = match (semantic, shape, component, normalized) {
            ("POSITION" | "NORMAL", "VEC3", 5126, false) => 3,
            ("TEXCOORD_0", "VEC2", 5126, false) | ("TEXCOORD_0", "VEC2", 5121 | 5123, true) => 2,
            ("COLOR_0", "VEC3" | "VEC4", 5126, false)
            | ("COLOR_0", "VEC3" | "VEC4", 5121 | 5123, true) => {
                if shape == "VEC3" {
                    3
                } else {
                    4
                }
            }
            ("indices", "SCALAR", 5121 | 5123 | 5125, false) => 1,
            #[cfg(feature = "animation")]
            ("JOINTS_0", "VEC4", 5121 | 5123, false)
            | ("WEIGHTS_0" | "rotation", "VEC4", 5121 | 5123, true)
            | ("rotation", "VEC4", 5120 | 5122, true)
            | ("WEIGHTS_0" | "rotation", "VEC4", 5126, false) => 4,
            #[cfg(feature = "animation")]
            ("inverseBindMatrices", "MAT4", 5126, false) => 16,
            #[cfg(feature = "animation")]
            ("translation" | "scale", "VEC3", 5126, false) => 3,
            #[cfg(feature = "animation")]
            ("key time", "SCALAR", 5126, false) => 1,
            _ => return Err(format!("unsupported {semantic} accessor format")),
        };
        let width = match component {
            5120 | 5121 => 1, // BYTE
            5122 | 5123 => 2, // SHORT
            _ => 4,           // FLOAT or UNSIGNED_INT
        };
        let packed = width * components;
        let count = field.required("count")?.index()?;
        let limit = if semantic == "indices" {
            MAX_INDICES
        } else {
            MAX_VERTICES
        };
        if count == 0 || count > limit {
            return Err(format!("invalid {semantic} count {count}"));
        }

        let view = root.item("bufferViews", field.required("bufferView")?.index()?)?;
        if let Some(extensions) = view.get("extensions")? {
            for name in ["EXT_meshopt_compression", "KHR_meshopt_compression"] {
                if extensions.get(name)?.is_some() {
                    return Err(format!("unsupported {name}, export uncompressed geometry"));
                }
            }
        }
        if view.required("buffer")?.index()? != 0 {
            return Err("expected the embedded buffer".into());
        }
        let start = view.index_or("byteOffset", 0)?;
        let length = view.required("byteLength")?.index()?;
        let offset = field.index_or("byteOffset", 0)?;
        let data = bin
            .get(start..)
            .and_then(|tail| tail.get(..length))
            .and_then(|view| view.get(offset..))
            .ok_or("buffer view or accessor offset out of range")?;
        if start % width != 0 || offset % width != 0 {
            return Err("misaligned accessor".into());
        }
        let stride = if let Some(step) = view.get("byteStride")? {
            let step = step.index()?;
            if !(4..=252).contains(&step) || step % 4 != 0 || step < packed {
                return Err("invalid buffer view stride".into());
            }
            step
        } else {
            packed
        };
        // Input limits bound this sum even on wasm32 (6,000,000 x 252).
        if (count - 1) * stride + packed > data.len() {
            return Err(format!("{semantic} accessor exceeds its buffer view"));
        }
        Ok(Self {
            data,
            count,
            stride,
            width,
            packed,
            #[cfg(feature = "animation")]
            signed: matches!(component, 5120 | 5122),
        })
    }

    fn element(self, i: usize) -> &'a [u8] {
        let start = i * self.stride;
        &self.data[start..start + self.packed]
    }

    pub fn index(self, i: usize) -> usize {
        let b = self.element(i);
        match self.width {
            1 => b[0] as usize,
            2 => u16::from_le_bytes([b[0], b[1]]) as usize,
            _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
        }
    }

    pub fn values(self, i: usize) -> Load<[f32; 4]> {
        let mut result = [0.; 4];
        for (out, b) in result
            .iter_mut()
            .zip(self.element(i).chunks_exact(self.width))
        {
            *out = match self.width {
                #[cfg(feature = "animation")]
                1 if self.signed => ((b[0] as i8) as f32 / 127.).max(-1.),
                #[cfg(feature = "animation")]
                2 if self.signed => (i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.).max(-1.),
                1 => b[0] as f32 / 255.,
                2 => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            };
            if !out.is_finite() {
                return Err("non-finite vertex attribute".into());
            }
        }
        Ok(result)
    }

    #[cfg(feature = "animation")]
    pub fn joints(self, i: usize) -> [usize; 4] {
        let b = self.element(i);
        std::array::from_fn(|k| match self.width {
            1 => b[k] as usize,
            _ => u16::from_le_bytes([b[k * 2], b[k * 2 + 1]]) as usize,
        })
    }

    #[cfg(feature = "animation")]
    pub fn matrix(self, i: usize) -> crate::math::M4 {
        let data = self.element(i).as_chunks::<4>().0;
        crate::math::M4(std::array::from_fn(|k| f32::from_le_bytes(data[k])))
    }
}
