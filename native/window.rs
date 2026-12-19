//! Platform entry point shared by the desktop player and native benchmarks.
#[cfg(windows)]
#[path = "windows/window.rs"]
mod win32;
#[cfg(windows)]
pub use win32::*;

#[cfg(not(windows))]
use std::collections::HashSet;
#[cfg(not(windows))]
use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CString};
#[cfg(not(windows))]
use std::ptr::{null, null_mut};
#[cfg(not(windows))]
type Handle = *mut c_void;
#[cfg(not(windows))]
type Xid = c_ulong;

#[cfg(not(windows))]
#[link(name = "libEGL.so.1", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn eglGetPlatformDisplay(platform: u32, display: Handle, attrs: *const isize) -> Handle;
    fn eglInitialize(display: Handle, a: *mut i32, b: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(
        display: Handle,
        attrs: *const i32,
        configs: *mut Handle,
        limit: i32,
        count: *mut i32,
    ) -> u32;
    fn eglCreatePbufferSurface(display: Handle, config: Handle, attrs: *const i32) -> Handle;
    fn eglCreateContext(
        display: Handle,
        config: Handle,
        other: Handle,
        attrs: *const i32,
    ) -> Handle;
    fn eglMakeCurrent(display: Handle, draw: Handle, read: Handle, context: Handle) -> u32;
    fn eglTerminate(display: Handle) -> u32;
}
#[cfg(not(windows))]
pub struct Headless(Handle);
#[cfg(not(windows))]
impl Headless {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            let display = eglGetPlatformDisplay(0x31dd, null_mut(), null());
            if display.is_null() || eglInitialize(display, null_mut(), null_mut()) == 0 {
                return Err("EGL needs a surfaceless display for --headless.".into());
            }
            let host = Self(display);
            let mut cfg = null_mut();
            let mut count = 0;
            let attrs = [
                0x3033, 1, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038,
            ];
            if eglBindAPI(0x30a2) == 0
                || eglChooseConfig(display, attrs.as_ptr(), &mut cfg, 1, &mut count) == 0
                || count == 0
            {
                return Err("No EGL OpenGL configuration.".into());
            }
            let surface = eglCreatePbufferSurface(
                display,
                cfg,
                [0x3057, width, 0x3056, height, 0x3038].as_ptr(),
            );
            let context = eglCreateContext(
                display,
                cfg,
                null_mut(),
                [0x3098, 3, 0x30fb, 3, 0x3038].as_ptr(),
            );
            if surface.is_null()
                || context.is_null()
                || eglMakeCurrent(display, surface, surface, context) == 0
            {
                return Err("No OpenGL 3.3 EGL context.".into());
            }
            Ok(host)
        }
    }
}
#[cfg(not(windows))]
impl Drop for Headless {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(self.0, null_mut(), null_mut(), null_mut());
            eglTerminate(self.0);
        }
    }
}

