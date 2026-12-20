//! Worker wire format. Decode exactly one independent page using the
//! unmodified SCMESH codec and a small descriptor from the mounted catalog.
//! No worker receives the live engine heap or allocates GPU handles.
use super::*;

impl Node {
    pub(crate) fn delivery_descriptor(&self) -> [u32; 11] {
        let [x, y, z] = self.center.array().map(f32::to_bits);
        let [u, v, w] = self.extent.array().map(f32::to_bits);
        [
            x,
            y,
            z,
            u,
            v,
            w,
            self.triangles,
            self.vertices,
            self.source_triangles,
            self.checksum,
            self.length,
        ]
    }

    pub(crate) fn decode_delivery(input: &[u8]) -> Result<Vec<u32>, Error> {
        let (header, bytes) = input.split_at_checked(44).ok_or(Error("short page job"))?;
        let center = vec3(header, 0);
        let extent = vec3(header, 12);
        if !center.finite() || !extent.finite() || extent.min_component() < 0. {
            return Err(Error("invalid page job bounds"));
        }
        let node = Node {
            center,
            extent,
            triangles: read(header, 24),
            vertices: read(header, 28),
            source_triangles: read(header, 32),
            checksum: read(header, 36),
            length: read(header, 40),
            children: [NONE; 2],
            parent: NONE,
            depth: 0,
            offset: 0,
            radius: extent.len(),
            error: 0.,
        };
        let mesh = decode(&node, bytes)?;
        let mut out = Vec::with_capacity(1 + mesh.verts.len() * FIELDS + mesh.indices.len());
        out.push(node.checksum);
        for vertex in &mesh.verts {
            out.extend(components(vertex));
        }
        out.extend(mesh.indices);
        Ok(out)
    }

    pub(crate) fn delivery_mesh(&self, packet: &[u8]) -> Result<Mesh, Error> {
        // Recheck identity, bounds, finite attributes and index safety at
        // admission. An old generation is rejected before this is called.
        if packet.len() != self.gpu_bytes() as usize + 4 || read(packet, 0) != self.checksum {
            return Err(Error("wrong decoded page"));
        }
        let (vertices, indices) = packet[4..].split_at(self.vertices as usize * FIELDS * 4);
        let indices = indices
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| read(p, 0))
            .collect::<Vec<_>>();
        if indices.iter().any(|&i| i >= self.vertices) {
            return Err(Error("worker index out of bounds"));
        }
        let values = vertices
            .as_chunks::<{ FIELDS * 4 }>()
            .0
            .iter()
            .map(|p| std::array::from_fn(|i| read(p, i * 4)))
            .collect();
        checked_mesh(self, values, indices)
    }
}
