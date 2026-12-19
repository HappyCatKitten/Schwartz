//! Win32 desktop and hidden WGL context. Only the owning thread polls and
//! presents. The window procedure never borrows a Rust object during reentry.
#[path = "win32.rs"]
mod ffi;
use ffi::*;
use schwartz::gpu::host as gl;
use std::collections::HashSet;
use std::ptr::{null, null_mut};

const WS_OVERLAPPEDWINDOW: u32 = 0x00cf0000;
const WS_POPUP: u32 = 0x80000000;
const CLIP_CHILDREN_AND_SIBLINGS: u32 = 0x06000000;
const GWL_STYLE: i32 = -16;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_INPUT: u32 = 0x00ff;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_LBUTTONDOWN: u32 = 0x0201;
const REQUEST_CLOSE: u32 = 0x8001;
const LOST_FOCUS: u32 = 0x8002;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn failure(action: &str) -> String {
    format!("{action} failed ({})", std::io::Error::last_os_error())
}

unsafe extern "system" fn procedure(window: Handle, kind: u32, w: usize, l: isize) -> isize {
    match kind {
        // Defer destruction until the app has torn down its GL resources.
        WM_CLOSE => {
            PostMessageW(window, REQUEST_CLOSE, 0, 0);
            return 0;
        }
        0x0008 | 0x001f => {
            // WM_KILLFOCUS or WM_CANCELMODE
            PostMessageW(window, LOST_FOCUS, 0, 0);
        }
        0x0014 => return 1, // The renderer covers the entire client area.
        _ => {}
    }
    DefWindowProcW(window, kind, w, l)
}

struct Surface {
    instance: Handle,
    class: u16,
    window: Handle,
    dc: Handle,
    context: Handle,
}

impl Surface {
    fn new(width: i32, height: i32, visible: bool) -> Result<Self, String> {
        // SAFETY: All parameters point to live, ABI-matched buffers. Surface
        // tracks partial initialization so every return path releases handles.
        unsafe {
            if !wglGetCurrentContext().is_null() {
                return Err("This thread already owns a WGL context.".into());
            }
            if visible {
                SetProcessDPIAware();
            }
            let name = wide(&format!("Schwartz.{}", GetCurrentThreadId()));
            let class = Class {
                style: 0x0020, // CS_OWNDC
                procedure,
                class_extra: 0,
                window_extra: 0,
                instance: GetModuleHandleW(null()),
                icon: null_mut(),
                cursor: LoadCursorW(null_mut(), 32512usize as *const u16),
                background: null_mut(),
                menu: null(),
                name: name.as_ptr(),
            };
            let atom = RegisterClassW(&class);
            if atom == 0 {
                return Err(failure("RegisterClassW"));
            }
            let mut surface = Self {
                instance: class.instance,
                class: atom,
                window: null_mut(),
                dc: null_mut(),
                context: null_mut(),
            };
            let style = CLIP_CHILDREN_AND_SIBLINGS
                | if visible {
                    WS_OVERLAPPEDWINDOW
                } else {
                    WS_POPUP
                };
            let mut rect = Rect {
                right: width,
                bottom: height,
                ..Rect::default()
            };
            if AdjustWindowRectEx(&mut rect, style, 0, 0) == 0 {
                return Err(failure("AdjustWindowRectEx"));
            }
            let position = if visible { i32::MIN } else { 0 }; // CW_USEDEFAULT
            surface.window = CreateWindowExW(
                0,
                name.as_ptr(),
                wide("Schwartz Engine").as_ptr(),
                style,
                position,
                position,
                rect.width(),
                rect.height(),
                null_mut(),
                null_mut(),
                class.instance,
                null_mut(),
            );
            if surface.window.is_null() {
                return Err(failure("CreateWindowExW"));
            }
            surface.dc = GetDC(surface.window);
            if surface.dc.is_null() {
                return Err(failure("GetDC"));
            }
            surface.initialize_gl()?;
            if visible {
                ShowWindow(surface.window, 5);
            } // SW_SHOW
            Ok(surface)
        }
    }

