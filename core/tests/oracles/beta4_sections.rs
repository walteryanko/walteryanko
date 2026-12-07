//! Frozen beta.4 section estimator, independent regression oracle.
use stempilot_core::{analysis, audio::Audio, db, spectrum::EstimatedSection};
use rustfft::{num_complex::Complex, FftPlanner};
#[derive(Clone)]
struct SectionFeature {
    level: f64,
    bands: [f64; 8],
    width: f64,
}

pub fn analyze(audio: &Audio) -> Vec<EstimatedSection> {
    if audio.duration() < 20.0 {
        return vec![];
    }
    let interval = 2.0;
    let count = (audio.duration() / interval).ceil() as usize;
    let mut features = Vec::with_capacity(count);
    let size = 2048;
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(size);
    for block in 0..count {
        let first = (block as f64 * interval * audio.sr as f64) as usize;
        let end = (((block + 1) as f64 * interval * audio.sr as f64) as usize).min(audio.frames());
        let (mut energy, mut mid, mut side) = (0.0, 0.0, 0.0);
        for i in first..end {
            let [l, r] = audio.frame(i);
            energy += (l * l + r * r) * 0.5;
            mid += ((l + r) * 0.5).powi(2);
            side += ((l - r) * 0.5).powi(2);
        }
        let mut bands = [0.0; 8];
        let mut total = 0.0;
        for offset in [first + (end - first) / 4, first + (end - first) * 3 / 4] {
            for channel in 0..audio.channels {
                let mut buffer: Vec<_> = (0..size)
                    .map(|i| {
                        Complex::new(
                            audio.frame(offset + i)[channel]
                                * (0.5
                                    - 0.5
                                        * (std::f64::consts::TAU * i as f64 / (size - 1) as f64)
                                            .cos()),
                            0.0,
                        )
                    })
                    .collect();
                fft.process(&mut buffer);
                for (i, bin) in buffer.iter().enumerate().take(size / 2).skip(1) {
                    let hz = i as f64 * audio.sr as f64 / size as f64;
                    let e = bin.norm_sqr();
                    total += e;
                    for j in 0..8 {
                        if hz >= analysis::BAND_EDGES[j] && hz < analysis::BAND_EDGES[j + 1] {
                            bands[j] += e;
                            break;
                        }
                    }
                }
            }
        }
        for b in &mut bands {
            *b /= total.max(1e-24);
        }
        features.push(SectionFeature {
            level: db((energy / (end - first).max(1) as f64).sqrt()),
            bands,
            width: (side / (mid + side).max(1e-24)).sqrt(),
        });
    }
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
            || audio.duration() - time < 6.0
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
            name:format!("{name} (estimate)"),start:pair[0] as f64*interval,end:(pair[1] as f64*interval).min(audio.duration()),confidence:"Low".into(),
            reason:format!("Limite candidato por mudança de energia/espectro; energia média {:.1} dBFS RMS. Nome musical sugerido pela energia relativa, requer confirmação.",summary.level),
        });
    }
    sections
}
