//! Made-up audio for tests of dictation, here and in the crates above it:
//! a steady tone, a quiet room, and a stand-in for a voice, as 16 kHz mono
//! samples or as the bytes a window sends.

use crate::vad::RATE;

/// `ms` of a steady 220 Hz tone at `amplitude` of full scale.
pub fn tone(ms: usize, amplitude: f32) -> Vec<i16> {
    (0..ms * RATE / 1000)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            ((t * 220.0 * std::f32::consts::TAU).sin() * amplitude * 32_767.0) as i16
        })
        .collect()
}

/// `ms` of a quiet room.
pub fn hush(ms: usize) -> Vec<i16> {
    tone(ms, 0.001)
}

/// `ms` of a stand-in for a voice: `loud`, dropping to `quiet` (the room,
/// between syllables) for 80 ms of every 400, never at its end when `ms` is
/// a multiple of 100 up to 300 past a multiple of 400.
pub fn voice(ms: usize, loud: f32, quiet: f32) -> Vec<i16> {
    let loud = tone(ms, loud);
    let quiet = tone(ms, quiet);
    (0..loud.len())
        .map(|i| {
            if (4_800..6_080).contains(&(i % 6_400)) {
                quiet[i]
            } else {
                loud[i]
            }
        })
        .collect()
}

/// `ms` of a voice in a quiet room.
pub fn speech(ms: usize) -> Vec<i16> {
    voice(ms, 0.2, 0.001)
}

/// `samples` as a window sends them: little-endian 16-bit.
pub fn pcm(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}
