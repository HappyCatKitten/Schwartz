//! A single device-rate stereo bus for a host-supplied PCM stream. All
//! producer operations occur on the mixer owner's thread between blocks.
use super::Mixer;

/// Hard ceiling of 4 MiB of interleaved stereo f32 data per mixer.
pub const MAX_MUSIC_FRAMES: usize = 524_288;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicStats {
    /// Allocated capacity and current occupancy, both in stereo frames.
    pub capacity: usize,
    pub queued: usize,
    /// Frames consumed from the producer, excluding silence and fades.
    pub played: u64,
    /// Number of interruptions, independent of the output block size.
    pub underruns: u64,
    /// Total missing frames after first playback, excluding normal EOF.
    pub missing: u64,
    /// Awaiting more PCM after running dry.
    pub starved: bool,
    /// End requested, all queued frames and the release fade completed.
    pub ended: bool,
}

#[derive(Default)]
pub(super) struct Music {
    ring: Box<[[f32; 2]]>,
    stats: MusicStats,
    head: usize,
    eof: bool,
    gain: f32,
    target: f32,
    slew: f32,
    ramp: u32,
    remaining: u32,
    releasing: bool,
    anchor: [f32; 2],
    last: [f32; 2],
}

impl Mixer {
    /// Allocate or replace the music bus. The queue stays idle until its
    /// first accepted PCM frame. An invalid request preserves the old bus.
    pub fn configure_music(&mut self, capacity: usize, gain: f32) -> Result<(), &'static str> {
        if !(1..=MAX_MUSIC_FRAMES).contains(&capacity) {
            return Err("Invalid music capacity");
        }
        check_gain(gain)?;
        self.music = Music {
            ring: vec![[0.; 2]; capacity].into_boxed_slice(),
            stats: MusicStats {
                capacity,
                ..Default::default()
            },
            gain,
            target: gain,
            slew: super::dsp::pole(self.rate, 20.),
            ramp: (self.rate * 0.003).round() as u32,
            ..Default::default()
        };
        Ok(())
    }

    /// Enqueue interleaved L/R pairs at the mixer's rate. Returns the number
    /// of **frames** accepted. Retain the suffix beginning at 2 * accepted
    /// for the next call. Odd lengths, EOF and a missing bus return zero.
    pub fn push_music(&mut self, stereo: &[f32]) -> usize {
        let q = &mut self.music;
        if q.eof || !stereo.len().is_multiple_of(2) {
            return 0;
        }
        let count = (stereo.len() / 2).min(q.stats.capacity - q.stats.queued);
        if count == 0 {
            return 0;
        }
        let mut tail = (q.head + q.stats.queued) % q.stats.capacity;
        for frame in stereo.as_chunks::<2>().0.iter().take(count) {
            q.ring[tail] = frame.map(|s| if s.is_finite() { s.clamp(-1., 1.) } else { 0. });
            tail += 1;
            if tail == q.stats.capacity {
                tail = 0;
            }
        }
        q.stats.queued += count;
        count
    }

    /// Smoothly change music gain without changing cue or ambient levels.
    pub fn set_music_gain(&mut self, gain: f32) -> Result<(), &'static str> {
        check_gain(gain)?;
        if self.music.stats.capacity == 0 {
            return Err("No music bus");
        }
        self.music.target = gain;
        Ok(())
    }

    /// Mark the last queued frame as the end. Drain the queue and fade out.
    /// Additional PCM requires a fresh call to [Mixer::configure_music].
    pub fn finish_music(&mut self) {
        let q = &mut self.music;
        if q.stats.capacity == 0 || q.eof {
            return;
        }
        q.eof = true;
        q.stats.starved = false;
        q.stats.ended =
            q.stats.queued == 0 && (q.stats.played == 0 || q.releasing && q.remaining == 0);
    }

    /// Immediately discard pending PCM and release storage and counters.
    pub fn stop_music(&mut self) {
        self.music = Music::default();
    }

    pub fn music_stats(&self) -> MusicStats {
        self.music.stats
    }
}

fn check_gain(gain: f32) -> Result<(), &'static str> {
    if !(0.0..=2.0).contains(&gain) {
        return Err("Music gain must be between zero and two");
    }
    Ok(())
}

impl Music {
    #[inline]
    pub(super) fn next(&mut self) -> [f32; 2] {
        let stats = &mut self.stats;
        if stats.capacity == 0 || stats.ended {
            return [0.; 2];
        }
        self.gain += (self.target - self.gain) * self.slew;
        if stats.queued == 0 {
            if stats.played == 0 {
                return [0.; 2];
            }
            if !self.eof {
                stats.missing = stats.missing.saturating_add(1);
                if !stats.starved {
                    stats.starved = true;
                    stats.underruns = stats.underruns.saturating_add(1);
                }
            }
            // Ramp from the last real sample to true silence. A new
            // interruption during a recovery starts at the audible value.
            if !self.releasing {
                self.releasing = true;
                self.anchor = self.last;
                self.remaining = self.ramp;
            }
            if self.remaining > 0 {
                self.remaining -= 1;
                let t = self.remaining as f32 / self.ramp as f32;
                self.last = self.anchor.map(|x| x * t);
            }
            stats.ended = self.eof && self.remaining == 0;
            return self.last;
        }
        if self.releasing || stats.played == 0 {
            self.anchor = self.last;
            self.remaining = self.ramp;
            self.releasing = false;
            stats.starved = false;
        }
        let frame = self.ring[self.head];
        self.head += 1;
        if self.head == stats.capacity {
            self.head = 0;
        }
        stats.queued -= 1;
        stats.played = stats.played.saturating_add(1);
        self.last = frame.map(|s| s * self.gain);
        if self.remaining > 0 {
            self.remaining -= 1;
            let t = self.remaining as f32 / self.ramp as f32;
            self.last = [0, 1].map(|i| self.anchor[i] * t + self.last[i] * (1. - t));
        }
        self.last
    }
}