#[cfg(not(windows))]
#[repr(C)]
struct VisualInfo {
    visual: Handle,
    id: Xid,
    screen: c_int,
    depth: c_int,
    class: c_int,
    red: Xid,
    green: Xid,
    blue: Xid,
    bits: c_int,
    rgb: c_int,
}
#[cfg(not(windows))]
#[repr(C)]
struct Attributes {
    bg_pix: Xid,
    bg_pixel: Xid,
    border_pix: Xid,
    border_pixel: Xid,
    bit_gravity: c_int,
    win_gravity: c_int,
    store: c_int,
    planes: Xid,
    pixel: Xid,
    save: c_int,
    events: c_long,
    propagate: c_long,
    override_redirect: c_int,
    cmap: Xid,
    cursor: Xid,
}
#[cfg(not(windows))]
#[repr(C)]
struct KeyEvent {
    kind: c_int,
    serial: Xid,
    send: c_int,
    display: Handle,
    window: Xid,
    root: Xid,
    child: Xid,
    time: Xid,
    x: c_int,
    y: c_int,
    root_x: c_int,
    root_y: c_int,
    state: u32,
    code: u32,
    same_screen: c_int,
}
#[cfg(not(windows))]
#[repr(C)]
struct Configure {
    kind: c_int,
    serial: Xid,
    send: c_int,
    display: Handle,
    event: Xid,
    window: Xid,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
}
#[cfg(not(windows))]
#[repr(C)]
struct ClientMessage {
    kind: c_int,
    serial: Xid,
    send: c_int,
    display: Handle,
    window: Xid,
    message: Xid,
    format: c_int,
    data: [c_long; 5],
}
#[cfg(not(windows))]
#[repr(C)]
struct XColor {
    pixel: Xid,
    red: u16,
    green: u16,
    blue: u16,
    flags: u8,
    pad: u8,
}
#[cfg(not(windows))]
#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const c_char) -> Handle;
    fn XDefaultScreen(display: Handle) -> i32;
    fn XRootWindow(display: Handle, screen: i32) -> Xid;
    fn XDisplayWidth(display: Handle, screen: i32) -> i32;
    fn XDisplayHeight(display: Handle, screen: i32) -> i32;
    fn XResizeWindow(display: Handle, window: Xid, width: u32, height: u32) -> i32;
    fn XSendEvent(
        display: Handle,
        window: Xid,
        propagate: i32,
        mask: c_long,
        event: *mut c_long,
    ) -> i32;
    fn XCreateColormap(display: Handle, root: Xid, visual: Handle, alloc: i32) -> Xid;
    fn XCreateWindow(
        display: Handle,
        root: Xid,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        border: u32,
        depth: i32,
        class: u32,
        visual: Handle,
        mask: Xid,
        attributes: *mut Attributes,
    ) -> Xid;
    fn XCreateBitmapFromData(
        display: Handle,
        window: Xid,
        src: *const c_char,
        w: u32,
        h: u32,
    ) -> Xid;
    fn XCreatePixmapCursor(
        display: Handle,
        a: Xid,
        b: Xid,
        c: *mut XColor,
        d: *mut XColor,
        x: u32,
        y: u32,
    ) -> Xid;
    fn XFreePixmap(display: Handle, id: Xid) -> i32;
    fn XFree(ptr: Handle) -> i32;
    fn XMapWindow(display: Handle, window: Xid) -> i32;
    fn XStoreName(display: Handle, window: Xid, title: *const c_char) -> i32;
    fn XSetWMProtocols(display: Handle, window: Xid, protocols: *mut Xid, count: i32) -> i32;
    fn XInternAtom(display: Handle, name: *const c_char, only_if_exists: i32) -> Xid;
    fn XPending(display: Handle) -> i32;
    fn XNextEvent(display: Handle, event: *mut c_long) -> i32;
    fn XLookupKeysym(event: *mut KeyEvent, index: i32) -> Xid;
    fn XkbSetDetectableAutoRepeat(display: Handle, on: i32, supported: *mut i32) -> i32;
    fn XWarpPointer(
        display: Handle,
        source: Xid,
        dest: Xid,
        a: i32,
        b: i32,
        c: u32,
        d: u32,
        x: i32,
        y: i32,
    ) -> i32;
    fn XGrabPointer(
        display: Handle,
        window: Xid,
        owner: i32,
        mask: u32,
        pointer: i32,
        keyboard: i32,
        confine: Xid,
        cursor: Xid,
        time: Xid,
    ) -> i32;
    fn XUngrabPointer(display: Handle, time: Xid) -> i32;
    fn XCloseDisplay(display: Handle) -> i32;
}
#[cfg(not(windows))]
#[link(name = "GL")]
extern "C" {
    fn glXChooseVisual(display: Handle, screen: i32, attrs: *mut i32) -> *mut VisualInfo;
    fn glXCreateContext(
        display: Handle,
        vis: *mut VisualInfo,
        other: Handle,
        direct: i32,
    ) -> Handle;
    fn glXMakeCurrent(display: Handle, window: Xid, context: Handle) -> i32;
    fn glXSwapBuffers(display: Handle, window: Xid);
    fn glXDestroyContext(display: Handle, context: Handle);
}
#[cfg(not(windows))]
pub struct Window {
    display: Handle,
    window: Xid,
    context: Handle,
    close: Xid,
    cursor: Xid,
    restore_size: Option<(i32, i32)>,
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
#[cfg(not(windows))]
impl Window {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            let display = XOpenDisplay(null());
            if display.is_null() {
                return Err("No X11 display. Use --headless for offline rendering.".into());
            }
            let screen = XDefaultScreen(display);
            let root = XRootWindow(display, screen);
            let vis = glXChooseVisual(display, screen, [4, 5, 8, 8, 9, 8, 10, 8, 0].as_mut_ptr());
            if vis.is_null() {
                return Err("GLX could not select an RGB visual.".into());
            }
            let mut attrs: Attributes = std::mem::zeroed();
            attrs.cmap = XCreateColormap(display, root, (*vis).visual, 0);
            attrs.events = 1 | 2 | 4 | 8 | 64 | (1 << 17) | (1 << 21);
            let window = XCreateWindow(
                display,
                root,
                0,
                0,
                width as u32,
                height as u32,
                0,
                (*vis).depth,
                1,
                (*vis).visual,
                (1 << 13) | (1 << 11),
                &mut attrs,
            );
            let context = glXCreateContext(display, vis, null_mut(), 1);
            XFree(vis.cast());
            if context.is_null() || glXMakeCurrent(display, window, context) == 0 {
                return Err("GLX context creation failed.".into());
            }
            let mut close = XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0);
            XSetWMProtocols(display, window, &mut close, 1);
            let pixmap = XCreateBitmapFromData(display, window, [0 as c_char; 8].as_ptr(), 8, 8);
            let mut black: XColor = std::mem::zeroed();
            let mut white: XColor = std::mem::zeroed();
            let cursor = XCreatePixmapCursor(display, pixmap, pixmap, &mut black, &mut white, 0, 0);
            XFreePixmap(display, pixmap);
            let mut supported = 0;
            XkbSetDetectableAutoRepeat(display, 1, &mut supported);
            XStoreName(display, window, c"Schwartz Engine".as_ptr());
            XMapWindow(display, window);
            Ok(Self {
                display,
                window,
                context,
                close,
                cursor,
                width,
                height,
                down: HashSet::new(),
                restore_size: None,
                pressed: HashSet::new(),
                dx: 0,
                dy: 0,
                fire: false,
                locked: false,
                clicked: false,
                focus_lost: false,
            })
        }
    }
    pub fn key(&self, code: u8) -> bool {
        self.down.contains(&(code as u64))
    }
    pub fn tap(&self, code: u8) -> bool {
        self.pressed.contains(&(code as u64))
    }
    pub fn title(&self, text: &str) {
        if let Ok(c) = CString::new(text) {
            unsafe {
                XStoreName(self.display, self.window, c.as_ptr());
            }
        }
    }
    pub fn swap(&self) {
        unsafe {
            glXSwapBuffers(self.display, self.window);
        }
    }
    pub fn pointer(&mut self, lock: bool) {
        if lock == self.locked {
            return;
        }
        unsafe {
            if lock {
                self.locked = XGrabPointer(
                    self.display,
                    self.window,
                    0,
                    4 | 8 | 64,
                    1,
                    1,
                    self.window,
                    self.cursor,
                    0,
                ) == 0;
                if self.locked {
                    XWarpPointer(
                        self.display,
                        0,
                        self.window,
                        0,
                        0,
                        0,
                        0,
                        self.width / 2,
                        self.height / 2,
                    );
                }
            } else {
                XUngrabPointer(self.display, 0);
                self.locked = false;
            }
        }
        self.dx = 0;
        self.dy = 0;
    }

    pub fn toggle_fullscreen(&mut self) {
        unsafe {
            let screen = XDefaultScreen(self.display);
            let state = XInternAtom(self.display, c"_NET_WM_STATE".as_ptr(), 1);
            let full = XInternAtom(self.display, c"_NET_WM_STATE_FULLSCREEN".as_ptr(), 1);
            if state == 0 || full == 0 {
                // A bare X server (including Xvfb) has no window manager.
                let (w, h) = self.restore_size.take().unwrap_or_else(|| {
                    self.restore_size = Some((self.width, self.height));
                    (
                        XDisplayWidth(self.display, screen),
                        XDisplayHeight(self.display, screen),
                    )
                });
                XResizeWindow(self.display, self.window, w as u32, h as u32);
                return;
            }
            let mut event = [0 as c_long; 24];
            // EWMH _NET_WM_STATE_TOGGLE lets the WM restore the old geometry.
            event
                .as_mut_ptr()
                .cast::<ClientMessage>()
                .write(ClientMessage {
                    kind: 33,
                    serial: 0,
                    send: 1,
                    display: self.display,
                    window: self.window,
                    message: state,
                    format: 32,
                    data: [2, full as c_long, 0, 1, 0],
                });
            XSendEvent(
                self.display,
                XRootWindow(self.display, screen),
                0,
                (1 << 20) | (1 << 19),
                event.as_mut_ptr(),
            );
        }
    }
    pub fn poll(&mut self) -> bool {
        self.dx = 0;
        self.dy = 0;
        self.fire = false;
        self.clicked = false;
        self.focus_lost = false;
        self.pressed.clear();
        let mut center = false;
        unsafe {
            while XPending(self.display) > 0 {
                let mut event = [0 as c_long; 24];
                XNextEvent(self.display, event.as_mut_ptr());
                let kind = event[0] as i32;
                match kind {
                    2 | 3 => {
                        let key = XLookupKeysym(event.as_mut_ptr().cast(), 0);
                        if kind == 2 {
                            if self.down.insert(key) {
                                self.pressed.insert(key);
                            }
                            if key == 0xff1b {
                                if self.locked {
                                    self.pointer(false);
                                } else {
                                    return false;
                                }
                            }
                        } else {
                            self.down.remove(&key);
                        }
                    }
                    4 => {
                        if event.as_ptr().cast::<KeyEvent>().read().code != 1 {
                            continue;
                        }
                        self.clicked = true;
                        if !self.locked {
                            self.pointer(true);
                            center = true;
                        } else {
                            self.fire = true;
                        }
                    }
                    6 if self.locked && !center => {
                        let motion = &*event.as_ptr().cast::<KeyEvent>();
                        if motion.x != self.width / 2 || motion.y != self.height / 2 {
                            self.dx = motion.x - self.width / 2;
                            self.dy = motion.y - self.height / 2;
                        }
                    }
                    10 => {
                        self.down.clear();
                        self.focus_lost |= self.locked;
                        self.pointer(false);
                    }
                    22 => {
                        let cfg = &*event.as_ptr().cast::<Configure>();
                        self.width = cfg.w.max(16);
                        self.height = cfg.h.max(16);
                    }
                    33 => {
                        let message = &*event.as_ptr().cast::<ClientMessage>();
                        if message.data[0] as Xid == self.close {
                            return false;
                        }
                    }
                    _ => {}
                }
            }
            if self.locked && !center && (self.dx != 0 || self.dy != 0) {
                XWarpPointer(
                    self.display,
                    0,
                    self.window,
                    0,
                    0,
                    0,
                    0,
                    self.width / 2,
                    self.height / 2,
                );
            }
        }
        true
    }
}
#[cfg(not(windows))]
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            XUngrabPointer(self.display, 0);
            glXMakeCurrent(self.display, 0, null_mut());
            glXDestroyContext(self.display, self.context);
            XCloseDisplay(self.display);
        }
    }
}
