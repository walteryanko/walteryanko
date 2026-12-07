use super::*;
use crate::{
    audio::Audio,
    loudness::{LoudnessAnalyzer, LoudnessMetrics},
    model::db,
};
use rustfft::{num_complex::Complex, FftPlanner};
use std::time::Instant;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub time: f64,
    pub rms: f64,
    pub hz: Option<f64>,
    pub midi: Option<f64>,
    pub confidence: f64,
    pub voiced: bool,
    pub bands: [f64; 8],
    pub sibilance: f64,
    pub breath: f64,
    pub plosive: f64,
    pub centroid: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub title: String,
    pub severity: String,
    pub confidence: String,
    pub evidence: String,
    pub region: [f64; 2],
    pub fix: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Analysis {
    pub version: u32,
    pub duration: f64,
    pub frames: Vec<Frame>,
    pub loudness: LoudnessMetrics,
    pub noise_floor: f64,
    pub dynamics: f64,
    pub voiced_fraction: f64,
    pub mean_confidence: f64,
    pub sibilance_hz: f64,
    pub hum: Option<f64>,
    pub issues: Vec<Issue>,
    pub elapsed_ms: u128,
}
fn sample(a: &Audio, t: f64) -> f64 {
    if t < 0. {
        return 0.;
    }
    let i = (t * a.sr as f64) as usize;
    let f = a.frame(i);
    (f[0] + f[1]) * 0.5
}
pub fn yin(x: &[f64], sr: f64) -> (Option<f64>, f64) {
    if x.len() < 480
        || !sr.is_finite()
        || sr < 1000.
        || sr / 60. >= x.len() as f64
        || x.iter().any(|v| !v.is_finite())
    {
        return (None, 0.);
    }
    let min = (sr / 1000.) as usize;
    let max = (sr / 60.) as usize;
    let n = x.len() - max;
    let energy = x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64;
    if energy < 1e-8 {
        return (None, 0.);
    }
    let mut d = vec![0.; max + 1];
    let mut sum = 0.;
    for lag in 1..=max {
        let v = (0..n).map(|i| (x[i] - x[i + lag]).powi(2)).sum::<f64>();
        sum += v;
        d[lag] = if sum > 1e-15 {
            v * lag as f64 / sum
        } else {
            1.
        }
    }
    let mut lag = min;
    while lag < max {
        if d[lag] < 0.15 {
            while lag + 1 <= max && d[lag + 1] < d[lag] {
                lag += 1
            }
            break;
        }
        lag += 1
    }
    if lag >= max {
        lag = (min..max)
            .min_by(|a, b| d[*a].total_cmp(&d[*b]))
            .unwrap_or(min)
    }
    let conf = (1. - d[lag]).clamp(0., 1.);
    if conf < 0.7 {
        return (None, conf);
    }
    let mut tau = lag as f64;
    if lag > 0 && lag < max {
        let den = d[lag - 1] - 2. * d[lag] + d[lag + 1];
        if den.abs() > 1e-12 {
            tau += 0.5 * (d[lag - 1] - d[lag + 1]) / den
        }
    }
    (Some(sr / tau), conf)
}
pub fn analyze(
    a: &Audio,
    cancel: &mut impl FnMut() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<Analysis> {
    if a.frames() == 0
        || a.duration() > 7200.
        || !(8000..=192000).contains(&a.sr)
        || !(1..=2).contains(&a.channels)
    {
        return Err("Áudio vazio, inválido ou acima de 2 horas".into());
    }
    let clock = Instant::now();
    let hop = (a.sr as f64 * 0.02).round() as usize;
    let mut meter = LoudnessAnalyzer::new(a.sr, a.channels)?;
    let mut frames = vec![];
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(2048);
    let mut spectrum = vec![Complex::new(0., 0.); 2048];
    let mut chunk = Vec::with_capacity(hop * 2);
    let mut dc = 0.;
    let mut click = 0.;
    let mut last = 0.;
    let mut click_at = 0.;
    let mut hum = [0.; 2];
    let mut ssum = 0.;
    let mut sfreq = 0.;
    for start in (0..a.frames()).step_by(hop) {
        if cancel() {
            return Err("Cancelado".into());
        }
        let count = hop.min(a.frames() - start);
        let mut energy = 0.;
        chunk.clear();
        for i in 0..count {
            let f = a.frame(start + i);
            if f.iter().any(|x| !x.is_finite() || x.abs() > 8.) {
                return Err("Amostra não finita ou insegura".into());
            }
            let mono = (f[0] + f[1]) * 0.5;
            energy += mono * mono;
            dc += mono;
            let diff = (mono - last).abs();
            if diff > click {
                click = diff;
                click_at = (start + i) as f64 / a.sr as f64
            }
            last = mono;
            for &x in f.iter().take(a.channels) {
                chunk.push(x as f32)
            }
        }
        meter.push_interleaved(&chunk)?;
        a.check()?;
        let t = start as f64 / a.sr as f64;
        let pitch: Vec<f64> = (0..480).map(|i| sample(a, t + i as f64 / 12000.)).collect();
        let (hz, confidence) = yin(&pitch, 12000.);
        let rms = db((energy / count.max(1) as f64).sqrt());
        for (i, x) in spectrum.iter_mut().enumerate() {
            let v = sample(a, t + (i as f64 - 1024.) / 24000.);
            *x = Complex::new(
                v * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 2047.).cos()),
                0.,
            )
        }
        fft.process(&mut spectrum);
        let mut bands = [0.; 8];
        let mut total = 0.;
        let mut centroid = 0.;
        let mut sib = 0.;
        for (k, z) in spectrum.iter().enumerate().take(1025).skip(1) {
            let hz = k as f64 * 24000. / 2048.;
            let e = z.norm_sqr();
            let b = if hz < 160. {
                0
            } else if hz < 400. {
                1
            } else if hz < 1000. {
                2
            } else if hz < 2500. {
                3
            } else if hz < 4000. {
                4
            } else if hz < 6000. {
                5
            } else if hz < 9000. {
                6
            } else {
                7
            };
            bands[b] += e;
            total += e;
            centroid += hz * e;
            if hz >= 4000. {
                sib += e;
                ssum += e;
                sfreq += hz * e
            }
            for (j, f) in [50., 60.].iter().enumerate() {
                if (hz - f).abs() < 3.5 {
                    hum[j] += e
                }
            }
        }
        if total > 1e-15 {
            for b in &mut bands {
                *b /= total
            }
            centroid /= total;
            sib /= total
        }
        let voiced = hz.is_some() && confidence >= 0.8 && rms > -65.;
        let breath = if !voiced && rms > -65. && rms < -23. && centroid > 1800. {
            1.
        } else {
            0.
        };
        let plosive = if bands[0] > 0.65 && rms > -38. && !voiced {
            1.
        } else {
            0.
        };
        frames.push(Frame {
            time: t,
            rms,
            hz,
            midi: hz.map(|f| 69. + 12. * (f / 440.).log2()),
            confidence,
            voiced,
            bands,
            sibilance: sib,
            breath,
            plosive,
            centroid,
        });
        if frames.len() % 20 == 0 {
            progress(start + count, a.frames())
        }
    }
    progress(a.frames(), a.frames());
    let loudness = meter.finish()?;
    let mut levels: Vec<f64> = frames.iter().map(|f| f.rms).collect();
    levels.sort_by(f64::total_cmp);
    let percentile = |q: f64| levels[((levels.len() - 1) as f64 * q) as usize];
    let noise_floor = percentile(0.1);
    let active: Vec<f64> = levels
        .iter()
        .copied()
        .filter(|x| *x > noise_floor + 8. && *x > -65.)
        .collect();
    let dynamics = if active.len() > 3 {
        active[active.len() * 9 / 10] - active[active.len() / 10]
    } else {
        percentile(0.9) - percentile(0.1)
    };
    let voiced: Vec<_> = frames.iter().filter(|f| f.voiced).collect();
    let voiced_fraction = voiced.len() as f64 / frames.len() as f64;
    let mean_confidence =
        voiced.iter().map(|f| f.confidence).sum::<f64>() / voiced.len().max(1) as f64;
    let mut issues = vec![];
    let mut issue = |id: &str,
                     title: &str,
                     severity: &str,
                     conf: &str,
                     evidence: String,
                     region: [f64; 2],
                     fix: Option<&str>| {
        issues.push(Issue {
            id: id.into(),
            title: title.into(),
            severity: severity.into(),
            confidence: conf.into(),
            evidence,
            region,
            fix: fix.map(str::to_owned),
        })
    };
    let all = [0., a.duration()];
    let region = |f: &Frame| [(f.time - 0.15).max(0.), (f.time + 0.3).min(a.duration())];
    if (dc / a.frames() as f64).abs() > 0.005 {
        issue(
            "dc",
            "Componente DC",
            "Medium",
            "High",
            format!("Média {:.5}", dc / a.frames() as f64),
            all,
            Some("dc"),
        )
    }
    if loudness.clipped_samples > 0 {
        issue(
            "clip",
            "Clipping na fonte",
            "High",
            "High",
            format!(
                "{} samples clipped; ganho não restaura distorção",
                loudness.clipped_samples
            ),
            all,
            Some("level"),
        )
    }
    if dynamics > 10. {
        issue(
            "dynamics",
            "Níveis de frases muito diferentes",
            "Medium",
            "Medium",
            format!("Diferença estimada {:.1} dB", dynamics),
            all,
            Some("rider"),
        )
    }
    if let Some(f) = frames
        .iter()
        .filter(|f| f.rms > -45.)
        .max_by(|a, b| a.sibilance.total_cmp(&b.sibilance))
    {
        if f.sibilance > 0.35 {
            issue(
                "sibilance",
                "Candidato à sibilância",
                "Medium",
                "Medium",
                format!(
                    "{:.0}% de energia acima de 4 kHz; ouvir",
                    f.sibilance * 100.
                ),
                region(f),
                Some("deess"),
            )
        }
    }
    if let Some(f) = frames.iter().find(|f| f.plosive > 0.5) {
        issue(
            "plosive",
            "Candidato à plosiva",
            "Medium",
            "Low",
            format!("{:.0}% de energia abaixo de 160 Hz", 100. * f.bands[0]),
            region(f),
            Some("plosive"),
        )
    }
    if click > 0.6 {
        issue(
            "click",
            "Candidato a click",
            "Medium",
            "Low",
            format!("Salto amostral {click:.2}; de-click não implementado"),
            [
                (click_at - 0.03).max(0.),
                (click_at + 0.03).min(a.duration()),
            ],
            None,
        )
    }
    if noise_floor > -48. {
        issue(
            "noise",
            "Piso de ruído: verificar pausas",
            "Low",
            "Low",
            format!("Percentil de nível {noise_floor:.1} dBFS; pode conter performance"),
            all,
            Some("noise"),
        )
    }
    if voiced_fraction < 0.35 {
        issue(
            "pitch",
            "Poucos quadros de pitch confiável",
            "Low",
            "Medium",
            format!(
                "{:.0}% vozeados; baixa confiança não será corrigida",
                voiced_fraction * 100.
            ),
            all,
            None,
        )
    }
    let mud = frames.iter().map(|f| f.bands[1]).sum::<f64>() / frames.len() as f64;
    if mud > 0.45 {
        issue(
            "mud",
            "Possível acúmulo de médios-graves",
            "Low",
            "Low",
            format!("Energia relativa 160–400 Hz {:.0}%", mud * 100.),
            all,
            Some("mud"),
        )
    }
    let h = if hum[0].max(hum[1]) > ssum * 2. && noise_floor > -60. {
        Some(if hum[0] > hum[1] { 50. } else { 60. })
    } else {
        None
    };
    if let Some(hz) = h {
        issue(
            "hum",
            "Candidato a hum",
            "Low",
            "Low",
            format!("Energia próxima de {hz:.0} Hz; confirme antes de aplicar notch"),
            all,
            Some("hum"),
        )
    }
    Ok(Analysis {
        version: 2,
        duration: a.duration(),
        frames,
        loudness,
        noise_floor,
        dynamics,
        voiced_fraction,
        mean_confidence,
        sibilance_hz: if ssum > 0. { sfreq / ssum } else { 6500. },
        hum: h,
        issues,
        elapsed_ms: clock.elapsed().as_millis(),
    })
}
pub fn prepare(s: &mut State, a: &Analysis, context: Option<&Analysis>) -> Result<()> {
    validate(s)?;
    if s.in_mix && context.is_none() {
        return Err("Analise o instrumental antes do Rider em contexto".into());
    }
    let allowed = notes(s.mode, s.tonic, s.notes_mask);
    let mut pc = 0.;
    let mut rg = 0.;
    let mut bg = 0.;
    let mut pg = 0.;
    s.curves.clear();
    for (i, f) in a.frames.iter().enumerate() {
        let mut cents = 0.;
        if s.pitch && f.voiced && f.confidence >= 0.85 {
            if let Some(m) = f.midi {
                let mut local: Vec<f64> = a.frames
                    [i.saturating_sub(5)..(i + 6).min(a.frames.len())]
                    .iter()
                    .filter(|f| f.confidence >= 0.85)
                    .filter_map(|f| f.midi)
                    .collect();
                local.sort_by(f64::total_cmp);
                let center = if s.vibrato && !local.is_empty() {
                    local[local.len() / 2]
                } else {
                    m
                };
                let nearest = ((center.floor() as i32 - 12)..=(center.ceil() as i32 + 12))
                    .filter(|n| allowed.contains(&(n.rem_euclid(12) as u8)))
                    .min_by(|a, b| {
                        (*a as f64 - center)
                            .abs()
                            .total_cmp(&(*b as f64 - center).abs())
                    })
                    .unwrap_or(center.round() as i32) as f64;
                let transition =
                    i > 0 && a.frames[i - 1].midi.is_some_and(|p| (m - p).abs() > 0.65);
                if !s.transitions || !transition {
                    cents = ((nearest - center) * 100.).clamp(-100., 100.) * s.amount
                }
            }
        }
        pc += (cents - pc) * (1. - (-20. / s.speed).exp());
        if !f.voiced || f.confidence < 0.85 {
            pc = 0.
        }
        let target = if s.in_mix {
            context
                .and_then(|c| c.frames.get(i))
                .map(|x| (x.rms + 3.).clamp(-36., -10.))
                .unwrap_or(s.target)
        } else {
            s.target
        };
        let gain = if s.rider && f.rms > (a.noise_floor + 6.).min(-45.) {
            ((target - f.rms) * s.rider_amount).clamp(-s.cut, s.boost)
        } else {
            0.
        };
        rg += (gain - rg) * (1. - (-20. / s.rider_speed).exp());
        bg += (f.breath - bg) * 0.25;
        pg += (f.plosive - pg) * 0.4;
        s.curves
            .push(super::curves::quantize([f.time, pc, rg, bg, pg]));
    }
    validate(s)
}
pub fn masking(a: &Analysis, b: &Analysis) -> Vec<Issue> {
    let mut out = vec![];
    for (i, f) in a.frames.iter().enumerate().step_by(10) {
        if f.rms < -50. {
            continue;
        }
        if let Some(g) = b.frames.get(i) {
            let overlap = (2..6).map(|k| f.bands[k].min(g.bands[k])).sum::<f64>();
            if overlap > 0.45 && g.rms > f.rms - 9. {
                out.push(Issue {
                    id: "masking".into(),
                    title: "Masking candidate".into(),
                    severity: "Low".into(),
                    confidence: "Low".into(),
                    evidence: format!(
                        "Overlap {:.0}%; não comprova perda de inteligibilidade",
                        overlap * 100.
                    ),
                    region: [f.time, (f.time + 0.5).min(a.duration)],
                    fix: Some("presence".into()),
                });
                if out.len() == 6 {
                    break;
                }
            }
        }
    }
    out
}
