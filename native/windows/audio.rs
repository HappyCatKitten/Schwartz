//! Event-driven WinMM sink for the shared mixer. At most three 512-frame
//! stereo buffers are submitted. No Rust callback runs on a driver thread.
use super::{Audio, Mixer, Ordering};
use std::cell::{Cell, UnsafeCell};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
const FRAMES: usize = 512;
const BUFFERS: usize = 3;
const RATE: u32 = 48000;
const STILL_PLAYING: u32 = 33;
const HEADER_BYTES: u32 = size_of::<Header>() as u32;

#[repr(C, packed(2))]
struct Format {
    encoding: u16,
    channels: u16,
    rate: u32,
    bytes_per_second: u32,
    bytes_per_frame: u16,
    bits_per_sample: u16,
    extra: u16,
}

#[derive(Default)]
#[repr(C)]
struct Header {
    data: *mut i16,
    length: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut Header,
    reserved: usize,
}

const _: () = {
    assert!(size_of::<Format>() == 18);
    #[cfg(target_pointer_width = "64")]
    assert!(size_of::<Header>() == 48);
};

#[link(name = "winmm")]
extern "system" {
    fn waveOutOpen(
        device: *mut Handle,
        index: u32,
        format: *const Format,
        callback: usize,
        user: usize,
        flags: u32,
    ) -> u32;
    fn waveOutPrepareHeader(device: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutWrite(device: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutUnprepareHeader(device: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutReset(device: Handle) -> u32;
    fn waveOutClose(device: Handle) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(attr: Handle, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn WaitForSingleObject(event: Handle, ms: u32) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
}

struct Buffer {
    // The driver can update a prepared header asynchronously. Ownership of
    // both fields returns only after successful waveOutUnprepareHeader.
    header: UnsafeCell<Header>,
    samples: UnsafeCell<[i16; FRAMES * 2]>,
    prepared: Cell<bool>,
}

struct Sink {
    device: Handle,
    event: Handle,
    buffers: ManuallyDrop<Box<[Buffer; BUFFERS]>>,
}

impl Sink {
    fn open() -> Result<Self, u32> {
        let format = Format {
            encoding: 1,
            channels: 2,
            rate: RATE,
            bytes_per_second: RATE * 4,
            bytes_per_frame: 4,
            bits_per_sample: 16,
            extra: 0,
        };
        // SAFETY: WAVE_MAPPER chooses the default device. CALLBACK_EVENT
        // signals a kernel event rather than invoking application code.
        unsafe {
            let event = CreateEventW(null_mut(), 0, 0, null());
            if event.is_null() {
                return Err(1);
            }
            let mut device = null_mut();
            let error = waveOutOpen(&mut device, u32::MAX, &format, event as usize, 0, 0x50000);
            if error != 0 {
                CloseHandle(event);
                return Err(error);
            }
            Ok(Self {
                device,
                event,
                buffers: ManuallyDrop::new(Box::new(std::array::from_fn(|_| Buffer {
                    header: UnsafeCell::new(Header::default()),
                    samples: UnsafeCell::new([0; FRAMES * 2]),
                    prepared: Cell::new(false),
                }))),
            })
        }
    }

    fn send(&self, audio: &Audio, mixer: &mut Mixer, index: usize) -> Result<bool, u32> {
        let block = &self.buffers[index];
        let header = block.header.get();
        // SAFETY: Heap addresses stay stable for the sink lifetime. Do not
        // read shared flags or touch the samples until the driver releases them.
        unsafe {
            if block.prepared.get() {
                match waveOutUnprepareHeader(self.device, header, HEADER_BYTES) {
                    0 => block.prepared.set(false),
                    STILL_PLAYING => {
                        // A bounded wait also permits clean shutdown on mute.
                        if WaitForSingleObject(self.event, 40) == u32::MAX {
                            return Err(1);
                        }
                        return Ok(false);
                    }
                    code => return Err(code),
                }
            }
            let mut stereo = [0f32; FRAMES * 2];
            mixer.render(audio.next_block(), &mut stereo);
            let samples = &mut *block.samples.get();
            for (dst, sample) in samples.iter_mut().zip(stereo) {
                *dst = (sample.clamp(-1., 1.) * i16::MAX as f32).round() as i16;
            }
            *header = Header {
                data: samples.as_mut_ptr(),
                length: std::mem::size_of_val(samples) as u32,
                ..Header::default()
            };
            let code = waveOutPrepareHeader(self.device, header, HEADER_BYTES);
            if code != 0 {
                return Err(code);
            }
            block.prepared.set(true);
            let code = waveOutWrite(self.device, header, HEADER_BYTES);
            if code != 0 {
                return Err(code);
            }
        }
        Ok(true)
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        // SAFETY: Reset returns all queued headers. If a broken driver refuses
        // to release one, leaking that allocation is safer than freeing live I/O.
        unsafe {
            waveOutReset(self.device);
            let mut held = false;
            for block in self.buffers.iter() {
                if block.prepared.get()
                    && waveOutUnprepareHeader(self.device, block.header.get(), HEADER_BYTES) != 0
                {
                    held = true;
                }
            }
            if waveOutClose(self.device) == 0 {
                CloseHandle(self.event);
            }
            if !held {
                ManuallyDrop::drop(&mut self.buffers);
            }
        }
    }
}

pub(super) fn run(audio: &Audio) -> Result<(), u32> {
    let sink = Sink::open()?;
    let mut mixer = Mixer::new(RATE as f32);
    let mut index = 0;
    while !audio.stop.load(Ordering::Relaxed) {
        if sink.send(audio, &mut mixer, index)? {
            index = (index + 1) % BUFFERS;
        }
    }
    Ok(())
}
