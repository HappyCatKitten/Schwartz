//! Minimal Win32 ABI used by the desktop player. The structures passed by
//! pointer mirror WNDCLASSW, MSG, PIXELFORMATDESCRIPTOR and RAWINPUT.
use std::ffi::{c_char, c_void};

pub type Handle = *mut c_void;
pub type Proc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
pub struct Class {
    pub style: u32,
    pub procedure: Proc,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub name: *const u16,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }
    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Monitor {
    pub size: u32,
    pub bounds: Rect,
    pub work: Rect,
    pub flags: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct Message {
    pub window: Handle,
    pub kind: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub point: Point,
    pub private: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct PixelFormat {
    pub size: u16,
    pub version: u16,
    pub flags: u32,
    pub pixel_type: u8,
    pub color_bits: u8,
    pub channels: [u8; 6],
    pub alpha_bits: u8,
    pub alpha_shift: u8,
    pub accumulation: [u8; 5],
    pub depth_bits: u8,
    pub stencil_bits: u8,
    pub aux: u8,
    pub layer_type: u8,
    pub reserved: u8,
    pub masks: [u32; 3],
}

#[repr(C)]
pub struct RawDevice {
    pub page: u16,
    pub usage: u16,
    pub flags: u32,
    pub target: Handle,
}

#[repr(C)]
#[derive(Default)]
pub struct RawHeader {
    pub kind: u32,
    pub size: u32,
    pub device: Handle,
    pub param: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct RawMouse {
    pub header: RawHeader,
    pub flags: u16,
    pub buttons: u32,
    pub raw_buttons: u32,
    pub dx: i32,
    pub dy: i32,
    pub extra: u32,
}

const _: () = {
    assert!(size_of::<PixelFormat>() == 40);
    assert!(std::mem::offset_of!(PixelFormat, depth_bits) == 23);
    assert!(size_of::<Monitor>() == 40);
    #[cfg(target_pointer_width = "64")]
    {
        assert!(size_of::<Class>() == 72);
        assert!(size_of::<Message>() == 48);
        assert!(size_of::<RawDevice>() == 16);
        assert!(size_of::<RawMouse>() == 48);
        assert!(std::mem::offset_of!(RawMouse, dx) == 36);
    }
};

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    pub fn GetCurrentThreadId() -> u32;
}

#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDPIAware() -> i32;
    pub fn RegisterClassW(class: *const Class) -> u16;
    pub fn UnregisterClassW(class: *const u16, instance: Handle) -> i32;
    pub fn DefWindowProcW(window: Handle, kind: u32, w: usize, l: isize) -> isize;
    pub fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    pub fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, extended: u32) -> i32;
    pub fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Handle;
    pub fn DestroyWindow(window: Handle) -> i32;
    pub fn GetDC(window: Handle) -> Handle;
    pub fn ReleaseDC(window: Handle, dc: Handle) -> i32;
    pub fn GetForegroundWindow() -> Handle;
    pub fn GetClientRect(window: Handle, rect: *mut Rect) -> i32;
    pub fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
    pub fn GetWindowLongPtrW(window: Handle, index: i32) -> isize;
    pub fn SetWindowLongPtrW(window: Handle, index: i32, value: isize) -> isize;
    pub fn SetWindowPos(
        window: Handle,
        after: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    pub fn MonitorFromWindow(window: Handle, flags: u32) -> Handle;
    pub fn GetMonitorInfoW(monitor: Handle, info: *mut Monitor) -> i32;
    pub fn SetWindowTextW(window: Handle, title: *const u16) -> i32;
    pub fn ShowWindow(window: Handle, command: i32) -> i32;
    pub fn IsIconic(window: Handle) -> i32;
    pub fn PostMessageW(window: Handle, kind: u32, w: usize, l: isize) -> i32;
    pub fn PeekMessageW(
        message: *mut Message,
        window: Handle,
        low: u32,
        high: u32,
        remove: u32,
    ) -> i32;
    pub fn TranslateMessage(message: *const Message) -> i32;
    pub fn DispatchMessageW(message: *const Message) -> isize;
    pub fn RegisterRawInputDevices(devices: *const RawDevice, count: u32, size: u32) -> i32;
    pub fn GetRawInputData(
        input: Handle,
        command: u32,
        data: Handle,
        size: *mut u32,
        header: u32,
    ) -> u32;
    pub fn ClientToScreen(window: Handle, point: *mut Point) -> i32;
    pub fn GetCursorPos(point: *mut Point) -> i32;
    pub fn SetCursorPos(x: i32, y: i32) -> i32;
    pub fn ShowCursor(show: i32) -> i32;
    pub fn ClipCursor(bounds: *const Rect) -> i32;
    pub fn SetCapture(window: Handle) -> Handle;
    pub fn GetCapture() -> Handle;
    pub fn ReleaseCapture() -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn ChoosePixelFormat(dc: Handle, pixel: *const PixelFormat) -> i32;
    pub fn SetPixelFormat(dc: Handle, index: i32, pixel: *const PixelFormat) -> i32;
    pub fn SwapBuffers(dc: Handle) -> i32;
}

#[link(name = "opengl32")]
extern "system" {
    pub fn wglCreateContext(dc: Handle) -> Handle;
    pub fn wglMakeCurrent(dc: Handle, context: Handle) -> i32;
    pub fn wglDeleteContext(context: Handle) -> i32;
    pub fn wglGetCurrentContext() -> Handle;
    pub fn wglGetProcAddress(name: *const c_char) -> *const c_void;
}
