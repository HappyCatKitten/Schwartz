use super::{position, reserve, unit, Load, MAX_VERTICES};
use crate::math::{v, ONE, V3, ZERO};
use crate::mesh::{Finish, Mesh};
use std::collections::HashMap;
use std::str::SplitAsciiWhitespace;

pub(super) fn read(source: &str) -> Load<Mesh> {
    let mut obj = Obj::default();
    for (i, line) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        let data = line.split_once('#').map_or(line, |(left, _)| left);
        obj.line(data.split_ascii_whitespace())
            .map_err(|why| format!("line {}: {why}", i + 1))?;
    }
    Ok(obj.mesh)
}

// OBJ indexes the three streams independently. Share only identical triples
// with an explicit normal, keeping texture seams and unshaded faces separate.
const ABSENT: u32 = u32::MAX;
type Corner = [u32; 3];

#[derive(Default)]
struct Obj {
    points: Vec<(V3, V3)>,
    uvs: Vec<[f32; 2]>,
    normals: Vec<V3>,
    shared: HashMap<Corner, u32>,
    mesh: Mesh,
    ear_checks: usize,
}

impl Obj {
    fn line(&mut self, mut fields: SplitAsciiWhitespace<'_>) -> Load<()> {
        match fields.next() {
            Some("v") => {
                let p = position(vector(&mut fields)?)?;
                // Common OBJ color extension: v x y z r g b. A lone fourth
                // number is a rational weight, unused for polygon meshes.
                let mut color = ONE;
                if let Some(first) = fields.next() {
                    let r = number(first)?;
                    if let Some(g) = fields.next() {
                        color = v(
                            r,
                            number(g)?,
                            number(fields.next().ok_or("missing blue channel")?)?,
                        );
                        if color.min_component() < 0. || color.max_component() > 1. {
                            return Err("vertex color outside [0,1]".into());
                        }
                    }
                }
                push(&mut self.points, (p, color))
            }
            Some("vt") => {
                let u = number(fields.next().ok_or("missing texture coordinate")?)?;
                let v = fields.next().map_or(Ok(0.), number)?;
                push(&mut self.uvs, [u, v])
            }
            Some("vn") => push(&mut self.normals, unit(vector(&mut fields)?)?),
            Some("f") => self.face(fields),
            _ => Ok(()), // Object names, groups, material libraries, lines and points.
        }
    }

    fn corner(&self, token: &str) -> Load<Corner> {
        let mut parts = token.split('/');
        let p = index(parts.next().unwrap_or(""), self.points.len())?;
        let uv = parts.next();
        let normal = parts.next();
        if parts.next().is_some() || normal == Some("") || (uv == Some("") && normal.is_none()) {
            return Err("invalid face corner".into());
        }
        let t = match uv {
            Some(text) if !text.is_empty() => index(text, self.uvs.len())?,
            _ => ABSENT,
        };
        let n = normal.map_or(Ok(ABSENT), |text| index(text, self.normals.len()))?;
        Ok([p, t, n])
    }

    fn face(&mut self, fields: SplitAsciiWhitespace<'_>) -> Load<()> {
        let mut face = Vec::new();
        for token in fields {
            if face.len() >= 512 {
                return Err("face exceeds 512 corners, triangulate before export".into());
            }
            face.push(self.corner(token)?);
        }
        if face.first() == face.last() {
            face.pop();
        }
        if face.len() < 3 {
            return Err("face needs at least three corners".into());
        }
        let point = |corner: Corner| self.points[corner[0] as usize].0;
        let origin = point(face[0]);
        let mut area = ZERO;
        for pair in face[1..].windows(2) {
            area += (point(pair[0]) - origin).cross(point(pair[1]) - origin);
        }
        let normal = unit(area).map_err(|_| "degenerate polygon")?;
        reserve(&mut self.mesh, 0, (face.len() - 2) * 3)?;
        let mut ring = Vec::with_capacity(face.len());
        for key @ [p, t, n] in face {
            if let Some(&id) = self.shared.get(&key) {
                ring.push(id);
                continue;
            }
            let (pos, color) = self.points[p as usize];
            let uv = self.uvs.get(t as usize).copied().unwrap_or([0.; 2]);
            let dir = self.normals.get(n as usize).copied().unwrap_or(normal);
            reserve(&mut self.mesh, 1, 0)?;
            let id = self.mesh.vertex(pos, dir, uv, Finish(color, 0.));
            if n != ABSENT {
                self.shared.insert(key, id);
            }
            ring.push(id);
        }
        self.triangulate(ring, normal)
    }

    // Clip ears in the face plane. A fan would draw outside a concave outline.
    fn triangulate(&mut self, mut ring: Vec<u32>, normal: V3) -> Load<()> {
        let verts = &self.mesh.verts;
        let side = |i: u32, j: u32, k: u32| {
            let a = verts[i as usize].p;
            let b = verts[j as usize].p;
            let c = verts[k as usize].p;
            (b - a).cross(c - a).dot(normal)
        };
        while ring.len() > 3 {
            let count = ring.len();
            let mut found = false;
            for i in 0..count {
                self.ear_checks += count;
                if self.ear_checks > 32_000_000 {
                    return Err("polygon work limit exceeded, triangulate before export".into());
                }
                let j = (i + 1) % count;
                let (a, b, c) = (ring[i], ring[j], ring[(i + 2) % count]);
                if side(a, b, c) <= 0. {
                    continue;
                }
                let inside = ring.iter().any(|&p| {
                    p != a
                        && p != b
                        && p != c
                        && side(a, b, p) >= 0.
                        && side(b, c, p) >= 0.
                        && side(c, a, p) >= 0.
                });
                if !inside {
                    self.mesh.indices.extend_from_slice(&[a, b, c]);
                    ring.remove(j);
                    found = true;
                    break;
                }
            }
            if !found {
                return Err("cannot triangulate polygon".into());
            }
        }
        if side(ring[0], ring[1], ring[2]) <= 0. {
            return Err("degenerate or self-intersecting polygon".into());
        }
        self.mesh.indices.extend_from_slice(&ring);
        Ok(())
    }
}

fn push<T>(values: &mut Vec<T>, value: T) -> Load<()> {
    if values.len() == MAX_VERTICES {
        return Err("OBJ stream exceeds 1,000,000 entries".into());
    }
    values.push(value);
    Ok(())
}

fn index(text: &str, count: usize) -> Load<u32> {
    let raw = text.parse::<i32>().map_err(|_| "invalid OBJ index")?;
    let resolved = if raw < 0 { count as i32 + raw } else { raw - 1 };
    if resolved < 0 || resolved as usize >= count {
        return Err(format!("index {raw} out of range for {count} entries"));
    }
    Ok(resolved as u32)
}

fn vector(fields: &mut SplitAsciiWhitespace<'_>) -> Load<V3> {
    let mut next = || number(fields.next().ok_or("expected three coordinates")?);
    Ok(v(next()?, next()?, next()?))
}

fn number(text: &str) -> Load<f32> {
    match text.parse::<f32>() {
        Ok(value) if value.is_finite() => Ok(value),
        _ => Err("expected a finite number".into()),
    }
}
