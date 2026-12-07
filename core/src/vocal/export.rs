//! Export through the existing renderer and verified streaming WAV writer.
use super::*;
use crate::{
    audio::Audio,
    dsp::Renderer,
    export_stream::{measure_written_controlled, wav_spec, Resampler, WavOutput},
    loudness::{LoudnessAnalyzer, LoudnessMetrics},
    model::{Action, Mix},
};
use std::path::Path;
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub path: String,
    pub frames: usize,
    pub sample_rate: u32,
    pub format: String,
    pub loudness: LoudnessMetrics,
    pub elapsed_ms: u128,
}
pub fn frames(audio: &BTreeMap<String, Audio>, mix: &Mix, sr: u32) -> usize {
    let source = audio.values().map(Audio::frames).max().unwrap_or(0);
    let offset = mix
        .vocal
        .tracks
        .values()
        .map(|s| s.offset.max(0.))
        .fold(0., f64::max)
        / 1000.;
    let delay = mix
        .vocal
        .tracks
        .values()
        .filter(|s| s.enabled && s.delay)
        .map(|s| {
            s.delay_ms / 1000.
                * if s.feedback > 0. {
                    (-4. / s.feedback.log10()).ceil().max(1.)
                } else {
                    1.
                }
        })
        .fold(0., f64::max);
    let reverb = if mix.tracks.values().any(|p| p.send > 0.) {
        mix.reverb.decay * 3. + mix.reverb.predelay / 1000.
    } else {
        0.
    };
    source + ((offset + delay.max(reverb)) * sr as f64).ceil() as usize
}
pub fn measure(
    audio: &BTreeMap<String, Audio>,
    mix: &Mix,
    automation: &[Action],
    sr: u32,
    cancel: &mut impl FnMut() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<LoudnessMetrics> {
    let mut r = Renderer::new(audio, mix, automation, sr)?;
    let total = frames(audio, mix, sr);
    let mut meter = LoudnessAnalyzer::new(sr, 2)?;
    let mut block = vec![];
    for i in 0..total {
        if i % 2048 == 0 {
            if cancel() {
                return Err("Cancelado".into());
            }
            progress(i, total)
        }
        block.extend_from_slice(&r.next_frame());
        if block.len() >= 4096 {
            meter.push_interleaved(&block)?;
            block.clear()
        }
    }
    if r.fault {
        return Err("Render não finito".into());
    }
    meter.push_interleaved(&block)?;
    progress(total, total);
    meter.finish()
}
pub fn write(
    path: &Path,
    audio: &BTreeMap<String, Audio>,
    mix: &Mix,
    automation: &[Action],
    sr: u32,
    target: u32,
    format: &str,
    cancel: &mut impl FnMut() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<Report> {
    if ![44100, 48000, 88200, 96000].contains(&target) {
        return Err("Sample rate de export inválido".into());
    }
    if path.exists() {
        return Err("Não sobrescrever export existente".into());
    }
    crate::plan::validate_mix(mix, sr)?;
    let clock = std::time::Instant::now();
    let temporary = path.with_extension(format!("{}.partial", crate::model::id()));
    let result = (|| {
        let spec = wav_spec(target, format, false)?;
        let mut out = WavOutput::new(&temporary, target, format, false)?;
        let mut r = Renderer::new(audio, mix, automation, sr)?;
        let total = frames(audio, mix, sr);
        if total == 0 {
            return Err("Áudio vazio".into());
        }
        let mut resampler = Resampler::new(total, sr, target)?;
        let written = resampler.frames();
        if written as u128 * 2 * (spec.bits_per_sample as u128 / 8) > u32::MAX as u128 - 128 {
            return Err("WAV excede RIFF de 4 GiB; selecione menor sample rate/bit depth. RF64 não implementado.".into());
        }
        let mut chunk = vec![];
        for start in (0..total).step_by(2048) {
            if cancel() {
                return Err("Cancelado".into());
            }
            chunk.clear();
            for _ in start..(start + 2048).min(total) {
                chunk.push(r.next_frame())
            }
            if r.fault {
                return Err("Render não finito".into());
            }
            if sr == target {
                out.push(&chunk)?
            } else {
                resampler.push(&chunk, &mut |f| out.push(f))?
            }
            progress(start + chunk.len(), total * 2)
        }
        if sr != target {
            resampler.finish(&mut |f| out.push(f))?
        }
        out.finish()?;
        let loudness = measure_written_controlled(&temporary, written, spec, cancel, &mut |n| {
            progress(total + n * sr as usize / target as usize, total * 2)
        })?;
        if cancel() {
            return Err("Cancelado".into());
        }
        std::fs::rename(&temporary, path)
            .map_err(|_| "Não foi possível publicar WAV verificado")?;
        let _ = std::fs::remove_file(&temporary);
        Ok(Report {
            path: path.to_string_lossy().into(),
            frames: written,
            sample_rate: target,
            format: format.into(),
            loudness,
            elapsed_ms: clock.elapsed().as_millis(),
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