    unsafe fn initialize_gl(&mut self) -> Result<(), String> {
        let pixel = PixelFormat {
            size: size_of::<PixelFormat>() as u16,
            version: 1,
            flags: 0x0004 | 0x0020 | 0x0001, // DRAW_TO_WINDOW | SUPPORT_OPENGL | DOUBLEBUFFER
            color_bits: 32,
            alpha_bits: 8,
            depth_bits: 24,
            stencil_bits: 8,
            ..PixelFormat::default()
        };
        let index = ChoosePixelFormat(self.dc, &pixel);
        if index == 0 || SetPixelFormat(self.dc, index, &pixel) == 0 {
            return Err(failure("Selecting a Windows OpenGL pixel format"));
        }
        // A temporary WGL context exposes the driver's modern context API.
        self.context = wglCreateContext(self.dc);
        if self.context.is_null() || wglMakeCurrent(self.dc, self.context) == 0 {
            return Err(failure("Creating a WGL context"));
        }
        let p = wglGetProcAddress(c"wglCreateContextAttribsARB".as_ptr());
        if (p as usize) <= 3 || p as usize == usize::MAX {
            return Err(
                "The display driver lacks WGL_ARB_create_context. Install an OpenGL 3.3 driver."
                    .into(),
            );
        }
        type Create = unsafe extern "system" fn(Handle, Handle, *const i32) -> Handle;
        // SAFETY: The current ICD returned the named extension with its
        // documented WINAPI signature. No entry is retained across contexts.
        let create = std::mem::transmute::<*const std::ffi::c_void, Create>(p);
        let attrs = [0x2091, 3, 0x2092, 3, 0x9126, 1, 0]; // OpenGL 3.3, core profile
        let core = create(self.dc, null_mut(), attrs.as_ptr());
        if core.is_null() {
            return Err(failure("Creating a core OpenGL 3.3 context"));
        }
        if wglMakeCurrent(self.dc, core) == 0 {
            let error = failure("Activating the core OpenGL context");
            wglDeleteContext(core);
            return Err(error);
        }
        wglDeleteContext(self.context);
        self.context = core;
        gl::wgl::load_current()
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: A Surface contains thread-affine handles and cannot move
        // across threads. OS ownership ends in reverse order of acquisition.
        unsafe {
            if !self.context.is_null() {
                if wglGetCurrentContext() == self.context {
                    gl::clear_windows_context();
                    wglMakeCurrent(null_mut(), null_mut());
                }
                wglDeleteContext(self.context);
            }
            if !self.dc.is_null() {
                ReleaseDC(self.window, self.dc);
            }
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
            UnregisterClassW(self.class as usize as *const u16, self.instance);
        }
    }
}

pub struct Headless {
    _surface: Surface,
}
impl Headless {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        Ok(Self {
            _surface: Surface::new(width, height, false)?,
        })
    }
}

// Use the existing desktop control vocabulary for non-ASCII keys so the
// gameplay and HUD code take exactly the same path on both hosts.
fn key_code(vk: usize, detail: isize) -> Option<u64> {
    Some(match vk {
        0x41..=0x5a => (vk + 32) as u64,
        0x30..=0x39 | 0x20 => vk as u64,
        0x0d if detail & (1 << 24) != 0 => 0xff8d,
        0x0d => 0xff0d,
        0x10 if (detail >> 16) & 255 == 0x36 => 0xffe2,
        0x10 => 0xffe1,
        0x1b => 0xff1b,
        0x25..=0x28 => 0xff51 + (vk - 0x25) as u64,
        0x7a => 0xffc8,
        _ => return None,
    })
}

