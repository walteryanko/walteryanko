//! Offline, on-device four-source separation. Independent of the mixing DSP and LLM.
use std::{
    fs,
    path::{Path, PathBuf},
};
use stempilot_core::{
    audio::{self, Audio},
    Result,
};

pub const MODEL_NAME: &str = "HTDemucs · 4 stems";
pub const MODEL_FILE: &str = "ggml-model-htdemucs-4s-f16.bin";
pub const MODEL_BYTES: u64 = 83_994_361;
pub const MODEL_SHA256: &str = "72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064";
pub const MODEL_URL: &str = "https://huggingface.co/datasets/Retrobear/demucs.cpp/resolve/main/ggml-model-htdemucs-4s-f16.bin?download=true";
pub mod telemetry;
use telemetry::SeparationReport;
mod limits;
pub use limits::{decode_input, INPUT_PCM_BUDGET, MAX_SECONDS};
pub const SEGMENT: usize = 343_980;
pub const SOURCES: [&str; 4] = ["Drums", "Bass", "Other", "Lead Vocal"];

pub mod engine;
pub mod hardware;
pub mod kernel;
mod scheduler;
pub mod turbo;
pub use turbo::{separate_with_options, Event, Mode, Options};
pub fn verify_model(path: &Path) -> Result<()> {
    if fs::metadata(path).map(|m| m.len()).unwrap_or(0) != MODEL_BYTES
        || audio::hash(path)? != MODEL_SHA256
    {
        return Err("Modelo de separação ausente ou corrompido.".into());
    }
    Ok(())
}

/// Compatible entry point; real local CPU inference, review-first project integration.
pub fn separate(
    input: &Path,
    model: &Path,
    output: &Path,
    mut callback: impl FnMut(f32) -> bool,
) -> Result<Vec<PathBuf>> {
    separate_measured(input, model, output, &mut callback).map(|(paths, _)| paths)
}
pub fn separate_measured(
    input: &Path,
    model: &Path,
    output: &Path,
    mut callback: impl FnMut(f32) -> bool,
) -> Result<(Vec<PathBuf>, SeparationReport)> {
    separate_with_options(input, model, output, &Options::default(), |event| {
        callback(match event.phase {
            "separating" => 0.03 + 0.95 * event.fraction.unwrap_or(0.),
            "writing_stems" => 0.99,
            "ready" => 1.,
            _ => 0.0,
        })
    })
}
fn normalization(a: &Audio) -> (f64, f64) {
    let n = a.frames() as f64;
    let mean = (0..a.frames())
        .map(|i| {
            let x = a.frame(i);
            (x[0] + x[1]) * 0.5
        })
        .sum::<f64>()
        / n;
    let variance = (0..a.frames())
        .map(|i| {
            let x = a.frame(i);
            ((x[0] + x[1]) * 0.5 - mean).powi(2)
        })
        .sum::<f64>()
        / (n - 1.0);
    // Anti-phase stereo and silence need a finite normalization fallback.
    let scale = if variance > 1e-16 {
        variance.sqrt()
    } else {
        ((0..a.frames())
            .map(|i| {
                let x = a.frame(i);
                (x[0] * x[0] + x[1] * x[1]) * 0.5
            })
            .sum::<f64>()
            / n)
            .sqrt()
            .max(1e-8)
    };
    (mean, scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_model_is_rejected_before_native_parser() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("model.bin");
        fs::write(&p, b"bad").unwrap();
        assert!(verify_model(&p).is_err());
    }
    #[test]
    fn normalization_handles_silence_and_antiphase() {
        for samples in [vec![0.0; 100], vec![0.5, -0.5].repeat(50)] {
            let a = Audio {
                disk: None,
                samples: std::sync::Arc::new(samples),
                channels: 2,
                sr: 44100,
            };
            let (m, s) = normalization(&a);
            assert!(m.is_finite() && s.is_finite() && s > 0.0);
        }
    }
}
