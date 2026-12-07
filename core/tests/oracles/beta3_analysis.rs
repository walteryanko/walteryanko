//! Frozen beta.3 analyzer used only as a regression oracle.
use stempilot_core::{audio::Audio, db, Metrics};
use rustfft::{num_complex::Complex, FftPlanner};
use stempilot_core::analysis::BAND_EDGES;
pub fn analyze(a: &Audio) -> Metrics {
    let n = a.frames();
    let mut peak = 0.0f64;
    let (mut sum, mut ll, mut rr, mut lr, mut mid, mut side) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut windows = vec![];
    let mut win = 0.0;
    let hop = ((a.sr / 10) as usize).max(1);
    for i in 0..n {
        let [l, r] = a.frame(i);
        peak = peak.max(l.abs()).max(r.abs());
        let e = (l * l + r * r) * 0.5;
        sum += e;
        win += e;
        ll += l * l;
        rr += r * r;
        lr += l * r;
        mid += ((l + r) * 0.5).powi(2);
        side += ((l - r) * 0.5).powi(2);
        if (i + 1) % hop == 0 {
            windows.push((win / hop as f64).sqrt());
            win = 0.0;
        }
    }
    let rms = (sum / n.max(1) as f64).sqrt();
    let mut active: Vec<f64> = windows
        .iter()
        .copied()
        .filter(|x| *x > rms * 0.1 && *x > 0.00001)
        .collect();
    let active_rms = if active.is_empty() {
        rms
    } else {
        (active.iter().map(|x| x * x).sum::<f64>() / active.len() as f64).sqrt()
    };
    let transients = windows
        .windows(2)
        .filter(|w| w[1] > w[0] * 1.7 && w[1] > rms * 0.3)
        .count() as f64
        / a.duration().max(0.001);
    active.sort_by(f64::total_cmp);
    let dynamic = if active.len() > 2 {
        db(active[active.len() * 95 / 100]) - db(active[active.len() * 10 / 100])
    } else {
        0.0
    };
    // Spectral overview: at most 600 uniformly distributed FFT windows, stereo channel energy.
    let size = 2048;
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(size);
    let mut buffer = vec![Complex::new(0.0, 0.0); size];
    let mut bands = [0.0; 8];
    let mut mean_power = vec![0.0; size / 2];
    let (mut centroid_num, mut total) = (0.0, 0.0);
    let count = 600.min((n / size).max(1));
    for w in 0..count {
        let offset = if count > 1 {
            w * n.saturating_sub(size) / (count - 1)
        } else {
            0
        };
        for channel in 0..a.channels {
            for (k, b) in buffer.iter_mut().enumerate() {
                let f = a.frame(offset + k)[channel];
                let window =
                    0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / (size - 1) as f64).cos();
                *b = Complex::new(f * window, 0.0);
            }
            fft.process(&mut buffer);
            for (k, v) in buffer.iter().enumerate().take(size / 2).skip(1) {
                let hz = k as f64 * a.sr as f64 / size as f64;
                let e = v.norm_sqr();
                mean_power[k] += e;
                total += e;
                centroid_num += hz * e;
                for b in 0..8 {
                    if hz >= BAND_EDGES[b] && hz < BAND_EDGES[b + 1] {
                        bands[b] += e;
                        break;
                    }
                }
            }
        }
    }
    for b in &mut bands {
        *b /= total.max(1e-20);
    }
    // Geometric/arithmetic mean of the power spectrum, excluding DC. A silent
    // signal has no measurable flatness; report zero instead of dividing by zero.
    let spectral_flatness = if total > 1e-18 {
        let bins = &mean_power[1..];
        let arithmetic = bins.iter().sum::<f64>() / bins.len() as f64;
        let geometric =
            (bins.iter().map(|v| v.max(1e-30).ln()).sum::<f64>() / bins.len() as f64).exp();
        (geometric / arithmetic.max(1e-30)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Metrics {
        peak_dbfs: db(peak),
        rms_dbfs: db(rms),
        active_rms_dbfs: db(active_rms),
        approx_loudness: db(rms) - 0.691,
        crest_factor: db(peak) - db(rms),
        dynamic_range: dynamic,
        spectral_centroid: centroid_num / total.max(1e-20),
        spectral_flatness,
        low_energy_ratio: bands[0] + bands[1],
        bands,
        stereo_width: (side / (mid + side).max(1e-20)).sqrt(),
        correlation: if ll * rr > 1e-20 {
            lr / (ll * rr).sqrt()
        } else {
            1.0
        },
        transient_activity: transients,
        sibilance_proxy: bands[6],
    }
}
