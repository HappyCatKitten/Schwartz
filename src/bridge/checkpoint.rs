//! Dedicated byte storage lets the JS host copy checkpoints exactly, including
//! unaligned user bytes. The SDK releases large packets after reading them.
use super::{buffer, with};
use crate::checkpoint::MAX_BYTES;
use std::cell::RefCell;
thread_local! {
    static DATA:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
}
#[no_mangle]
pub extern "C" fn cp_buffer(size: usize) -> *mut u8 {
    if size > MAX_BYTES {
        return std::ptr::null_mut();
    }
    DATA.with_borrow_mut(|bytes| {
        bytes.resize(size, 0);
        bytes.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn cp_clear() {
    DATA.with_borrow_mut(|bytes| *bytes = Vec::new());
}
/// A negative return value is the negated length of a UTF-8 diagnostic.
#[no_mangle]
pub extern "C" fn cp_apply(restore: bool) -> i32 {
    DATA.with_borrow_mut(|bytes| {
        let result = with(|ctx| {
            if restore {
                let data = ctx.load_checkpoint(bytes)?;
                buffer(|b| ctx.telemetry(b));
                Ok(data)
            } else {
                ctx.save_checkpoint(bytes)
            }
        });
        match result {
            Ok(data) => {
                *bytes = data;
                bytes.len() as i32
            }
            Err(error) => {
                *bytes = error.into_bytes();
                if bytes.is_empty() {
                    bytes.push(b'?');
                }
                -(bytes.len() as i32)
            }
        }
    })
}