pub struct Window {
    surface: Surface,
    restore: Option<(Rect, isize)>,
    raw: bool,
    pub width: i32,
    pub height: i32,
    pub down: HashSet<u64>,
    pub pressed: HashSet<u64>,
    pub dx: i32,
    pub dy: i32,
    pub fire: bool,
    pub locked: bool,
    pub clicked: bool,
    pub focus_lost: bool,
}
impl Window {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        let surface = Surface::new(width, height, true)?;
        let raw = register_mouse(surface.window);
        Ok(Self {
            surface,
            restore: None,
            raw,
            width,
            height,
            down: HashSet::new(),
            pressed: HashSet::new(),
            dx: 0,
            dy: 0,
            fire: false,
            locked: false,
            clicked: false,
            focus_lost: false,
        })
    }

    pub fn key(&self, code: u8) -> bool {
        self.down.contains(&u64::from(code))
    }
    pub fn tap(&self, code: u8) -> bool {
        self.pressed.contains(&u64::from(code))
    }
    pub fn title(&self, text: &str) {
        // SAFETY: SetWindowTextW copies this null-terminated UTF-16 string.
        unsafe {
            SetWindowTextW(self.surface.window, wide(text).as_ptr());
        }
    }
    pub fn swap(&self) -> Result<(), String> {
        // SAFETY: The context and window DC outlive the swap.
        if unsafe { SwapBuffers(self.surface.dc) } == 0 {
            Err(failure("SwapBuffers"))
        } else {
            Ok(())
        }
    }

    pub fn pointer(&mut self, lock: bool) {
        if lock == self.locked {
            return;
        }
        let hwnd = self.surface.window;
        // SAFETY: Capture is released on focus loss and before destruction.
        unsafe {
            if lock {
                if GetForegroundWindow() != hwnd {
                    return;
                }
                SetCapture(hwnd);
                if GetCapture() != hwnd {
                    return;
                }
                self.locked = true;
                ShowCursor(0);
                self.center(false);
            } else {
                self.locked = false;
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                ClipCursor(null());
                ShowCursor(1);
            }
        }
        self.dx = 0;
        self.dy = 0;
    }

    unsafe fn center(&mut self, read_position: bool) {
        let mut origin = Point::default();
        if ClientToScreen(self.surface.window, &mut origin) == 0 {
            return;
        }
        let bounds = Rect {
            left: origin.x,
            top: origin.y,
            right: origin.x + self.width,
            bottom: origin.y + self.height,
        };
        let center = (origin.x + self.width / 2, origin.y + self.height / 2);
        let mut cursor = Point::default();
        if GetCursorPos(&mut cursor) == 0 {
            return;
        }
        if read_position {
            self.dx = cursor.x - center.0;
            self.dy = cursor.y - center.1;
        }
        ClipCursor(&bounds);
        if cursor.x != center.0 || cursor.y != center.1 {
            SetCursorPos(center.0, center.1);
        }
    }

    pub fn toggle_fullscreen(&mut self) {
        let hwnd = self.surface.window;
        // SAFETY: Save exact screen coordinates and style before switching
        // to a borderless window on the current monitor. No display mode change.
        unsafe {
            let (rect, style) = if let Some(previous) = self.restore.take() {
                previous
            } else {
                let mut old = Rect::default();
                let mut info = Monitor {
                    size: size_of::<Monitor>() as u32,
                    ..Monitor::default()
                };
                if GetWindowRect(hwnd, &mut old) == 0
                    || GetMonitorInfoW(MonitorFromWindow(hwnd, 2), &mut info) == 0
                {
                    return;
                }
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                self.restore = Some((old, style));
                (
                    info.bounds,
                    (style & !(WS_OVERLAPPEDWINDOW as isize)) | WS_POPUP as isize,
                )
            };
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
            SetWindowPos(
                hwnd,
                null_mut(),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                0x0024,
            );
        }
    }

    fn defocus(&mut self) {
        self.down.clear();
        self.pressed.clear();
        self.focus_lost |= self.locked;
        self.pointer(false);
    }

    pub fn poll(&mut self) -> bool {
        self.dx = 0;
        self.dy = 0;
        self.fire = false;
        self.clicked = false;
        self.focus_lost = false;
        self.pressed.clear();
        let hwnd = self.surface.window;
        let mut absolute = false;
        // SAFETY: PeekMessageW initializes a complete MSG. Dispatch on the
        // owning thread. Raw input is copied and size checked before use.
        unsafe {
            let mut msg = Message::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
                if msg.kind == WM_QUIT {
                    return false;
                }
                if msg.window == hwnd {
                    match msg.kind {
                        REQUEST_CLOSE => return false,
                        LOST_FOCUS => self.defocus(),
                        WM_KEYDOWN | WM_SYSKEYDOWN => {
                            if let Some(key) = key_code(msg.w, msg.l) {
                                if self.down.insert(key) {
                                    self.pressed.insert(key);
                                    if key == 0xff1b {
                                        if !self.locked {
                                            return false;
                                        }
                                        self.pointer(false);
                                    }
                                }
                            }
                        }
                        WM_KEYUP | WM_SYSKEYUP => {
                            if let Some(key) = key_code(msg.w, msg.l) {
                                self.down.remove(&key);
                            }
                        }
                        WM_LBUTTONDOWN => {
                            self.clicked = true;
                            if self.locked {
                                self.fire = true;
                            } else {
                                self.pointer(true);
                            }
                        }
                        WM_INPUT if self.raw && self.locked => {
                            let mut mouse = RawMouse::default();
                            let mut bytes = size_of::<RawMouse>() as u32;
                            let read = GetRawInputData(
                                msg.l as Handle,
                                0x10000003,
                                std::ptr::from_mut(&mut mouse).cast(),
                                &mut bytes,
                                size_of::<RawHeader>() as u32,
                            );
                            if read == size_of::<RawMouse>() as u32 && mouse.header.kind == 0 {
                                if mouse.flags & 1 != 0 {
                                    absolute = true;
                                } else {
                                    self.dx = self.dx.saturating_add(mouse.dx);
                                    self.dy = self.dy.saturating_add(mouse.dy);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let mut rect = Rect::default();
            if GetClientRect(hwnd, &mut rect) == 0 {
                return false;
            }
            if IsIconic(hwnd) == 0 && rect.width() > 0 && rect.height() > 0 {
                self.width = rect.width().clamp(16, 16384);
                self.height = rect.height().clamp(16, 16384);
            }
            if self.locked {
                if GetCapture() != hwnd || GetForegroundWindow() != hwnd {
                    self.defocus();
                } else {
                    self.center(!self.raw || absolute);
                }
            }
        }
        true
    }
}

fn register_mouse(target: Handle) -> bool {
    let device = RawDevice {
        page: 1,
        usage: 2,
        flags: u32::from(target.is_null()),
        target,
    };
    // SAFETY: RIDEV_REMOVE (1) requires a null target. A system without raw
    // input support can use cursor displacement instead.
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RawDevice>() as u32) != 0 }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.pointer(false);
        if self.raw {
            register_mouse(null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Windows desktop session with an OpenGL 3.3 driver"]
    fn recreate_context_and_capture() {
        for (w, h) in [(31, 23), (20, 39)] {
            let _context = Headless::new(w, h).expect("hidden WGL context");
            assert!(Headless::new(w, h).is_err(), "one context per thread");
            gl::init_device(w, h);
            gl::offscreen().unwrap();
            assert!(gl::offscreen().is_err(), "one offscreen output");
            // Reading binds the same output an actual final pass will draw to.
            let _ = gl::readback();
            // SAFETY: The live context owns this thread's GL table and output.
            unsafe {
                gl::wgl::glClearColor(0.25, 0.5, 0.75, 1.);
                gl::wgl::glClear(0x4000);
            }
            gl::sync();
            let (width, height, pixels) = gl::readback();
            assert_eq!((width, height), (w, h));
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            assert!(pixels.as_chunks::<4>().0.iter().all(|p| p
                .iter()
                .zip([64, 128, 191, 255])
                .all(|(&c, expected)| c.abs_diff(expected) <= 1)));
            assert_eq!(gl::check(), 0);
        }
        assert!(gl::wgl::load_current().is_err(), "context must be released");
    }

    #[test]
    fn desktop_key_translation() {
        assert_eq!(key_code(0x57, 0), Some(b'w' as u64));
        assert_eq!(key_code(0x1b, 0), Some(0xff1b));
        assert_eq!(key_code(0x25, 0), Some(0xff51));
        assert_eq!(key_code(0x28, 0), Some(0xff54));
        assert_eq!(key_code(0x10, 0x36 << 16), Some(0xffe2));
        assert_eq!(key_code(0x7a, 0), Some(0xffc8));
        assert_eq!(key_code(0x0d, 1 << 24), Some(0xff8d));
        assert_eq!(key_code(0x71, 0), None);
    }
}
