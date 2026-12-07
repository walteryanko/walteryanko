//! Numerical QA, not human listening or Windows/device certification.
use std::f64::consts::TAU;
use stempilot_core::{amp, db, loudness, master_export, mastering::*, translation};
fn process(s: &MasterState, sr: u32, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut p = MasterProcessor::new(s, sr).unwrap();
    let n = p.latency_frames();
    input
        .iter()
        .copied()
        .chain(std::iter::repeat_n([0.; 2], n))
        .map(|x| p.process(x))
        .skip(n)
        .collect()
}
fn rms(a: &[[f32; 2]]) -> f64 {
    (a.iter()
        .flat_map(|f| f.iter())
        .map(|v| (*v as f64).powi(2))
        .sum::<f64>()
        / (a.len() * 2) as f64)
        .sqrt()
}
#[test]
fn limiter_adversarial_sweeps_transients_clipped_phase_and_near_nyquist() {
    let mut worst = f64::NEG_INFINITY;
    for sr in [44100, 48000] {
        for release in [10., 120.] {
            for lookahead in [1., 10.] {
                for (kind, ceiling) in (0..7).flat_map(|k| [-1.,-0.1].map(|c| (k,c))) {
                    let mut state = MasterState::default();
                    state.enabled = true;
                    state.limiter.enabled = true;
                    state.limiter.ceiling = ceiling;
                    state.limiter.release = release;
                    state.limiter.lookahead = lookahead;
                    let mut rng = 123u32;
                    let input: Vec<_> = (0..sr / 2)
                        .map(|i| {
                            let t = i as f64 / sr as f64;
                            rng ^= rng << 13;
                            rng ^= rng >> 17;
                            rng ^= rng << 5;
                            let x = match kind {
                                0 => 2. * (TAU * (20. * t + sr as f64 * 0.49 * t * t)).sin(),
                                1 => {
                                    if i % 997 == 0 {
                                        8.
                                    } else {
                                        0.
                                    }
                                }
                                2 => 2. * (TAU * 0.489 * i as f64 + 0.5).sin(),
                                3 => {
                                    if i % 2 == 0 {
                                        2.
                                    } else {
                                        -2.
                                    }
                                }
                                4 => (6. * (TAU * 13001. * t).sin()).clamp(-1.8, 1.8),
                                5 => ((rng as f64 / u32::MAX as f64) * 2. - 1.) * 4.,
                                _ => {
                                    2. * (TAU * 0.249 * i as f64 + 0.785).sin()
                                        * if i % 2000 < 1000 { 1. } else { 0. }
                                }
                            };
                            [x as f32, (x * if kind == 2 { -0.7 } else { 0.7 }) as f32]
                        })
                        .collect();
                    let out = process(&state, sr, &input);
                    assert!(out.iter().flatten().all(|x| x.is_finite()));
                    let m = loudness::analyze_stereo(&out, sr).unwrap();
                    let tp = m.true_peak_dbtp.unwrap();
                    worst = worst.max(tp);
                    assert!(
                        tp <= ceiling+0.1 && tp<=0.,
                        "sr={sr} release={release} lookahead={lookahead} case={kind} TP={tp}"
                    );
                }
            }
        }
    }
    println!("112 adversarial cases; worst measured true peak {worst:.6} dBTP, ceilings -1.0/-0.1");
}
#[test]
fn clipper_soft_hard_is_deterministic_symmetric_and_no_dc() {
    for softness in [0., 0.5, 1.] {
        let mut s = MasterState::default();
        s.enabled = true;
        s.clipper.enabled = true;
        s.clipper.threshold = -8.;
        s.clipper.ceiling = -2.;
        s.clipper.softness = softness;
        let input: Vec<_> = (0..48000)
            .map(|i| {
                let x = (2. * (TAU * 1000. * i as f64 / 48000.).sin()) as f32;
                [x, -x]
            })
            .collect();
        let a = process(&s, 48000, &input);
        let b = process(&s, 48000, &input);
        assert_eq!(a, b);
        assert!(a
            .iter()
            .flatten()
            .all(|x| x.is_finite() && x.abs() <= amp(-2.) as f32 + 1e-6));
        assert!(a.iter().all(|f| (f[0] + f[1]).abs() < 1e-6));
        let mean = a.iter().map(|f| f[0] as f64).sum::<f64>() / a.len() as f64;
        assert!(mean.abs() < 1e-7);
    }
}
#[test]
fn dynamic_eq_link_range_attack_release_and_silence_remain_finite() {
    let mut s = MasterState::default();
    s.enabled = true;
    s.dynamic_eq.enabled = true;
    let band = &mut s.dynamic_eq.bands[1];
    band.enabled = true;
    band.frequency = 1000.;
    band.q = 1.;
    band.threshold = -35.;
    band.range = 6.;
    band.attack = 10.;
    band.release = 100.;
    let mut p = MasterProcessor::new(&s, 48000).unwrap();
    let mut max = 0f64;
    let mut previous = 0f32;
    let mut max_step = 0f32;
    for i in 0..96000 {
        let x = if i < 24000 || i >= 72000 {
            0.
        } else {
            (0.3 * (TAU * 1000. * i as f64 / 48000.).sin()) as f32
        };
        let y = p.process([x, x * 0.5]);
        assert!(y.iter().all(|v| v.is_finite()));
        assert!((y[1] - y[0] * 0.5).abs() < 1e-6);
        max_step = max_step.max((y[0] - previous).abs());
        previous = y[0];
        let gr = p.meters().dynamic_eq_reduction_db[1];
        assert!(gr <= 6.0001);
        max = max.max(gr);
    }
    assert!(max > 5.5);
    assert!(p.meters().dynamic_eq_reduction_db[1] < 0.1);
    assert!(max_step < 0.1);
}
#[test]
fn every_disabled_module_is_a_real_null() {
    let input: Vec<_> = (0..4000)
        .map(|i| {
            let x = (0.2 * (TAU * 550. * i as f64 / 48000.).sin()) as f32;
            [x, x * 0.4]
        })
        .collect();
    for module in 0..9 {
        let mut s = MasterState::default();
        s.enabled = true;
        match module {
            0 => s.input_trim.gain = 12.,
            1 => s.eq.bands[4].gain = 12.,
            2 => s.dynamic_eq.bands[1].range = 12.,
            3 => s.compressor.threshold = -48.,
            4 => s.imaging.high_width = 2.,
            5 => s.saturation.drive = 12.,
            6 => s.clipper.threshold = -12.,
            7 => s.limiter.input_gain = 12.,
            _ => s.output.gain = -18.,
        };
        assert_eq!(input, process(&s, 48000, &input));
    }
}
#[test]
fn translation_filters_and_mono_act_on_samples_codec_not_invented() {
    let sr = 48000;
    let input: Vec<_> = (0..sr)
        .map(|i| {
            let x = (0.2 * (TAU * 50. * i as f64 / sr as f64).sin()) as f32;
            [x, x]
        })
        .collect();
    for name in ["phone", "laptop", "small_speaker", "cheap_earbuds"] {
        let mut p = translation::TranslationMonitor::new(name, sr).unwrap();
        let output: Vec<_> = input.iter().map(|f| p.process(*f)).collect();
        assert!(db(rms(&output) / rms(&input)) < -10., "{name}");
    }
    let mut m = translation::TranslationMonitor::new("mono", sr).unwrap();
    assert_eq!(m.process([0.5, -0.5]), [0., 0.]);
    assert!(translation::TranslationMonitor::new("low_bitrate", sr).is_err());
}
#[test]
fn tpdf_noise_floor_seed_silence_and_float_contract() {
    let dir = tempfile::tempdir().unwrap();
    let frames = vec![[0.; 2]; 48000];
    for (format, bits) in [("pcm16", 16), ("pcm24", 24)] {
        let a = dir.path().join(format!("{format}.wav"));
        let b = dir.path().join(format!("{format}-again.wav"));
        master_export::write_wav(&a, &frames, 48000, format, true).unwrap();
        master_export::write_wav(&b, &frames, 48000, format, true).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        let mut r = hound::WavReader::open(&a).unwrap();
        let q: Vec<_> = r.samples::<i32>().map(|x| x.unwrap() as f64).collect();
        let mean = q.iter().sum::<f64>() / q.len() as f64;
        let level = 20.
            * ((q.iter().map(|v| v * v).sum::<f64>() / q.len() as f64).sqrt()
                / ((1u64 << (bits - 1)) - 1) as f64)
                .log10();
        let expected = if bits == 16 { -96.3 } else { -144.5 };
        assert!((level - expected).abs() < 0.3, "{format}: {level} dBFS");
        assert!(mean.abs() < 0.01);
        println!("{format} TPDF silence RMS {level:.4} dBFS");
    }
    let f = dir.path().join("float.wav");
    assert!(master_export::write_wav(&f, &frames, 48000, "float32", true).is_err());
    master_export::write_wav(&f, &frames, 48000, "float32", false).unwrap();
    let mut reader = hound::WavReader::open(f).unwrap();
    assert!(reader.samples::<f32>().all(|s| s.unwrap() == 0.));
}
