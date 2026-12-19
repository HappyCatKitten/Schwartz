//! Write top-down 8-bit RGB PNGs from the actual OpenGL readback. The
//! host's zlib handles lossless PNGs and reference CRCs outside the timers.
use super::*;
use std::ffi::{c_int, c_ulong};
#[link(name = "libz.so.1", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn compressBound(n: c_ulong) -> c_ulong;
    fn compress2(
        dest: *mut u8,
        len: *mut c_ulong,
        src: *const u8,
        n: c_ulong,
        level: c_int,
    ) -> c_int;
    fn crc32(crc: c_ulong, src: *const u8, n: u32) -> c_ulong;
}
pub fn checksum(bytes: &[u8]) -> u32 {
    let size = u32::try_from(bytes.len()).expect("Reference image too large for zlib");
    // SAFETY: CRC only reads the provided bytes; they stay alive through the call.
    unsafe { crc32(0, bytes.as_ptr(), size) as u32 }
}
fn chunk(out: &mut impl Write, tag: &[u8; 4], block: &[u8]) -> Result<()> {
    out.write_all(&(block.len() as u32).to_be_bytes())?;
    out.write_all(tag)?;
    out.write_all(block)?;
    // SAFETY: CRC only reads the lengths passed. The image is smaller than 2^32 bytes.
    let crc = unsafe {
        crc32(
            crc32(0, tag.as_ptr(), 4),
            block.as_ptr(),
            block.len() as u32,
        )
    };
    out.write_all(&(crc as u32).to_be_bytes())?;
    Ok(())
}
pub fn save(path: &Path, pixels: &[[u8; 4]], rect: [usize; 4]) -> Result<()> {
    let [x, y, w, h] = rect;
    assert_eq!(pixels.len(), W * H);
    assert!(x + w <= W && y + h <= H);
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for row in y..y + h {
        let start = (H - 1 - row) * W + x;
        raw.push(1);
        let mut last = [0u8; 3];
        for p in &pixels[start..start + w] {
            for c in 0..3 {
                raw.push(p[c].wrapping_sub(last[c]));
                last[c] = p[c];
            }
        }
    }
    // SAFETY: The input and output buffers are disjoint, and the output
    // slice owns compressBound bytes until compression is complete.
    let mut size = unsafe { compressBound(raw.len() as c_ulong) };
    let mut data = vec![0u8; size as usize];
    let code = unsafe {
        compress2(
            data.as_mut_ptr(),
            &mut size,
            raw.as_ptr(),
            raw.len() as c_ulong,
            6,
        )
    };
    if code != 0 {
        return Err(format!("zlib returned {code}").into());
    }
    let mut header = Vec::with_capacity(13);
    header.extend((w as u32).to_be_bytes());
    header.extend((h as u32).to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut f = BufWriter::new(fs::File::create(path)?);
    f.write_all(b"\x89PNG\r\n\x1a\n")?;
    chunk(&mut f, b"IHDR", &header)?;
    chunk(&mut f, b"IDAT", &data[..size as usize])?;
    chunk(&mut f, b"IEND", &[])?;
    f.flush()?;
    Ok(())
}
