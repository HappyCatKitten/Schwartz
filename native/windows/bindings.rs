//! Windows exports OpenGL 1.1 from opengl32.dll. Later entry points belong
//! to the ICD for the current context and must be looked up through WGL.
use std::ffi::{c_char, c_void, CStr};

#[link(name = "opengl32")]
extern "system" {
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
    fn wglGetCurrentContext() -> *mut c_void;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
}

pub(super) fn address(name: &CStr) -> Result<*const c_void, String> {
    // SAFETY: Names are static C strings. opengl32 is a load-time import,
    // so the module handle remains valid for the lifetime of this process.
    unsafe {
        if wglGetCurrentContext().is_null() {
            return Err("Make a WGL context current before loading OpenGL.".into());
        }
        let pointer = wglGetProcAddress(name.as_ptr());
        // Some ICDs return these sentinel values for unsupported functions.
        if pointer as usize > 3 && pointer as usize != usize::MAX {
            return Ok(pointer);
        }
        let module = GetModuleHandleA(c"opengl32.dll".as_ptr());
        if !module.is_null() {
            let pointer = GetProcAddress(module, name.as_ptr());
            if !pointer.is_null() {
                return Ok(pointer);
            }
        }
        Err(format!(
            "The current OpenGL driver does not provide {}.",
            name.to_string_lossy()
        ))
    }
}

// One declaration list drives both the Linux imports and Win32 dispatch.
// The optional clip-control benchmark loads its own table only when needed.
macro_rules! gl_api {
    ($module:ident { $(
        $(#[$attr:meta])* fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
    )* }) => {
        #[doc(hidden)]
        #[allow(non_snake_case, clippy::too_many_arguments)]
        pub mod $module {
            use super::*;
            use std::{cell::RefCell, ffi::{c_void, CStr}};
            struct Table {
                $($(#[$attr])* $name: unsafe extern "system" fn($($ty),*) $(-> $ret)?,)*
            }
            thread_local! {
                static CURRENT: RefCell<Option<Table>> = const { RefCell::new(None) };
            }

            /// Resolve every required entry before publishing the table.
            pub fn load_current() -> Result<(), String> {
                let table = Table {
                    $($(#[$attr])* $name: {
                        let name = CStr::from_bytes_with_nul(
                            concat!(stringify!($name), "\0").as_bytes()
                        ).unwrap();
                        let p = $crate::gpu::host::bindings::address(name)?;
                        // SAFETY: A valid ICD entry has the exact Khronos
                        // signature given by this shared declaration list.
                        unsafe { std::mem::transmute::<*const c_void,
                            unsafe extern "system" fn($($ty),*) $(-> $ret)?>(p) }
                    },)*
                };
                CURRENT.set(Some(table));
                Ok(())
            }
            pub fn clear_current() {
                CURRENT.set(None);
            }

            $(
                $(#[$attr])*
                /// # Safety
                /// The loading thread and GL context must be current. All
                /// pointers and resource handles must meet the GL contract.
                #[inline]
                pub unsafe fn $name($($arg: $ty),*) $(-> $ret)? {
                    let entry = CURRENT.with_borrow(|cell| {
                        cell.as_ref().expect("No OpenGL dispatch on this thread").$name
                    });
                    entry($($arg),*)
                }
            )*
        }
        use self::$module::*;
    };
}
