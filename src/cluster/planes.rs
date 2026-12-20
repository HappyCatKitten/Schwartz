//! An independently decodable, bit-exact transform for compressed streams.
//! Store deltas in little-endian byte planes so the high, low-entropy bytes
//! meet each other inside a small compression window. Every predictor is
//! confined to this page. The decoder uses only its final vertex/index arrays.
use super::{
    codec::{components, put, read, width, FIELDS, FIELD_HEADER},
    Error, Mesh,
};
use std::collections::HashMap;

// A quiet NaN is impossible as the first coordinate in a legacy lossless page.
pub(super) const MARKER: u32 = 0x7fc1_c002;
const SHARED_POSITIONS: u8 = 1;
const NORMAL_PREDICTOR: u8 = 2;
const ESCAPE: u8 = 255;
const BAD: Error = Error("invalid SCMESH byte planes");
type Record = [u32; FIELDS];

fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8], Error> {
    let (data, rest) = input.split_at_checked(n).ok_or(BAD)?;
    *input = rest;
    Ok(data)
}

// Both vertex history and position references are bounded by 3 × 65,536.
// Reject overlong and unterminated codes before using any decoded offset.
fn distance(input: &mut &[u8]) -> Result<usize, Error> {
    let mut value = 0;
    for shift in [0, 7, 14] {
        let (&b, rest) = input.split_first().ok_or(BAD)?;
        *input = rest;
        value |= usize::from(b & 127) << shift;
        if b < 128 {
            return if shift != 0 && b == 0 {
                Err(BAD)
            } else {
                Ok(value)
            };
        }
    }
    Err(BAD)
}

fn write_distance(out: &mut Vec<u8>, mut x: usize) {
    while x >= 128 {
        out.push(x as u8 | 128);
        x >>= 7;
    }
    out.push(x as u8);
}

// Each descriptor holds a first value, count of shared low bits and count of
// byte planes. A constant uses just its descriptor. No float arithmetic here.
fn field(page: &mut Vec<u8>, j: usize, mut values: impl Iterator<Item = u32>) {
    let descriptor = 8 + 6 * j;
    let mut previous = values.next().unwrap();
    put(page, descriptor, previous);
    let mut changes = 0;
    let mut delta: Vec<_> = values
        .map(|v| {
            let d = v.wrapping_sub(previous);
            previous = v;
            changes |= d;
            d
        })
        .collect();
    if changes == 0 {
        return;
    }
    let shift = changes.trailing_zeros();
    let mut used = 0;
    for d in &mut delta {
        let signed = (*d as i32) >> shift;
        *d = ((signed as u32) << 1) ^ ((signed >> 31) as u32);
        used |= *d;
    }
    let count = width(used).div_ceil(8);
    page[descriptor + 4] = shift as u8;
    page[descriptor + 5] = count as u8;
    for plane in 0..count {
        page.extend(delta.iter().map(|d| (d >> (8 * plane)) as u8));
    }
}

fn read_field(header: &[u8], input: &mut &[u8], j: usize, out: &mut [Record]) -> Result<(), Error> {
    let descriptor = 8 + 6 * j;
    let mut prev = read(header, descriptor);
    let shift = u32::from(header[descriptor + 4]);
    let planes = usize::from(header[descriptor + 5]);
    if shift >= 32 || planes > 4 || (planes == 0 && shift != 0) {
        return Err(BAD);
    }
    if planes == 0 {
        for v in out {
            v[j] = prev;
        }
        return Ok(());
    }
    let (first, rest) = out.split_first_mut().ok_or(BAD)?;
    first[j] = prev;
    let n = rest.len();
    let data = take(input, n * planes)?;
    let mut used = 0u32;
    for (i, v) in rest.iter_mut().enumerate() {
        let mut d = u32::from(data[i]);
        if planes > 1 {
            d |= u32::from(data[n + i]) << 8;
        }
        if planes > 2 {
            d |= u32::from(data[2 * n + i]) << 16;
        }
        if planes > 3 {
            d |= u32::from(data[3 * n + i]) << 24;
        }
        used |= d;
        let delta = (d >> 1) ^ 0u32.wrapping_sub(d & 1);
        prev = prev.wrapping_add(delta << shift);
        v[j] = prev;
    }
    if width(used) + shift > 32 || width(used).div_ceil(8) as usize != planes {
        return Err(BAD);
    }
    Ok(())
}

// Many imported normals came from normalized signed byte triples. This is a
// predictor only. Encode the exact bit difference or store all three floats.
// The integer dot product and f64 square root/division are identical in Wasm.
fn predict(q: [i8; 3]) -> [u32; 3] {
    let [x, y, z] = q.map(i32::from);
    let length = f64::from((x * x + y * y + z * z).max(1)).sqrt();
    q.map(|v| ((f64::from(v) / length) as f32).to_bits())
}

fn predict_normal(v: &Record) -> Option<([i8; 3], u8)> {
    let n = [v[3], v[4], v[5]].map(f32::from_bits);
    'candidate: for scale in [127., 126.5, 127.5, 126., 128.] {
        let q = n.map(|x| (x * scale).round() as i8);
        if q.contains(&i8::MIN) {
            continue;
        }
        let p = predict(q);
        let mut tag = 0;
        for j in 0..3 {
            tag |= match v[j + 3].wrapping_sub(p[j]) {
                0 => 0,
                1 => 1,
                u32::MAX => 2,
                _ => continue 'candidate,
            } << (2 * j);
        }
        return Some((q, tag));
    }
    None
}

