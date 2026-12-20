//! Version 1 pages. Each channel stores a reference float, a varying-bit
//! mask and the varying span of each XOR. This skips uniform channels and
//! common exponent/low bits without rounding across page boundaries.
use super::*;
use crate::{math::v, mesh::Vertex};
use std::mem::size_of;

pub(super) const FIELDS: usize = 12;
pub(super) const FIELD_HEADER: usize = FIELDS * 8;
#[cfg(all(
    feature = "delivery",
    feature = "virtual_geometry",
    any(test, target_arch = "wasm32")
))]
mod delivery;

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut j = 0;
        while j < 8 {
            x = (x >> 1) ^ if x & 1 == 1 { 0xedb88320 } else { 0 };
            j += 1;
        }
        table[i] = x;
        i += 1;
    }
    table
};

fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc = (crc >> 8) ^ CRC_TABLE[(crc as u8 ^ b) as usize];
    }
    !crc
}

// The caller checks the size of the enclosing fixed-width record first.
pub(super) fn read(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
pub(super) fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn vec3(bytes: &[u8], offset: usize) -> V3 {
    let f = |i| f32::from_bits(read(bytes, i));
    v(f(offset), f(offset + 4), f(offset + 8))
}

pub(super) fn prefix_len(bytes: &[u8]) -> Result<usize, Error> {
    if bytes.len() < HEADER_BYTES || &bytes[..8] != MAGIC {
        return Err(Error("missing or unsupported SCMESH header"));
    }
    if checksum(&bytes[..60]) != read(bytes, 60) || bytes[24..60].iter().any(|&b| b != 0) {
        return Err(Error("bad SCMESH header"));
    }
    let count = read(bytes, 8) as usize;
    let size = read(bytes, 12) as usize;
    let source = read(bytes, 16) as usize;
    if count == 0
        || count > MAX_NODES
        || count.is_multiple_of(2)
        || !(1..=MAX_TRIANGLES).contains(&source)
        || source < count.div_ceil(2)
        || size > MAX_FILE_BYTES
        || size < HEADER_BYTES + count * (NODE_BYTES + FIELD_HEADER)
    {
        return Err(Error("invalid SCMESH file limits"));
    }
    Ok(HEADER_BYTES + NODE_BYTES * count)
}

fn page_limits(n: &Node) -> Result<(), Error> {
    let vc = n.vertices as usize;
    let tc = n.triangles as usize;
    if !(1..=MAX_PAGE_TRIANGLES).contains(&tc)
        || !(1..=3 * tc).contains(&vc)
        || n.triangles > n.source_triangles
        || n.source_triangles as usize > MAX_TRIANGLES
    {
        return Err(Error("invalid SCMESH page counts"));
    }
    let base = FIELD_HEADER + packed_len(tc * 3, width(vc as u32 - 1));
    let min_size = base.min(FIELD_HEADER + packed_len(tc, 3) + packed_len(vc, 22));
    if !(min_size..=base + vc * FIELDS * size_of::<f32>()).contains(&(n.length as usize)) {
        return Err(Error("invalid SCMESH page length"));
    }
    Ok(())
}

pub(super) fn parse(bytes: &[u8]) -> Result<Catalog, Error> {
    let prefix = prefix_len(bytes)?;
    let len = read(bytes, 12) as usize;
    let source = read(bytes, 16);
    if bytes.len() < prefix || bytes.len() > len {
        return Err(Error("incomplete directory or trailing SCMESH bytes"));
    }
    let directory = &bytes[HEADER_BYTES..prefix];
    if checksum(directory) != read(bytes, 20) {
        return Err(Error("corrupt SCMESH directory"));
    }
    let count = read(bytes, 8) as usize;
    let mut nodes = Vec::with_capacity(count);
    let mut next_page = prefix;
    let mut next_child = 1u32;
    for (id, r) in directory.as_chunks::<NODE_BYTES>().0.iter().enumerate() {
        let center = vec3(r, 0);
        let extent = vec3(r, 12);
        let error = f32::from_bits(read(r, 24));
        let base = read(r, 28);
        let children = if base == NONE {
            [NONE, NONE]
        } else {
            if base != next_child || base as usize <= id || base as usize + 1 >= count {
                return Err(Error("invalid SCMESH child indices"));
            }
            next_child += 2;
            [base, base + 1]
        };
        let node = Node {
            center,
            extent,
            error,
            children,
            radius: extent.len(),
            parent: read(r, 32),
            depth: read(r, 36),
            triangles: read(r, 40),
            vertices: read(r, 44),
            offset: read(r, 48),
            length: read(r, 52),
            checksum: read(r, 56),
            source_triangles: read(r, 60),
        };
        if !center.finite()
            || !extent.finite()
            || !error.is_finite()
            || extent.min_component() < 0.
            || center.abs().max_component() > 2.0e7
            || extent.max_component() > 2.0e7
            || !(0.0..=1.0e9).contains(&error)
            || node.depth > MAX_DEPTH
            || node.offset as usize != next_page
        {
            return Err(Error("invalid SCMESH bounds, depth or offset"));
        }
        page_limits(&node)?;
        next_page = next_page
            .checked_add(node.length as usize)
            .filter(|&v| v <= len)
            .ok_or(Error("SCMESH page outside file"))?;
        nodes.push(node);
    }
    if next_page != len
        || next_child as usize != count
        || nodes[0].source_triangles != source
        || nodes[0].depth != 0
        || nodes[0].parent != NONE
    {
        return Err(Error("SCMESH root or payload mismatch"));
    }
    for (id, n) in nodes.iter().enumerate() {
        if n.is_leaf() {
            if n.error != 0. || n.triangles != n.source_triangles {
                return Err(Error("invalid SCMESH leaf"));
            }
            continue;
        }
        let mut sources = 0;
        let mut available = 0;
        for child in n.children {
            let c = &nodes[child as usize];
            if c.parent != id as u32
                || c.depth != n.depth + 1
                || c.error > n.error
                || ((c.center - c.extent) - (n.center - n.extent)).min_component() < 0.
                || ((n.center + n.extent) - (c.center + c.extent)).min_component() < 0.
            {
                return Err(Error("broken SCMESH parent or non-nested bounds"));
            }
            sources += c.source_triangles;
            available += c.triangles;
        }
        if sources != n.source_triangles || available < n.triangles {
            return Err(Error("inconsistent SCMESH subtree counts"));
        }
    }
    Ok(Catalog {
        nodes,
        source_triangles: source,
        file_len: len,
    })
}

/// A depth-first builder emits sibling pairs. Reorder breadth-first here so
/// startup can fetch the root and all first approximations as a single range.
pub(super) fn finish(nodes: Vec<Node>, pages: Vec<Vec<u8>>) -> Result<Vec<u8>, Error> {
    let count = nodes.len();
    let prefix = HEADER_BYTES + count * NODE_BYTES;
    let length = pages
        .iter()
        .try_fold(prefix, |a, p| a.checked_add(p.len()))
        .filter(|&size| size <= MAX_FILE_BYTES)
        .ok_or(Error("SCMESH exceeds 1 GiB"))?;
    let mut bytes = Vec::with_capacity(length);
    bytes.resize(prefix, 0);
    bytes[..8].copy_from_slice(MAGIC);
    put(&mut bytes, 8, count as u32);
    put(&mut bytes, 12, length as u32);
    put(&mut bytes, 16, nodes[0].source_triangles);
    let mut order = Vec::with_capacity(count);
    order.push((ROOT, NONE));
    for id in 0..count {
        let (old_id, parent) = order[id];
        let page = &pages[old_id as usize];
        let n = &nodes[old_id as usize];
        let base = if n.is_leaf() {
            NONE
        } else {
            let first = order.len() as u32;
            for child in n.children {
                order.push((child, id as u32));
            }
            first
        };
        let offset = bytes.len() as u32;
        let pos = HEADER_BYTES + id * NODE_BYTES;
        let r = &mut bytes[pos..pos + NODE_BYTES];
        for (i, val) in n
            .center
            .array()
            .into_iter()
            .chain(n.extent.array())
            .enumerate()
        {
            put(r, 4 * i, val.to_bits());
        }
        for (i, val) in [
            n.error.to_bits(),
            base,
            parent,
            n.depth,
            n.triangles,
            n.vertices,
            offset,
            page.len() as u32,
            checksum(page),
            n.source_triangles,
        ]
        .into_iter()
        .enumerate()
        {
            put(r, 24 + 4 * i, val);
        }
        bytes.extend_from_slice(page);
    }
    let dir_crc = checksum(&bytes[HEADER_BYTES..prefix]);
    put(&mut bytes, 20, dir_crc);
    let header_crc = checksum(&bytes[..60]);
    put(&mut bytes, 60, header_crc);
    Ok(bytes)
}

pub(super) fn components(x: &Vertex) -> [u32; FIELDS] {
    [
        x.p.x, x.p.y, x.p.z, x.n.x, x.n.y, x.n.z, x.uv[0], x.uv[1], x.tint.x, x.tint.y, x.tint.z,
        x.style,
    ]
    .map(f32::to_bits)
}
fn vertex(bits: [u32; FIELDS]) -> Vertex {
    let x = bits.map(f32::from_bits);
    Vertex {
        p: V3::from(&x),
        n: V3::from(&x[3..]),
        uv: [x[6], x[7]],
        tint: V3::from(&x[8..]),
        style: x[11],
    }
}
pub(super) fn valid(x: &Vertex) -> bool {
    components(x)
        .iter()
        .all(|&b| f32::from_bits(b).abs() <= 1.0e7)
}
pub(super) fn width(bit_mask: u32) -> u32 {
    u32::BITS - bit_mask.leading_zeros()
}
fn packed_len(n: usize, bits: u32) -> usize {
    (n * bits as usize).div_ceil(8)
}
pub(super) fn pack(out: &mut Vec<u8>, bits: u32, values: impl Iterator<Item = u32>) {
    if bits == 0 {
        return;
    }
    let mut word = 0u64;
    let mut pending = 0u32;
    for x in values {
        word |= (x as u64) << pending;
        pending += bits;
        while pending >= 8 {
            out.push(word as u8);
            word >>= 8;
            pending -= 8;
        }
    }
    if pending > 0 {
        out.push(word as u8);
    }
}
pub(super) fn unpack(
    input: &mut &[u8],
    bits: u32,
    count: usize,
    mut emit: impl FnMut(usize, u32),
) -> Result<(), Error> {
    let len = packed_len(count, bits);
    if input.len() < len {
        return Err(Error("truncated SCMESH stream"));
    }
    let mut bytes = input[..len].iter().copied();
    *input = &input[len..];
    let mut word = 0u64;
    let mut pending = 0u32;
    let mask = (1u64 << bits) - 1;
    for i in 0..count {
        while pending < bits {
            word |= (bytes.next().unwrap() as u64) << pending;
            pending += 8;
        }
        emit(i, (word & mask) as u32);
        word >>= bits;
        pending -= bits;
    }
    if word != 0 {
        return Err(Error("nonzero SCMESH padding"));
    }
    Ok(())
}

pub(super) fn encode(mesh: &Mesh, grid: Option<super::compact::Grid>) -> Vec<u8> {
    let mut page = vec![0; FIELD_HEADER];
    let values = mesh.verts.iter().map(components).collect::<Vec<_>>();
    let first_channel = if let Some(g) = grid {
        g.write(&mut page, mesh);
        6
    } else {
        0
    };
    for j in first_channel..FIELDS {
        let first = values[0][j];
        let mask = values.iter().fold(0, |m, v| m | (v[j] ^ first));
        put(&mut page, j * 8, first);
        put(&mut page, j * 8 + 4, mask);
        if mask != 0 {
            let shift = mask.trailing_zeros();
            pack(
                &mut page,
                width(mask) - shift,
                values.iter().map(|v| (v[j] ^ first) >> shift),
            );
        }
    }
    let bits = width(values.len() as u32 - 1);
    if grid.is_some() {
        let strips = super::strips::encode(&mesh.indices);
        if strips.len() < packed_len(mesh.indices.len(), bits) {
            page[31] = 1;
            page.extend_from_slice(&strips);
            return page;
        }
    }
    pack(&mut page, bits, mesh.indices.iter().copied());
    page
}

/// Repack an existing SCMESH for per-page compression without changing the
/// hierarchy, vertex order, float bits or index order. This offline operation
/// validates every page. Compact pages are copied without re-quantization.
/// A page retains its original encoding if the alternative would grow it.
pub fn repack_pages(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let catalog = Catalog::parse(bytes)?;
    if bytes.len() != catalog.file_len {
        return Err(Error("incomplete SCMESH archive"));
    }
    let mut pages = Vec::with_capacity(catalog.nodes.len());
    for node in &catalog.nodes {
        let page = &bytes[node.range()];
        let mesh = decode(node, page)?;
        let candidate = match read(page, 0) {
            super::compact::MARKER | super::planes::MARKER => None,
            _ => super::planes::encode(&mesh),
        };
        pages.push(
            candidate
                .filter(|encoded| {
                    encoded.len() < page.len()
                        && page_limits(&Node {
                            length: encoded.len() as u32,
                            ..*node
                        })
                        .is_ok()
                })
                .unwrap_or_else(|| page.to_vec()),
        );
    }
    finish(catalog.nodes, pages)
}

pub(super) fn decode(n: &Node, bytes: &[u8]) -> Result<Mesh, Error> {
    page_limits(n)?;
    if bytes.len() != n.length as usize || checksum(bytes) != n.checksum {
        return Err(Error("bad SCMESH page length or checksum"));
    }
    let vc = n.vertices as usize;
    let mut stream = &bytes[FIELD_HEADER..];
    let mut values = vec![[0u32; FIELDS]; vc];
    if read(bytes, 0) == super::planes::MARKER {
        let indices = super::planes::decode(bytes, &mut values, n.triangles)?;
        return checked_mesh(n, values, indices);
    }
    let first_channel = if read(bytes, 0) == super::compact::MARKER {
        super::compact::decode(bytes, &mut stream, &mut values)?;
        6
    } else {
        0
    };
    for j in first_channel..FIELDS {
        let first = read(bytes, j * 8);
        let mask = read(bytes, j * 8 + 4);
        if mask == 0 {
            for x in &mut values {
                x[j] = first;
            }
        } else {
            let shift = mask.trailing_zeros();
            let mut observed = 0;
            unpack(&mut stream, width(mask) - shift, vc, |i, x| {
                let delta = x << shift;
                observed |= delta;
                values[i][j] = first ^ delta;
            })?;
            if mask != observed || values[0][j] != first {
                return Err(Error("inconsistent SCMESH bit mask"));
            }
        }
    }
    let indices = if first_channel != 0 && bytes[31] == 1 {
        super::strips::decode(stream, n.vertices, n.triangles)?
    } else {
        let mut indices = Vec::with_capacity(3 * n.triangles as usize);
        unpack(
            &mut stream,
            width(n.vertices - 1),
            3 * n.triangles as usize,
            |_, i| indices.push(i),
        )?;
        if !stream.is_empty() || indices.iter().any(|&i| i >= n.vertices) {
            return Err(Error("invalid SCMESH index data"));
        }
        indices
    };
    checked_mesh(n, values, indices)
}

fn checked_mesh(n: &Node, values: Vec<[u32; FIELDS]>, indices: Vec<u32>) -> Result<Mesh, Error> {
    let verts = values.into_iter().map(vertex).collect::<Vec<_>>();
    let lo = n.center - n.extent;
    let hi = n.center + n.extent;
    if verts
        .iter()
        .any(|x| !valid(x) || (x.p - lo).min_component() < 0. || (hi - x.p).min_component() < 0.)
    {
        return Err(Error("invalid SCMESH attribute or vertex outside bounds"));
    }
    Ok(Mesh { verts, indices })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cluster::{build_compact, BuildOptions},
        math::{ONE, ZERO},
        mesh::BASE,
    };

    fn sphere() -> Vec<u8> {
        let mut mesh = Mesh::default();
        mesh.torus(ZERO, 2., 0.4, 32, 12, BASE);
        build_compact(
            &mesh,
            BuildOptions {
                leaf_triangles: 96,
                ..BuildOptions::default()
            },
        )
        .unwrap()
    }

    fn restamp(bytes: &mut [u8]) {
        let n = read(bytes, 8) as usize;
        let x = checksum(&bytes[HEADER_BYTES..HEADER_BYTES + n * NODE_BYTES]);
        put(bytes, 20, x);
        let y = checksum(&bytes[..60]);
        put(bytes, 60, y);
    }

    #[test]
    fn inconsistent_directories_fail_even_with_valid_checksums() {
        let original = sphere();
        let start = HEADER_BYTES;
        for (off, value) in [
            (start, f32::NAN.to_bits()),
            (start + 12, (-3.0f32).to_bits()),
            (start + 24, f32::INFINITY.to_bits()),
            (start + 28, 0),
            (start + 32, 1),
            (start + 36, 1),
            (start + 40, u32::MAX),
            (start + 44, 0),
            (start + 48, u32::MAX),
            (start + 52, 1),
            (start + 60, 1),
            (start + NODE_BYTES + 32, 3),
            (start + NODE_BYTES + 28, 1),
            (start + NODE_BYTES + 24, 1.0e8f32.to_bits()),
        ] {
            let mut damaged = original.clone();
            put(&mut damaged, off, value);
            restamp(&mut damaged);
            assert!(
                Catalog::parse(&damaged).is_err(),
                "accepted {off} at {value}"
            );
        }
    }

    #[test]
    fn compact_stream_checks_flags_lattice_and_payload() {
        let original = sphere();
        let catalog = Catalog::parse(&original).unwrap();
        let mut node = catalog.nodes[0];
        let source = &original[node.range()];
        assert_eq!(source[31], 1);
        for (off, value) in [(31, 2), (28, 255), (32, 1), (39, 10)] {
            let mut changed = source.to_vec();
            changed[off] = value;
            node.checksum = checksum(&changed);
            assert!(decode(&node, &changed).is_err());
        }
        for (off, value) in [(4, f32::NAN.to_bits()), (8, 0), (16, i32::MAX as u32)] {
            let mut changed = source.to_vec();
            put(&mut changed, off, value);
            node.checksum = checksum(&changed);
            assert!(decode(&node, &changed).is_err());
        }
        let mut shortened = source.to_vec();
        shortened.pop();
        node.length -= 1;
        node.checksum = checksum(&shortened);
        assert!(decode(&node, &shortened).is_err());
    }

    #[test]
    fn full_precision_keeps_signed_zero_and_float_bits() {
        let mut mesh = Mesh::default();
        mesh.cuboid(ZERO, ONE, BASE);
        let mut second = mesh.verts[0];
        second.style = -0.;
        let id = mesh.verts.len() as u32;
        mesh.verts.push(second);
        mesh.tri(id, 1, 2);
        let bytes = crate::cluster::build(&mesh).unwrap();
        let cat = Catalog::parse(&bytes).unwrap();
        let output = cat.mesh(0, &bytes).unwrap();
        for (&a, &b) in mesh.indices.iter().zip(output.indices.iter()) {
            assert_eq!(
                components(&mesh.verts[a as usize]),
                components(&output.verts[b as usize])
            );
        }
    }
}
