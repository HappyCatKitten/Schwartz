//! Run via run.py. Native and Wasm call the same Rust decoder. No renderer,
//! filesystem operations, scene uploads or allocator setup in the timed loop.
use schwartz::{cluster::Catalog, mesh::Vertex};
use std::hint::black_box;

struct Archive {
    bytes: Vec<u8>,
    catalog: Catalog,
}

impl Archive {
    fn new(bytes: Vec<u8>) -> Self {
        let catalog = Catalog::parse(&bytes).unwrap();
        assert_eq!(catalog.file_len, bytes.len());
        Self { bytes, catalog }
    }
}

fn bits(v: &Vertex) -> [u32; 12] {
    [
        v.p.x, v.p.y, v.p.z, v.n.x, v.n.y, v.n.z, v.uv[0], v.uv[1], v.tint.x, v.tint.y, v.tint.z,
        v.style,
    ]
    .map(f32::to_bits)
}

// Compare every page including all parents. This covers any cut and catches
// changes to signed zero, texture seams, tangent angles and triangle order.
fn verify(old: &Archive, new: &Archive) {
    let a = &old.catalog;
    let b = &new.catalog;
    assert_eq!(a.source_triangles, b.source_triangles);
    assert_eq!(a.nodes.len(), b.nodes.len());
    for (i, (x, y)) in a.nodes.iter().zip(&b.nodes).enumerate() {
        assert_eq!(x.children, y.children);
        assert_eq!(
            [
                x.parent,
                x.depth,
                x.vertices,
                x.triangles,
                x.source_triangles
            ],
            [
                y.parent,
                y.depth,
                y.vertices,
                y.triangles,
                y.source_triangles
            ]
        );
        assert_eq!(
            x.center.array().map(f32::to_bits),
            y.center.array().map(f32::to_bits)
        );
        assert_eq!(
            x.extent.array().map(f32::to_bits),
            y.extent.array().map(f32::to_bits)
        );
        assert_eq!(x.error.to_bits(), y.error.to_bits());
        let left = a.mesh(i as u32, &old.bytes).unwrap();
        let right = b.mesh(i as u32, &new.bytes).unwrap();
        assert_eq!(left.indices, right.indices);
        assert!(left.verts.iter().map(bits).eq(right.verts.iter().map(bits)));
    }
}

fn decode(input: &[Archive]) -> usize {
    let mut n = 0;
    for archive in input {
        for i in 0..archive.catalog.nodes.len() {
            let page = archive.catalog.mesh(i as u32, &archive.bytes).unwrap();
            n += black_box(&page).indices.len();
        }
    }
    n
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use schwartz::cluster::repack_pages;
    use std::{fs, time::Instant};
    let mut files = [Vec::new(), Vec::new()];
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    for [src, dest] in args.as_chunks::<2>().0 {
        let old = Archive::new(fs::read(src).unwrap());
        let new = Archive::new(repack_pages(&old.bytes).unwrap());
        verify(&old, &new);
        assert!(repack_pages(&old.bytes).unwrap() == new.bytes);
        assert!(repack_pages(&new.bytes).unwrap() == new.bytes);
        fs::write(dest, &new.bytes).unwrap();
        files[0].push(old);
        files[1].push(new);
    }
    let count = decode(&files[0]);
    assert!(count > 0);
    let mut times = [Vec::new(), Vec::new()];
    for r in 0..14 {
        for i in [r % 2, 1 - r % 2] {
            let start = Instant::now();
            let found = decode(&files[i]);
            let elapsed = start.elapsed().as_micros();
            assert_eq!(found, count);
            if r >= 3 {
                times[i].push(elapsed);
            }
        }
    }
    println!("{times:?}");
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static FILES: RefCell<[Vec<Archive>;2]>=const{RefCell::new([Vec::new(),Vec::new()])};
        static UPLOAD: RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
    }
    #[no_mangle]
    pub extern "C" fn reserve(n: usize) -> *mut u8 {
        UPLOAD.with_borrow_mut(|bytes| {
            bytes.resize(n, 0);
            bytes.as_mut_ptr()
        })
    }
    #[no_mangle]
    pub extern "C" fn load(which: usize) {
        let archive = Archive::new(UPLOAD.take());
        FILES.with_borrow_mut(|files| {
            if which == 1 {
                verify(files[0].last().unwrap(), &archive);
            }
            files[which].push(archive);
        });
    }
    #[no_mangle]
    pub extern "C" fn run(which: usize) -> usize {
        FILES.with_borrow(|files| decode(&files[which]))
    }
}