fn normals(values: &[Record]) -> Vec<u8> {
    let n = values.len();
    let mut block = vec![0; 4 * n];
    for (i, v) in values.iter().enumerate() {
        if let Some((q, tag)) = predict_normal(v) {
            for j in 0..3 {
                block[n * j + i] = q[j] as u8;
            }
            block[3 * n + i] = tag;
        } else {
            block[3 * n + i] = ESCAPE;
            for x in &v[3..6] {
                block.extend(x.to_le_bytes());
            }
        }
    }
    block
}

fn read_normals(input: &mut &[u8], out: &mut [Record]) -> Result<(), Error> {
    let n = out.len();
    let block = take(input, 4 * n)?;
    for (i, v) in out.iter_mut().enumerate() {
        let q = [block[i], block[n + i], block[2 * n + i]].map(|x| x as i8);
        let tag = block[3 * n + i];
        if tag == ESCAPE {
            if q != [0; 3] {
                return Err(BAD);
            }
            let raw = take(input, 12)?;
            for j in 0..3 {
                v[3 + j] = read(raw, j * 4);
            }
        } else {
            if tag >= 64 || q.contains(&i8::MIN) {
                return Err(BAD);
            }
            let pred = predict(q);
            for j in 0..3 {
                v[3 + j] = match (tag >> (2 * j)) & 3 {
                    0 => pred[j],
                    1 => pred[j].wrapping_add(1),
                    2 => pred[j].wrapping_sub(1),
                    _ => return Err(BAD),
                };
            }
        }
    }
    Ok(())
}

pub(super) fn encode(mesh: &Mesh) -> Option<Vec<u8>> {
    let mut page = vec![0; FIELD_HEADER];
    put(&mut page, 0, MARKER);
    let values: Vec<_> = mesh.verts.iter().map(components).collect();

    // Deduplicate only coordinates. A UV, tangent, material or shading seam
    // remains a distinct vertex, in the original order, after expansion.
    let mut seen = HashMap::with_capacity(values.len());
    let mut positions = Vec::new();
    for (i, v) in values.iter().enumerate() {
        let key = [v[0], v[1], v[2]];
        let first = *seen.entry(key).or_insert_with(|| {
            positions.push(key);
            i
        });
        write_distance(&mut page, i - first);
    }
    if (values.len() - positions.len()) * 32 > values.len() {
        page[4] |= SHARED_POSITIONS;
        for j in 0..3 {
            field(&mut page, j, positions.iter().map(|v| v[j]));
        }
    } else {
        page.truncate(FIELD_HEADER);
        for j in 0..3 {
            field(&mut page, j, values.iter().map(|v| v[j]));
        }
    }
    let block = normals(&values);
    let start = page.len();
    for j in 3..6 {
        field(&mut page, j, values.iter().map(|v| v[j]));
    }
    if block.len() < page.len() - start {
        page[4] |= NORMAL_PREDICTOR;
        page[8 + 3 * 6..8 + 6 * 6].fill(0);
        page.truncate(start);
        page.extend(block);
    }
    for j in 6..FIELDS {
        field(&mut page, j, values.iter().map(|v| v[j]));
    }

    // In a first-use ordered page, zero introduces the next vertex and
    // every positive code reaches back into the already visible prefix.
    let mut next = 0;
    for &id in &mesh.indices {
        if id > next {
            return None;
        }
        write_distance(&mut page, (next - id) as usize);
        next += u32::from(id == next);
    }
    (next as usize == values.len()).then_some(page)
}

pub(super) fn decode(bytes: &[u8], out: &mut [Record], triangles: u32) -> Result<Vec<u32>, Error> {
    if bytes.len() < FIELD_HEADER || read(bytes, 0) != MARKER || out.is_empty() {
        return Err(BAD);
    }
    let flags = bytes[4];
    if flags & !(SHARED_POSITIONS | NORMAL_PREDICTOR) != 0
        || bytes[5..8]
            .iter()
            .chain(&bytes[8 + 6 * FIELDS..FIELD_HEADER])
            .any(|&v| v != 0)
    {
        return Err(BAD);
    }
    let mut input = &bytes[FIELD_HEADER..];
    let mut unique = out.len();
    if flags & SHARED_POSITIONS != 0 {
        // Temporarily hold an expansion map in the still unread style lane.
        unique = 0;
        for i in 0..out.len() {
            let d = distance(&mut input)?;
            out[i][11] = if d == 0 {
                unique += 1;
                (unique - 1) as u32
            } else {
                out[i.checked_sub(d).ok_or(BAD)?][11]
            };
        }
        if unique == out.len() {
            return Err(BAD);
        }
    }
    for j in 0..3 {
        read_field(bytes, &mut input, j, &mut out[..unique])?;
    }
    if unique < out.len() {
        // Each compact source is at or below its destination. Expand
        // backwards so no unread coordinate can be overwritten.
        for i in (0..out.len()).rev() {
            let id = out[i][11] as usize;
            let [x, y, z, ..] = out[id];
            out[i][..3].copy_from_slice(&[x, y, z]);
        }
    }
    let first = if flags & NORMAL_PREDICTOR != 0 {
        if bytes[8 + 3 * 6..8 + 6 * 6].iter().any(|&x| x != 0) {
            return Err(BAD);
        }
        read_normals(&mut input, out)?;
        6
    } else {
        3
    };
    for j in first..FIELDS {
        read_field(bytes, &mut input, j, out)?;
    }

    let count = triangles as usize * 3;
    let mut indices = Vec::with_capacity(count);
    let mut next = 0usize;
    for _ in 0..count {
        let d = distance(&mut input)?;
        if d == 0 && next == out.len() {
            return Err(BAD);
        }
        indices.push(next.checked_sub(d).ok_or(BAD)? as u32);
        next += usize::from(d == 0);
    }
    if !input.is_empty() || next != out.len() {
        return Err(BAD);
    }
    Ok(indices)
}

#[cfg(test)]
mod tests;
