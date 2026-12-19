//! Sparse, pack-specific gameplay state. Data is independent of residency.
use super::{codec::*, Stream, MAX_OVERRIDES};
use crate::scene::{Actor, Surface, HIDDEN};
use std::collections::BTreeMap;

const MAGIC: &[u8; 8] = b"SCSTAT\0\x01";
const HEADER: usize = 24;
const ROW: usize = 40;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Override {
    /// None preserves the authored visibility, including authored hidden actors.
    pub hidden: Option<bool>,
    pub material: Option<Surface>,
}
impl Override {
    pub(super) fn apply(self, a: &mut Actor) {
        if let Some(hide) = self.hidden {
            if hide {
                a.flags |= HIDDEN
            } else {
                a.flags &= !HIDDEN
            }
        }
        if let Some(mat) = self.material {
            a.mat = mat
        }
    }
}
pub(super) type Changes = BTreeMap<(u32, u32), Override>;
impl Stream {
    fn check_key(&self, cell: u32, local: u32) -> Result<(), String> {
        if local == 0 || self.catalog().cell(cell).is_none_or(|c| local > c.actors) {
            return Err("Unknown partition actor reference".into());
        }
        Ok(())
    }
    pub fn get_override(&self, cell: u32, local: u32) -> Option<Override> {
        self.changes.get(&(cell, local)).copied()
    }
    pub fn overrides(&self) -> impl Iterator<Item = (u32, u32, Override)> + '_ {
        self.changes
            .iter()
            .map(|(&(cell, id), &edit)| (cell, id, edit))
    }
    /// Replace a sparse record. An empty edit removes the entry.
    pub fn set_override(&mut self, cell: u32, local: u32, edit: Override) -> Result<bool, String> {
        self.check_key(cell, local)?;
        if let Some(mat) = edit.material {
            check_material(mat)?
        }
        let current = self.get_override(cell, local);
        if current.unwrap_or_default() == edit {
            return Ok(false);
        }
        if edit == Override::default() {
            self.changes.remove(&(cell, local));
        } else {
            if current.is_none() && self.changes.len() >= MAX_OVERRIDES {
                return Err("Too many partition overrides".into());
            }
            self.changes.insert((cell, local), edit);
        }
        self.changed(Some(cell));
        Ok(true)
    }
    pub fn set_hidden(&mut self, cell: u32, local: u32, hidden: bool) -> Result<bool, String> {
        self.set_override(
            cell,
            local,
            Override {
                hidden: Some(hidden),
                ..self.get_override(cell, local).unwrap_or_default()
            },
        )
    }
    pub fn set_material(&mut self, cell: u32, local: u32, mat: Surface) -> Result<bool, String> {
        self.set_override(
            cell,
            local,
            Override {
                material: Some(mat),
                ..self.get_override(cell, local).unwrap_or_default()
            },
        )
    }
    pub fn clear_override(&mut self, cell: u32, local: u32) -> Result<bool, String> {
        self.set_override(cell, local, Override::default())
    }
    pub fn clear_state(&mut self) {
        if !self.changes.is_empty() {
            self.changes.clear();
            self.changed(None)
        }
    }
    /// Save only edited records, in deterministic (cell,local) order.
    pub fn save_state(&self) -> Vec<u8> {
        let len = HEADER + self.changes.len() * ROW;
        let mut bytes = vec![0; len];
        bytes[..8].copy_from_slice(MAGIC);
        put(&mut bytes, 8, self.catalog().fingerprint());
        put(&mut bytes, 12, self.changes.len() as u32);
        put(&mut bytes, 16, len as u32);
        for ((cell, id, edit), row) in self
            .overrides()
            .zip(bytes[HEADER..].as_chunks_mut::<ROW>().0)
        {
            put(row, 0, cell);
            put(row, 4, id);
            let flags = match edit.hidden {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            };
            put(row, 8, flags | if edit.material.is_some() { 4 } else { 0 });
            if let Some(mat) = edit.material {
                put_vec3(row, 12, mat.color);
                put(row, 24, mat.rough.to_bits());
                put(row, 28, mat.metal.to_bits());
                put(row, 32, mat.glow.to_bits());
                put(row, 36, mat.texture as u32);
            }
        }
        let crc = excluding(&bytes, 20);
        put(&mut bytes, 20, crc);
        bytes
    }
    /// Validate the complete save before replacing any existing overrides.
    pub fn restore_state(&mut self, data: &[u8]) -> Result<(), String> {
        if data.len() < HEADER
            || &data[..8] != MAGIC
            || u32_at(data, 8) != self.catalog().fingerprint()
        {
            return Err("Unsupported save or wrong partition".into());
        }
        let n = u32_at(data, 12) as usize;
        if n > MAX_OVERRIDES
            || data.len() != HEADER + n * ROW
            || data.len() != u32_at(data, 16) as usize
            || excluding(data, 20) != u32_at(data, 20)
        {
            return Err("Invalid partition save length or checksum".into());
        }
        let mut changes = Changes::new();
        for row in data[HEADER..].as_chunks::<ROW>().0 {
            let cell = u32_at(row, 0);
            let local = u32_at(row, 4);
            self.check_key(cell, local)?;
            let flags = u32_at(row, 8);
            if !matches!(flags, 1 | 2 | 4 | 5 | 6)
                || changes
                    .last_key_value()
                    .is_some_and(|(&key, _)| key >= (cell, local))
            {
                return Err("Invalid, duplicate or unordered partition save record".into());
            }
            let hidden = match flags & 3 {
                1 => Some(false),
                2 => Some(true),
                _ => None,
            };
            let material = if flags & 4 != 0 {
                let m = Surface {
                    color: vec3(row, 12),
                    rough: scalar(row, 24),
                    metal: scalar(row, 28),
                    glow: scalar(row, 32),
                    texture: u32_at(row, 36) as i32,
                };
                check_material(m)?;
                Some(m)
            } else {
                if row[12..].iter().any(|&v| v != 0) {
                    return Err("Unknown partition save fields".into());
                }
                None
            };
            changes.insert((cell, local), Override { hidden, material });
        }
        if self.changes != changes {
            self.changes = changes;
            self.changed(None);
        }
        Ok(())
    }
}
