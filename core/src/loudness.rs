//! Audio adapters for the shared, standards-based background loudness meter.
#[path = "loudness_meter.rs"]
mod meter;
use crate::{audio::Audio, Result};
pub use meter::{analyze_interleaved, LoudnessAnalyzer, LoudnessMetrics};

pub fn analyze(audio: &Audio) -> Result<LoudnessMetrics> {
    let mut meter = LoudnessAnalyzer::new(audio.sr, audio.channels)?;
    let mut chunk = [0f32; 4096];
    for start in (0..audio.frames()).step_by(2048) {
        let n = 2048.min(audio.frames()-start);
        for i in 0..n {
            let f = audio.frame(start+i);
            for ch in 0..audio.channels { chunk[i*audio.channels+ch] = f[ch] as f32; }
        }
        audio.check()?;
        meter.push_interleaved(&chunk[..n*audio.channels])?;
    }
    meter.finish()
}

/// Analyze stereo frames without allocating a second full-length audio buffer.
pub fn analyze_stereo(frames: &[[f32; 2]], sample_rate: u32) -> Result<LoudnessMetrics> {
    let mut meter = LoudnessAnalyzer::new(sample_rate, 2)?;
    let mut chunk = [0.0f32; 4096];
    for frames in frames.chunks(2048) {
        for (i, frame) in frames.iter().enumerate() {
            chunk[2 * i] = frame[0];
            chunk[2 * i + 1] = frame[1];
        }
        meter.push_interleaved(&chunk[..frames.len() * 2])?;
    }
    meter.finish()
}
