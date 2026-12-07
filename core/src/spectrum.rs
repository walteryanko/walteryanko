//! Bounded, local analysis. FFT data comes from PCM or the same deterministic
//! Renderer used for playback/export. Music labels and health scores are estimates.
use crate::{analysis, audio::Audio, db, dsp::Renderer, Action, Metrics, Mix, Project, Result};
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FFT_SIZE: usize = 8192;
pub const SPECTRUM_BINS: usize = 128;
pub const MAX_SPECTRUM_TRACKS: usize = 8;

fn default_smoothing() -> f64 {
    0.25
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SpectrumRequest {
    pub track_ids: Vec<String>,
    pub position_seconds: f64,
    pub post: bool,
    #[serde(default = "default_smoothing")]
    pub smoothing: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SpectrumTrace {
    pub track_id: String,
    pub magnitudes_db: Vec<f64>,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    pub correlation: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SpectrumSnapshot {
    pub sample_rate: u32,
    pub position_seconds: f64,
    pub post: bool,
    pub frequencies_hz: Vec<f64>,
    pub tracks: Vec<SpectrumTrace>,
    pub window_seconds: f64,
    pub note: String,
}

/// Frequency-domain smoothing over log-spaced bins. This does not invent
/// temporal activity: every response analyzes a real, bounded PCM window.
pub fn snapshot(
    sources: &BTreeMap<String, Audio>,
    mix: &Mix,
    automation: &[Action],
    sr: u32,
    request: &SpectrumRequest,
) -> Result<SpectrumSnapshot> {
    if !(8000..=192000).contains(&sr)
        || !request.position_seconds.is_finite()
        || !(0.0..=1232.0).contains(&request.position_seconds)
        || !request.smoothing.is_finite()
        || !(0.0..=1.0).contains(&request.smoothing)
    {
        return Err("Posição ou configuração de Spectrum inválida".into());
    }
    if request.track_ids.is_empty() || request.track_ids.len() > MAX_SPECTRUM_TRACKS {
        return Err("Selecione entre 1 e 8 tracks para o Spectrum".into());
    }
    let unique: BTreeSet<_> = request.track_ids.iter().collect();
    if unique.len() != request.track_ids.len() {
        return Err("Track repetida no Spectrum".into());
    }
    for id in &request.track_ids {
        let audio = sources.get(id).ok_or("Track inexistente no Spectrum")?;
        if !mix.tracks.contains_key(id) || audio.sr != sr || !(1..=2).contains(&audio.channels) {
            return Err("Estado de áudio incompatível com o Spectrum".into());
        }
    }
    let start = (request.position_seconds * sr as f64).round() as usize;
    let mut windows = vec![Vec::with_capacity(FFT_SIZE); request.track_ids.len()];
    if request.post {
        // One renderer keeps sidechain relationships real. Pre-roll is bounded
        // for UI responsiveness, so this is not a capture of playback's exact
        // long-tail/release state. The tap is before buses/shared reverb/master.
        // Track taps are before mastering, so master lookahead must not advance their time window.
        let mut pre_master = mix.clone();
        pre_master.mastering.enabled = false;
        let mut renderer = Renderer::new(sources, &pre_master, automation, sr)?;
        let source_ids: Vec<_> = sources.keys().collect();
        let indices: Vec<_> = request
            .track_ids
            .iter()
            .map(|id| source_ids.iter().position(|x| *x == id).unwrap())
            .collect();
        let warm_start = start.saturating_sub(sr as usize / 5);
        renderer.seek(warm_start);
        for frame in warm_start..start + FFT_SIZE {
            renderer.next_frame();
            if frame >= start {
                for (out, index) in windows.iter_mut().zip(&indices) {
                    let sample = renderer.track_frames[*index];
                    if sample.iter().any(|x| !x.is_finite()) {
                        return Err("O Spectrum recebeu uma amostra DSP inválida".into());
                    }
                    out.push([sample[0] as f64, sample[1] as f64]);
                }
            }
        }
        if renderer.fault {
            return Err("O motor detectou um resultado DSP inválido".into());
        }
    } else {
        for (out, id) in windows.iter_mut().zip(&request.track_ids) {
            for frame in start..start + FFT_SIZE {
                let sample = sources[id].frame(frame);
                if sample.iter().any(|x| !x.is_finite()) {
                    return Err("O Spectrum recebeu uma amostra inválida".into());
                }
                out.push(sample);
            }
        }
    }
    let max_hz = 20000.0_f64.min(sr as f64 * 0.5);
    let frequencies_hz: Vec<_> = (0..SPECTRUM_BINS)
        .map(|i| 20.0 * (max_hz / 20.0).powf(i as f64 / (SPECTRUM_BINS - 1) as f64))
        .collect();
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let hann: Vec<_> = (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (FFT_SIZE - 1) as f64).cos())
        .collect();
    let coherent_gain: f64 = hann.iter().sum();
    let mut tracks = Vec::with_capacity(windows.len());
    for (samples, id) in windows.iter().zip(&request.track_ids) {
        let mut power = vec![0.0; FFT_SIZE / 2 + 1];
        let (mut peak, mut energy, mut ll, mut rr, mut lr) = (0.0_f64, 0.0, 0.0, 0.0, 0.0);
        for [l, r] in samples {
            peak = peak.max(l.abs()).max(r.abs());
            energy += (l * l + r * r) * 0.5;
            ll += l * l;
            rr += r * r;
            lr += l * r;
        }
        for channel in 0..2 {
            let mut buffer: Vec<_> = samples
                .iter()
                .zip(&hann)
                .map(|(sample, window)| Complex::new(sample[channel] * window, 0.0))
                .collect();
            fft.process(&mut buffer);
            for (out, bin) in power.iter_mut().zip(&buffer) {
                *out += bin.norm_sqr() * 2.0 / (coherent_gain * coherent_gain);
            }
        }
        let mut log_power = Vec::with_capacity(SPECTRUM_BINS);
        for (i, hz) in frequencies_hz.iter().enumerate() {
            let left = if i == 0 {
                *hz
            } else {
                (frequencies_hz[i - 1] * hz).sqrt()
            };
            let right = if i + 1 == SPECTRUM_BINS {
                *hz
            } else {
                (hz * frequencies_hz[i + 1]).sqrt()
            };
            let low = (left * FFT_SIZE as f64 / sr as f64).round() as usize;
            let high = (right * FFT_SIZE as f64 / sr as f64).round() as usize;
            let low = low.clamp(1, FFT_SIZE / 2);
            let high = high.max(low).min(FFT_SIZE / 2);
            // Peak within each log bucket preserves a narrow tone's calibrated
            // amplitude instead of diluting it across wider high-frequency bins.
            log_power.push(power[low..=high].iter().copied().fold(0.0_f64, f64::max));
        }
        let radius = (request.smoothing * 4.0).round() as usize;
        let magnitudes_db = (0..SPECTRUM_BINS)
            .map(|i| {
                if radius == 0 {
                    return db(log_power[i].sqrt());
                }
                let (mut sum, mut weight) = (0.0, 0.0);
                for j in i.saturating_sub(radius)..=(i + radius).min(SPECTRUM_BINS - 1) {
                    let w = (radius + 1 - i.abs_diff(j)) as f64;
                    sum += log_power[j] * w;
                    weight += w;
                }
                db((sum / weight).sqrt())
            })
            .collect();
        tracks.push(SpectrumTrace {
            track_id: id.clone(),
            magnitudes_db,
            peak_dbfs: db(peak),
            rms_dbfs: db((energy / FFT_SIZE as f64).sqrt()),
            correlation: if ll * rr > 1e-24 {
                (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0)
            } else {
                1.0
            },
        });
    }
    Ok(SpectrumSnapshot {
        sample_rate: sr, position_seconds: request.position_seconds, post: request.post,
        frequencies_hz, tracks, window_seconds: FFT_SIZE as f64 / sr as f64,
        note: if request.post {
            "FFT real após inserts, pan, width e automação da track; antes dos buses, reverb compartilhado e master. Pré-roll limitado a 200 ms: releases longos podem diferir da reprodução contínua."
        } else {
            "FFT real do arquivo de origem, antes do DSP. Janela Hann de 8192 amostras; suavização em frequência."
        }.into(),
    })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EstimatedSection {
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub confidence: String,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MusicAnalysis {
    pub duration_seconds: f64,
    pub metrics: Metrics,
    pub bpm: Option<f64>,
    pub bpm_confidence: String,
    pub key: Option<String>,
    pub key_confidence: String,
    pub sections: Vec<EstimatedSection>,
    pub note: String,
}

/// Full-file amplitude analysis plus bounded spectral/chroma sampling. Execute
/// outside the audio callback/UI thread. There are deliberately no fabricated
/// BPM/key/verse labels when the audio has insufficient supporting evidence.
pub fn analyze_music(audio: &Audio) -> MusicAnalysis {
    let metrics = analysis::analyze(audio);
    let (bpm, bpm_confidence) = estimate_tempo(audio);
    let (key, key_confidence) = estimate_key(audio);
    let sections = estimate_sections(audio);
    MusicAnalysis {
        duration_seconds: audio.duration(), metrics, bpm, bpm_confidence, key, key_confidence, sections,
        note: "BPM por periodicidade de ataques; tonalidade por croma e modelos de escala; seções por mudanças de energia e espectro. São estimativas locais: confirme BPM, tonalidade e nomes/limites das seções antes de automatizar. Loudness é RMS aproximado, não LUFS certificado.".into(),
    }
}

fn estimate_tempo(audio: &Audio) -> (Option<f64>, String) {
    if audio.duration() < 6.0 {
        return (None, "Low".into());
    }
    let hop = (audio.sr as usize / 100).max(1);
    let mut envelope = Vec::with_capacity(audio.frames() / hop);
    for start in (0..audio.frames()).step_by(hop) {
        let end = (start + hop).min(audio.frames());
        let energy: f64 = (start..end)
            .map(|i| {
                let [l, r] = audio.frame(i);
                (l * l + r * r) * 0.5
            })
            .sum();
        envelope.push((energy / (end - start) as f64).sqrt());
    }
    let peak = envelope.iter().copied().fold(0.0_f64, f64::max);
    if peak < 1e-5 {
        return (None, "Low".into());
    }
    let onset: Vec<_> = envelope
        .windows(2)
        .map(|pair| ((pair[1] - pair[0]) / peak).max(0.0))
        .collect();
    let mean = onset.iter().sum::<f64>() / onset.len() as f64;
    let max = onset.iter().copied().fold(0.0_f64, f64::max);
    if max < 0.04 || mean < 0.00005 {
        return (None, "Low".into());
    }
    let attacks = onset
        .windows(3)
        .filter(|v| v[1] > mean * 2.0 && v[1] > max * 0.12 && v[1] >= v[0] && v[1] > v[2])
        .count();
    if attacks < 6 {
        return (None, "Low".into());
    }
    let rate = audio.sr as f64 / hop as f64;
    let min_lag = (rate * 60.0 / 200.0).floor() as usize;
    let max_lag = (rate * 60.0 / 60.0).ceil() as usize;
    let correlation = |lag: usize| {
        let (mut cross, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for i in lag..onset.len() {
            cross += onset[i] * onset[i - lag];
            aa += onset[i] * onset[i];
            bb += onset[i - lag] * onset[i - lag];
        }
        cross / (aa * bb).sqrt().max(1e-20)
    };
    let mut candidates: Vec<_> = (min_lag..=max_lag)
        .map(|lag| (lag, correlation(lag)))
        .collect();
    // Very weak preference resolves exact double/half-time ties; it cannot
    // outweigh a materially stronger periodicity in the audio.
    candidates.sort_by(|(a, av), (b, bv)| {
        let prior = |lag: usize| 1.0 - 0.02 * ((rate * 60.0 / lag as f64) / 120.0).ln().abs();
        (bv * prior(*b)).total_cmp(&(av * prior(*a)))
    });
    let (lag, score) = candidates[0];
    if score < 0.18 {
        return (None, "Low".into());
    }
    let left = correlation(lag.saturating_sub(1).max(1));
    let right = correlation(lag + 1);
    let denominator = left - 2.0 * score + right;
    let shift = if denominator.abs() > 1e-10 {
        (0.5 * (left - right) / denominator).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let bpm = ((rate * 60.0 / (lag as f64 + shift)) * 10.0).round() / 10.0;
    (
        Some(bpm),
        if score > 0.6 && attacks >= 16 {
            "High"
        } else if score > 0.3 {
            "Medium"
        } else {
            "Low"
        }
        .into(),
    )
}

fn estimate_key(audio: &Audio) -> (Option<String>, String) {
    if audio.duration() < 3.0 {
        return (None, "Low".into());
    }
    let count = 180.min((audio.frames() / FFT_SIZE).max(1));
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let mut chroma = [0.0_f64; 12];
    let mut frame_power = vec![0.0; FFT_SIZE / 2];
    for window in 0..count {
        let start = if count > 1 {
            window * audio.frames().saturating_sub(FFT_SIZE) / (count - 1)
        } else {
            0
        };
        frame_power.fill(0.0);
        for channel in 0..audio.channels {
            let mut buffer: Vec<_> = (0..FFT_SIZE)
                .map(|i| {
                    Complex::new(
                        audio.frame(start + i)[channel]
                            * (0.5
                                - 0.5
                                    * (std::f64::consts::TAU * i as f64 / (FFT_SIZE - 1) as f64)
                                        .cos()),
                        0.0,
                    )
                })
                .collect();
            fft.process(&mut buffer);
            for (power, bin) in frame_power.iter_mut().zip(buffer) {
                *power += bin.norm_sqr();
            }
        }
        let max_power = frame_power.iter().copied().fold(0.0_f64, f64::max);
        if max_power < 1e-12 {
            continue;
        }
        for bin in 2..frame_power.len() - 1 {
            let power = frame_power[bin];
            let hz = bin as f64 * audio.sr as f64 / FFT_SIZE as f64;
            if !(55.0..=4000.0).contains(&hz)
                || power < max_power * 0.005
                || power <= frame_power[bin - 1]
                || power < frame_power[bin + 1]
            {
                continue;
            }
            let (left, center, right) = (
                frame_power[bin - 1].max(1e-24).ln(),
                power.ln(),
                frame_power[bin + 1].max(1e-24).ln(),
            );
            let denominator = left - 2.0 * center + right;
            let shift = if denominator.abs() > 1e-12 {
                (0.5 * (left - right) / denominator).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            let frequency = (bin as f64 + shift) * audio.sr as f64 / FFT_SIZE as f64;
            let midi = 69.0 + 12.0 * (frequency / 440.0).log2();
            if (midi - midi.round()).abs() > 0.35 {
                continue;
            }
            let pitch_class = (midi.round() as i32).rem_euclid(12) as usize;
            // Square-root compression reduces a single bass note's dominance.
            chroma[pitch_class] += (power / max_power).sqrt();
        }
    }
    let maximum = chroma.iter().copied().fold(0.0_f64, f64::max);
    if maximum < 1e-8 || chroma.iter().filter(|v| **v > maximum * 0.12).count() < 5 {
        return (None, "Low".into());
    }
    // Transparent diatonic templates, deliberately not a claim of a learned or
    // perceptually definitive key detector. Tonic/third/fifth carry more weight.
    let major = [1.0, 0.0, 0.45, 0.0, 0.8, 0.5, 0.0, 0.8, 0.0, 0.4, 0.0, 0.35];
    let minor = [1.0, 0.0, 0.45, 0.8, 0.0, 0.5, 0.0, 0.8, 0.4, 0.0, 0.35, 0.0];
    let mean = chroma.iter().sum::<f64>() / 12.0;
    let variance = chroma.iter().map(|x| (x - mean).powi(2)).sum::<f64>();
    if variance < 1e-12 {
        return (None, "Low".into());
    }
    let mut candidates = vec![];
    for (mode, template) in [("major", major), ("minor", minor)] {
        let template_mean = template.iter().sum::<f64>() / 12.0;
        let template_variance = template
            .iter()
            .map(|x| (x - template_mean).powi(2))
            .sum::<f64>();
        for tonic in 0..12 {
            let cross = (0..12)
                .map(|i| (chroma[(i + tonic) % 12] - mean) * (template[i] - template_mean))
                .sum::<f64>();
            candidates.push((cross / (variance * template_variance).sqrt(), tonic, mode));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best, tonic, mode) = candidates[0];
    let margin = best - candidates[1].0;
    if best < 0.35 || margin < 0.025 {
        return (None, "Low".into());
    }
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    (
        Some(format!("{} {}", names[tonic], mode)),
        if best > 0.75 && margin > 0.12 {
            "Medium"
        } else {
            "Low"
        }
        .into(),
    )
}

#[derive(Clone)]
struct SectionFeature {
    level: f64,
    bands: [f64; 8],
    width: f64,
}
#[path = "spectrum_sections.rs"]
mod section_stream;
pub use section_stream::SectionAnalyzer;
fn estimate_sections(audio: &Audio) -> Vec<EstimatedSection> {
    if audio.duration() < 20.0 {
        return vec![];
    }
    let mut analyzer = SectionAnalyzer::new(audio.sr, audio.channels);
    for i in 0..audio.frames() {
        analyzer.push_frame(audio.frame(i).map(|v| v as f32));
    }
    analyzer.finish()
}
fn sections_from_features(features: Vec<SectionFeature>, duration: f64) -> Vec<EstimatedSection> {
    let interval = 2.0;
    let active: Vec<_> = features.iter().filter(|f| f.level > -70.0).collect();
    if active.len() < 8 {
        return vec![];
    }
    let average = |slice: &[SectionFeature]| -> SectionFeature {
        let mut out = SectionFeature {
            level: 0.0,
            bands: [0.0; 8],
            width: 0.0,
        };
        for f in slice {
            out.level += f.level;
            out.width += f.width;
            for i in 0..8 {
                out.bands[i] += f.bands[i];
            }
        }
        out.level /= slice.len() as f64;
        out.width /= slice.len() as f64;
        for b in &mut out.bands {
            *b /= slice.len() as f64;
        }
        out
    };
    let distance = |a: &SectionFeature, b: &SectionFeature| {
        0.45 * ((a.level - b.level).abs() / 12.0).min(1.0)
            + 0.4
                * a.bands
                    .iter()
                    .zip(b.bands)
                    .map(|(x, y)| (x - y).abs())
                    .sum::<f64>()
                * 0.5
            + 0.15 * (a.width - b.width).abs()
    };
    let mut novelty = Vec::new();
    for i in 3..features.len().saturating_sub(3) {
        novelty.push((
            i,
            distance(&average(&features[i - 3..i]), &average(&features[i..i + 3])),
        ));
    }
    if novelty.is_empty() {
        return vec![];
    }
    let mut values: Vec<_> = novelty.iter().map(|x| x.1).collect();
    values.sort_by(f64::total_cmp);
    let median = values[values.len() / 2];
    let mut deviations: Vec<_> = values.iter().map(|x| (x - median).abs()).collect();
    deviations.sort_by(f64::total_cmp);
    let threshold = (median + 1.5 * deviations[deviations.len() / 2]).max(0.13);
    novelty.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut boundaries = vec![];
    for (index, score) in novelty {
        if score < threshold || boundaries.len() >= 12 {
            break;
        }
        let time = index as f64 * interval;
        if time < 6.0
            || duration - time < 6.0
            || boundaries.iter().any(|(i, _)| index.abs_diff(*i) < 4)
        {
            continue;
        }
        boundaries.push((index, score));
    }
    if boundaries.is_empty() {
        return vec![];
    }
    boundaries.sort_by_key(|b| b.0);
    let mut indices = vec![0];
    indices.extend(boundaries.iter().map(|b| b.0));
    indices.push(features.len());
    let summaries: Vec<_> = indices
        .windows(2)
        .map(|w| average(&features[w[0]..w[1]]))
        .collect();
    let mut levels: Vec<_> = summaries.iter().map(|s| s.level).collect();
    levels.sort_by(f64::total_cmp);
    let middle_level = levels[levels.len() / 2];
    let high_level = levels[(levels.len() * 3 / 4).min(levels.len() - 1)];
    let mut sections = vec![];
    for (i, pair) in indices.windows(2).enumerate() {
        let summary = &summaries[i];
        let name = if i == 0 && summary.level < middle_level - 2.0 {
            "Intro"
        } else if i + 1 == summaries.len() && summary.level < middle_level - 2.0 {
            "Outro"
        } else if summary.level >= high_level && summary.level > levels[0] + 2.0 {
            "Chorus"
        } else if i > 1
            && i + 1 < summaries.len()
            && distance(summary, &summaries[i - 1]) > 0.3
            && summary.level < middle_level - 1.0
        {
            "Bridge"
        } else {
            "Verse"
        };
        sections.push(EstimatedSection {
            name:format!("{name} (estimate)"),start:pair[0] as f64*interval,end:(pair[1] as f64*interval).min(duration),confidence:"Low".into(),
            reason:format!("Limite candidato por mudança de energia/espectro; energia média {:.1} dBFS RMS. Nome musical sugerido pela energia relativa, requer confirmação.",summary.level),
        });
    }
    sections
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HealthCategory {
    pub name: String,
    pub score: u8,
    pub status: String,
    pub detail: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MixHealth {
    pub overall: u8,
    pub categories: Vec<HealthCategory>,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    pub headroom_db: f64,
    pub note: String,
}

/// Advisory score only. Master measurements must come from a real current-mix
/// render, while individual categories combine cached source metrics and state.
pub fn mix_health(project: &Project, peak_dbfs: f64, rms_dbfs: f64) -> MixHealth {
    let category = |name: &str, score: f64, detail: String| HealthCategory {
        name: name.into(),
        score: score.round().clamp(0.0, 100.0) as u8,
        status: if score >= 75.0 {
            "ok"
        } else if score >= 50.0 {
            "attention"
        } else {
            "warning"
        }
        .into(),
        detail,
    };
    let peak = if peak_dbfs.is_finite() {
        peak_dbfs.clamp(-120.0, 120.0)
    } else {
        -120.0
    };
    let rms = if rms_dbfs.is_finite() {
        rms_dbfs.clamp(-120.0, 120.0)
    } else {
        -120.0
    };
    let mut categories = vec![];
    let pairs = analysis::masking(&project.tracks);
    let is_role =
        |id: &str, role: &str| project.tracks.iter().any(|t| t.id == id && t.role == role);
    let low = pairs
        .iter()
        .filter(|m| is_role(&m.a, "bass") || is_role(&m.b, "bass"))
        .map(|m| m.score)
        .fold(0.0_f64, f64::max);
    let duck = project
        .mix
        .tracks
        .values()
        .any(|p| p.sidechain.source.is_some() && p.sidechain.amount > 1.0);
    categories.push(category(
        "Low End",
        100.0 - low * 150.0 + if duck { 12.0 } else { 0.0 },
        if low > 0.12 {
            "Possível sobreposição de graves nos stems; ouça kick/drums e bass juntos."
        } else {
            "Pouca sobreposição de graves detectada nos pares analisáveis."
        }
        .into(),
    ));
    let vocal = pairs
        .iter()
        .filter(|m| is_role(&m.a, "lead_vocal") || is_role(&m.b, "lead_vocal"))
        .map(|m| m.score)
        .fold(0.0_f64, f64::max);
    categories.push(category(
        "Vocal Space",
        100.0 - vocal * 140.0,
        if vocal > 0.12 {
            "Vocal pode competir com médios de guitarra, keys ou backs. Confirme após EQ."
        } else {
            "Sem conflito forte detectado nos pares de vocal disponíveis."
        }
        .into(),
    ));
    let crest = (peak - rms).max(0.0);
    categories.push(category("Dynamics",if rms < -100.0 {50.0}else if crest<4.0 {35.0}else if crest<7.0 {65.0}else{95.0},format!("Crest factor do render: {crest:.1} dB. É uma relação pico/RMS, não uma avaliação artística.")));
    let any_solo = project.mix.tracks.values().any(|p| p.solo);
    let (mut total, mut width, mut bad_correlation, mut sends) = (0.0, 0.0, 0.0, 0.0);
    for track in &project.tracks {
        if let Some(p) = project.mix.tracks.get(&track.id) {
            if p.mute || (any_solo && !p.solo) {
                continue;
            }
            let weight = crate::amp(track.metrics.rms_dbfs + p.gain).powi(2);
            total += weight;
            width += (track.metrics.stereo_width * p.width).min(1.0) * weight;
            if track.metrics.correlation < -0.2 {
                bad_correlation += weight;
            }
            sends += p.send * weight;
        }
    }
    width /= total.max(1e-24);
    sends /= total.max(1e-24);
    bad_correlation /= total.max(1e-24);
    categories.push(category("Width",95.0-bad_correlation*70.0-if width>0.85{15.0}else{0.0},format!("Largura estimada a partir dos stems e controles: {:.0}%. Correlação negativa pede escuta em mono.",width*100.0)));
    categories.push(category("Depth",if sends>0.65{40.0}else if sends>0.4{65.0}else{95.0},format!("Send médio ponderado por energia: {:.0}%. Profundidade adequada depende do arranjo e estilo.",sends*100.0)));
    categories.push(category("Headroom",if peak>=0.0{10.0}else if peak> -3.0{55.0}else if peak< -30.0{65.0}else{100.0},format!("Pico medido {peak:.1} dBFS; margem {:.1} dB. A proposta inicial mira cerca de 6 dB de margem.",-peak)));
    MixHealth {overall:(categories.iter().map(|c|c.score as u32).sum::<u32>()/categories.len() as u32) as u8,categories,peak_dbfs:peak,rms_dbfs:rms,headroom_db:-peak,note:"Diagnóstico auxiliar heurístico, não nota científica nem garantia de qualidade. Headroom/dinâmica usam render real; conflitos, largura e profundidade usam métricas dos stems e estado atual. Confirme ouvindo.".into()}
}
