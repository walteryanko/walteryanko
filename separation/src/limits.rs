//! Shared admission policy for separation and the preserved original master.
use std::path::Path;
use stempilot_core::{audio::{self, Audio}, Result};

pub const MAX_SECONDS: f64 = 600.0;
// 600 s × 48,000 frames/s × 2 channels × sizeof(f32) = 230,400,000 B.
// Keep a bounded allowance above that size for supported input decoder framing.
pub const INPUT_PCM_BUDGET: usize = 256 * 1024 * 1024;

pub fn decode_input(path: &Path) -> Result<Audio> {
    let audio = audio::decode(path, INPUT_PCM_BUDGET)?;
    // Compare integer frame counts: exactly 10:00 is accepted; one extra frame
    // is rejected. Never truncate, pad, or discard input to fit the limit.
    if audio.frames() < 2 || audio.frames() as u64 > audio.sr as u64 * MAX_SECONDS as u64 {
        return Err("Separe músicas de até 10 minutos, com pelo menos duas amostras.".into());
    }
    Ok(audio)
}
