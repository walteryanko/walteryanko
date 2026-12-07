//! The WAV is rendered from the same Renderer as playback; monitor compensation
//! and TranslationMonitor are deliberately excluded. Reports measure the written WAV.
use crate::{
    audio::{self, Audio},
    dsp, export_stream,
    loudness::LoudnessMetrics,
    master_analysis::RenderStream,
    model::*,
    project, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportOptions {
    pub name: String,
    pub sample_rate: u32,
    pub format: String,
    pub dither: bool,
    pub mode: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MasterReport {
    pub format_version: u32,
    pub project_id: String,
    pub version_id: String,
    pub export_mode: String,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub sample_format: String,
    pub dither: String,
    pub resampled: bool,
    pub metrics: LoudnessMetrics,
    pub sample_clipping: bool,
    pub intersample_over: bool,
    pub master_chain: crate::mastering::MasterState,
    pub target: crate::master_plan::MasterTarget,
    pub pre_master_gain_db: f64,
    pub monitoring_excluded: bool,
    pub warnings: Vec<String>,
    pub file_sha256: String,
}
/// Longest decoded source determines the timeline, never summed stem duration.
/// Seven seconds cover the maximum effect tail; 16 MiB covers DSP/FFT scratch.
const WORKER_SCRATCH_BYTES: usize = 16 * 1024 * 1024;
fn buffer_bytes(
    audios: &BTreeMap<String, Audio>,
    sr: u32,
    output_sr: u32,
    buffers: usize,
) -> usize {
    let source_frames = audios.values().map(Audio::frames).max().unwrap_or(0);
    let frames = source_frames.saturating_add((sr as usize).saturating_mul(7));
    let pcm = ((frames as f64 / sr.max(1) as f64) * sr.max(output_sr) as f64 * 8.0).ceil() as usize;
    pcm.saturating_mul(buffers)
        .saturating_add(WORKER_SCRATCH_BYTES)
}
/// Reservation for legacy full-render compatibility APIs.
/// Background Master measurement uses master_analysis without full rendered PCM.
pub fn render_buffer_bytes(audios: &BTreeMap<String, Audio>, sr: u32) -> usize {
    buffer_bytes(audios, sr, sr, 1)
}
/// Legacy reservation for callers which still render full PCM.
/// Smart Export uses streaming_working_buffer_bytes instead.
pub fn working_buffer_bytes(audios: &BTreeMap<String, Audio>, sr: u32, output_sr: u32) -> usize {
    buffer_bytes(audios, sr, output_sr, 2)
}
/// Fixed DSP/output/verification allowance; independent of programme duration.
/// The source PCM remains resident/shared and is not copied by Smart Export.
pub fn streaming_working_buffer_bytes() -> usize {
    WORKER_SCRATCH_BYTES
}
pub fn effective_mix(p: &Project) -> Mix {
    let mut mix = p.mix.clone();
    if !p.feature_flags.mastering_v2 {
        mix.mastering.enabled = false;
    }
    mix
}
pub fn render_mix(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    mode: &str,
) -> Result<Vec<[f32; 2]>> {
    let mix = mix_for_mode(p, mode)?;
    dsp::render(audios, &mix, &p.automation, p.sample_rate, true)
}
/// Shared state selection for export and bounded-memory analysis.
pub fn mix_for_mode(p: &Project, mode: &str) -> Result<Mix> {
    let mut mix = effective_mix(p);
    match mode {
        "master" => {}
        "pre_master" => mix.mastering.enabled = false,
        "instrumental" | "acapella" => {
            for t in &p.tracks {
                if crate::vocal::ROLES.contains(&t.role.as_str()) == (mode == "instrumental") {
                    if let Some(v) = mix.tracks.get_mut(&t.id) {
                        v.mute = true;
                        v.solo = false;
                    }
                }
            }
        }
        _ => return Err("Modo de render desconhecido".into()),
    }
    Ok(mix)
}
pub fn write_wav(
    path: &Path,
    frames: &[[f32; 2]],
    sr: u32,
    format: &str,
    dither: bool,
) -> Result<()> {
    // Keep the legacy preflight contract for standalone/fixture callers.
    export_stream::wav_spec(sr, format, dither)?;
    if frames
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() >= 1.0)
    {
        return Err("Clipping ou sample inválido: reduza o output antes de exportar".into());
    }
    let mut writer = export_stream::WavOutput::new(path, sr, format, dither)?;
    writer.push(frames)?;
    writer.finish()
}

pub fn export(
    root: &Path,
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    options: &ExportOptions,
) -> Result<(PathBuf, PathBuf, MasterReport)> {
    export_controlled(root, p, audios, options, &mut || false, &mut |_, _, _| {})
}
pub fn export_controlled(root: &Path, p: &Project, audios: &BTreeMap<String, Audio>, options: &ExportOptions, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize, usize, &str)) -> Result<(PathBuf, PathBuf, MasterReport)> {
    if audios.is_empty() {
        return Err("Importe áudio antes de exportar".into());
    }
    if ![44100, 48000].contains(&options.sample_rate) {
        return Err("Export suporta 44.1/48 kHz".into());
    }
    let spec = export_stream::wav_spec(options.sample_rate, &options.format, options.dither)?;
    let resident_bytes = audios
        .values()
        .try_fold(0usize, |sum, a| sum.checked_add(a.bytes()))
        .ok_or("Reserva PCM inválida")?;
    if resident_bytes.saturating_add(streaming_working_buffer_bytes()) > project::MEMORY_BUDGET {
        return Err(
            "Sem margem para o worker de export; PCM residente próximo do limite do projeto".into(),
        );
    }
    let stream = RenderStream::new(p, audios, &options.mode)?;
    let output_frames = (stream.frames() as f64 * options.sample_rate as f64 / p.sample_rate as f64)
        .round() as usize;
    if output_frames == 0 {
        return Err("Não há samples para exportar".into());
    }
    // Hound writes RIFF/WAV, not RF64. Reject unrepresentable files before writing.
    if output_frames as u128 * 2 * (spec.bits_per_sample / 8) as u128 > u32::MAX as u128 - 128 {
        return Err("WAV excede o limite RIFF de 4 GiB; RF64 não é suportado nesta versão".into());
    }
    let version_id = p
        .versions
        .get(p.version_index)
        .ok_or("Versão do projeto inválida")?
        .id
        .clone();
    project::private_dir(root,"exports")?;
    let stem = format!(
        "{}-{}-{}",
        project::safe_name(&options.name),
        now(),
        &id()[..8]
    );
    let path = root.join("exports").join(format!("{stem}.wav"));
    let report_path = path.with_extension("master-report.json");
    let tmp = path.with_extension("part.wav");
    let result = (|| {
        let mut writer = export_stream::WavOutput::new(
            &tmp,
            options.sample_rate,
            &options.format,
            options.dither,
        )?;
        let total = stream.frames();
        let mut processed = 0usize;
        if options.sample_rate == p.sample_rate {
            stream.run(cancel, &mut |frames| { writer.push(frames)?; processed += frames.len(); progress(processed, total, "render"); Ok(()) })?;
        } else {
            let mut resampler =
                export_stream::Resampler::new(stream.frames(), p.sample_rate, options.sample_rate)?;
            debug_assert_eq!(resampler.frames(), output_frames);
            stream.run(cancel, &mut |frames| {
                resampler.push(frames, &mut |out| writer.push(out))?;
                processed += frames.len(); progress(processed, total, "render"); Ok(())
            })?;
            resampler.finish(&mut |out| writer.push(out))?;
        }
        writer.finish()?;
        progress(0, output_frames, "verification");
        let metrics = export_stream::measure_written_controlled(&tmp, output_frames, spec, cancel, &mut |n| progress(n, output_frames, "verification"))?;
        if cancel() { return Err("Exportação cancelada; WAV não publicado".into()); }
        let mut chain = effective_mix(p).mastering;
        if options.mode == "pre_master" {
            chain.enabled = false;
        }
        let mut warnings = vec![];
        if options.sample_rate != p.sample_rate {
            warnings.push(
                "Resampling sinc 64 taps após master; medições correspondem ao WAV final.".into(),
            );
        }
        if metrics.true_peak_dbtp.map(|x| x > 0.0).unwrap_or(false) {
            warnings.push("True peak acima de 0 dBTP: considere reduzir output/ceiling.".into());
        }
        if chain.enabled && chain.limiter.enabled {
            if let Some(peak) = metrics.true_peak_dbtp {
                if peak > chain.limiter.ceiling + 0.1 {
                    warnings.push(format!("Pico verdadeiro medido {:.2} dBTP excede o ceiling configurado {:.2} dBTP. Limiter 4x experimental: revise output/ceiling; nenhuma normalização oculta foi aplicada.",peak,chain.limiter.ceiling));
                }
            }
        }
        if !metrics.lra_is_stable {
            warnings.push("LRA em programa curto: interprete com cautela.".into());
        }
        let report = MasterReport {
            format_version: 1,
            project_id: p.id.clone(),
            version_id: version_id.clone(),
            export_mode: options.mode.clone(),
            sample_rate: options.sample_rate,
            bits_per_sample: if options.format == "pcm16" {
                16
            } else if options.format == "pcm24" {
                24
            } else {
                32
            },
            sample_format: options.format.clone(),
            dither: if options.dither {
                "TPDF deterministic, 1 LSB peak".into()
            } else {
                "none".into()
            },
            resampled: options.sample_rate != p.sample_rate,
            sample_clipping: metrics.clipped_samples > 0,
            intersample_over: metrics.true_peak_dbtp.map(|x| x > 0.0).unwrap_or(false),
            metrics,
            master_chain: chain,
            target: p.mix.master_target.clone(),
            pre_master_gain_db: p.mix.master,
            monitoring_excluded: true,
            warnings,
            file_sha256: audio::hash(&tmp)?,
        };
        project::atomic_json(&report_path, &report)?;
        fs::rename(&tmp, &path).map_err(|_| "Não foi possível publicar o WAV")?;
        // Normally rename already removes the staging name; explicitly retire
        // it as well for delayed/synchronized filesystem implementations.
        let _ = fs::remove_file(&tmp);
        Ok((path.clone(), report_path.clone(), report))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&report_path);
    }
    result
}
