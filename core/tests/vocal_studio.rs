use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{
    audio::Audio,
    dsp::Renderer,
    model::*,
    vocal::{self as v, analysis as va, plan as vp, processor::Processor},
};
fn tone(hz: f64, sr: u32, seconds: f64, channels: usize) -> Audio {
    let mut samples = vec![];
    for i in 0..(seconds * sr as f64) as usize {
        let x = (0.15 * (std::f64::consts::TAU * hz * i as f64 / sr as f64).sin()) as f32;
        for _ in 0..channels {
            samples.push(x)
        }
    }
    Audio {
        disk: None,
        samples: Arc::new(samples),
        channels,
        sr,
    }
}
fn analyze(a: &Audio) -> va::Analysis {
    va::analyze(a, &mut || false, &mut |_, _| {}).unwrap()
}
fn render(a: &Audio, s: v::State) -> Vec<[f32; 2]> {
    let mut p = Processor::new(s, a.sr).unwrap();
    (0..a.frames())
        .map(|i| p.frame(a, i).map(|x| x as f32))
        .collect()
}
fn energy(x: &[[f32; 2]]) -> f64 {
    (x.iter().map(|f| (f[0] as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}
fn sine_power(x: &[[f32; 2]], sr: u32, hz: f64) -> f64 {
    let (c, s) = x.iter().enumerate().fold((0., 0.), |(c, s), (i, x)| {
        let t = std::f64::consts::TAU * hz * i as f64 / sr as f64;
        (c + x[0] as f64 * t.cos(), s + x[0] as f64 * t.sin())
    });
    (c * c + s * s).sqrt() / x.len() as f64
}
fn mix() -> Mix {
    let mut m = Mix::default();
    m.master = 0.;
    m.tracks.insert(
        "00000000-0000-4000-8000-000000000001".into(),
        Processing::default(),
    );
    m.routing.insert(
        "00000000-0000-4000-8000-000000000001".into(),
        "vocal_bus".into(),
    );
    m
}
#[test]
fn yin_known_frequency_and_confidence() {
    for f in [80., 110., 220., 440., 880.] {
        let x: Vec<_> = (0..480)
            .map(|i| 0.2 * (std::f64::consts::TAU * f * i as f64 / 12000.).sin())
            .collect();
        let (h, c) = va::yin(&x, 12000.);
        assert!((h.unwrap() - f).abs() < 2., "{f} {h:?}");
        assert!(c > 0.97);
    }
}
#[test]
fn yin_silence_low_confidence() {
    assert_eq!(va::yin(&vec![0.; 480], 12000.).0, None)
}
#[test]
fn analysis_real_loudness_pitch_rates_channels() {
    for sr in [44100, 48000, 96000] {
        for ch in [1, 2] {
            let a = analyze(&tone(220., sr, 0.7, ch));
            assert!(a.frames.len() > 30);
            assert!(a.loudness.sample_peak_dbfs.unwrap() < -15.);
            assert!(a.mean_confidence > 0.95);
            assert!(a
                .frames
                .iter()
                .filter_map(|f| f.hz)
                .any(|f| (f - 220.).abs() < 1.));
        }
    }
}
#[test]
fn neutral_and_module_bypass_are_exact() {
    let a = tone(220., 48000, 0.1, 2);
    let raw: Vec<_> = (0..a.frames())
        .map(|i| a.frame(i).map(|x| x as f32))
        .collect();
    assert_eq!(raw, render(&a, v::State::default()));
    let mut s = v::State::default();
    s.enabled = false;
    s.cleanup = true;
    s.pitch = true;
    s.deess = true;
    s.rider = true;
    s.delay = true;
    assert_eq!(raw, render(&a, s));
}
#[test]
fn dc_filter_reduces_bias() {
    let mut a = tone(220., 48000, 1., 1);
    Arc::make_mut(&mut a.samples)
        .iter_mut()
        .for_each(|x| *x += 0.05);
    let mut s = v::State::default();
    s.cleanup = true;
    let out = render(&a, s);
    let mean = out[24000..].iter().map(|f| f[0] as f64).sum::<f64>() / 24000.;
    assert!(mean.abs() < 0.001, "{mean}");
}
#[test]
fn deesser_attenuates_highs_and_listen_is_difference() {
    let mut a = tone(6000., 48000, 1., 1);
    for (i, x) in Arc::make_mut(&mut a.samples).iter_mut().enumerate() {
        *x += 0.05 * (std::f32::consts::TAU * 220. * i as f32 / 48000.).sin()
    }
    let mut s = v::State::default();
    s.deess = true;
    s.threshold = -35.;
    s.reduction = 8.;
    s.low = 4000.;
    s.high = 11000.;
    let out = render(&a, s.clone());
    let raw = render(&a, v::State::default());
    assert!(
        sine_power(&out[24000..], 48000, 6000.) < sine_power(&raw[24000..], 48000, 6000.) * 0.85
    );
    s.listen = true;
    let removed = render(&a, s);
    for i in 0..raw.len() {
        assert!((out[i][0] + removed[i][0] - raw[i][0]).abs() < 1e-6)
    }
}
#[test]
fn region_keeps_outside_exact() {
    let a = tone(6000., 48000, 1., 2);
    let mut s = v::State::default();
    s.deess = true;
    s.threshold = -35.;
    s.region = Some([0.3, 0.6]);
    let out = render(&a, s);
    for i in (0..14400).chain(28801..48000) {
        assert_eq!(out[i][0], a.frame(i)[0] as f32)
    }
}
#[test]
fn invalid_values_are_rejected() {
    for value in [f64::NAN, f64::INFINITY, 1e6] {
        let mut s = v::State::default();
        s.boost = value;
        assert!(v::validate(&s).is_err())
    }
    let mut s = v::State::default();
    s.low = 11000.;
    s.high = 5000.;
    assert!(v::validate(&s).is_err());
    s = v::State::default();
    s.hum = 55.;
    assert!(v::validate(&s).is_err())
}
#[test]
fn analysis_cancellation_empty_nan() {
    let mut a = tone(220., 48000, 0.1, 1);
    assert!(va::analyze(&a, &mut || true, &mut |_, _| {}).is_err());
    Arc::make_mut(&mut a.samples)[0] = f32::NAN;
    assert!(va::analyze(&a, &mut || false, &mut |_, _| {}).is_err());
    assert!(va::analyze(&tone(1., 48000, 0., 1), &mut || false, &mut |_, _| {}).is_err())
}
#[test]
fn low_confidence_never_corrected() {
    let mut a = analyze(&tone(225., 48000, 1., 1));
    for f in &mut a.frames {
        f.confidence = 0.3
    }
    let mut s = v::State::default();
    s.pitch = true;
    s.amount = 0.65;
    va::prepare(&mut s, &a, None).unwrap();
    assert!(s.curves.iter().all(|c| c[1] == 0.))
}
#[test]
fn natural_pitch_moves_towards_target() {
    let a = tone(225., 48000, 2., 1);
    let analysis = analyze(&a);
    let mut s = v::State::default();
    s.pitch = true;
    s.amount = 0.65;
    va::prepare(&mut s, &analysis, None).unwrap();
    let out = Audio::from_stereo(render(&a, s), 48000);
    let result = analyze(&out);
    let hz: Vec<_> = result
        .frames
        .iter()
        .skip(25)
        .filter(|f| f.confidence > 0.85)
        .filter_map(|f| f.hz)
        .collect();
    let mean = hz.iter().sum::<f64>() / hz.len() as f64;
    assert!(mean < 224. && mean > 218., "corrected {mean}");
}
#[test]
fn rider_bounded_and_reduces_phrase_variance() {
    let mut a = tone(220., 48000, 4., 1);
    for (i, x) in Arc::make_mut(&mut a.samples).iter_mut().enumerate() {
        if i < 96000 {
            *x *= 0.25
        }
    }
    let analysis = analyze(&a);
    let mut s = v::State::default();
    s.rider = true;
    s.rider_speed = 150.;
    s.rider_amount = 1.;
    s.boost = 6.;
    s.cut = 6.;
    va::prepare(&mut s, &analysis, None).unwrap();
    assert!(s.curves.iter().all(|c| c[2] >= -6. && c[2] <= 6.));
    let raw = render(&a, v::State::default());
    let out = render(&a, s);
    let ratio = |x: &Vec<[f32; 2]>| energy(&x[144000..]) / energy(&x[48000..96000]);
    assert!(ratio(&out) < ratio(&raw) * 0.7);
}
#[test]
fn curves_roundtrip_is_deterministic() {
    let a = tone(224., 48000, 0.5, 1);
    let analysis = analyze(&a);
    let mut s = v::State::default();
    s.pitch = true;
    s.rider = true;
    va::prepare(&mut s, &analysis, None).unwrap();
    let serialized = serde_json::to_string(&s).unwrap();
    let back: v::State = serde_json::from_str(&serialized).unwrap();
    assert_eq!(s, back);
    assert_eq!(render(&a, s), render(&a, back));
}
#[test]
fn custom_and_all_modal_scales() {
    assert_eq!(v::notes(2, 0, 4095), vec![0, 2, 3, 5, 7, 9, 10]);
    assert_eq!(v::notes(13, 5, 1 | 1 << 3 | 1 << 7), vec![0, 3, 7]);
    for i in 0..14 {
        assert!(!v::notes(i, 11, 4095).is_empty())
    }
}
#[test]
fn offset_is_real_and_bounded() {
    let a = tone(220., 48000, 0.5, 1);
    let mut s = v::State::default();
    s.offset = 100.;
    let out = render(&a, s);
    assert!(out[..4800].iter().all(|f| f[0] == 0.));
    for i in 4800..10000 {
        assert_eq!(out[i][0], a.frame(i - 4800)[0] as f32)
    }
}
#[test]
fn timing_aligns_phrase_envelope() {
    let mut a = analyze(&tone(220., 48000, 4., 1));
    for (i, f) in a.frames.iter_mut().enumerate() {
        f.rms = -50. + 25. * ((i as f64 * 0.047).sin() + 0.35 * (i as f64 * 0.173).cos());
    }
    let mut b = a.clone();
    for i in 0..b.frames.len() {
        b.frames[i].rms = if i >= 6 { a.frames[i - 6].rms } else { -65. };
    }
    let r = v::timing::align(&a, &b, "Natural").unwrap();
    assert!((r.offset_ms + 60.).abs() < 0.01, "{}", r.offset_ms);
    assert!(r.confidence > 0.9);
}
#[test]
fn valid_invalid_unknown_and_malformed_plans() {
    let a = analyze(&tone(220., 48000, 0.5, 1));
    let m = mix();
    let mut p = vp::local(
        "00000000-0000-4000-8000-000000000001",
        "reduz a sibilância",
        &a,
        &m,
    );
    assert!(vp::apply(&p, &m, 48000).is_ok());
    p.operations[0].processor = "shell".into();
    assert!(vp::apply(&p, &m, 48000).is_err());
    p = vp::local("00000000-0000-4000-8000-000000000001", "presence", &a, &m);
    p.operations[0]
        .parameters
        .insert("db".into(), serde_json::json!(99));
    assert!(vp::apply(&p, &m, 48000).is_err());
    assert!(serde_json::from_str::<vp::VocalMixPlan>("{bad json}").is_err());
}
#[test]
fn context_rider_requires_analysis() {
    let a = analyze(&tone(220., 48000, 0.5, 1));
    let mut s = v::State::default();
    s.in_mix = true;
    s.context = Some("instrumental".into());
    assert!(va::prepare(&mut s, &a, None).is_err());
    va::prepare(&mut s, &a, Some(&a)).unwrap();
}
#[test]
fn masking_is_only_candidate() {
    let a = analyze(&tone(2200., 48000, 0.6, 1));
    let issues = va::masking(&a, &a);
    assert!(!issues.is_empty());
    assert!(issues
        .iter()
        .all(|i| i.title == "Masking candidate" && i.confidence == "Low"));
}
#[test]
fn wav_export_verifies_bit_depth_rate_and_cancel_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let audio = BTreeMap::from([(
        "00000000-0000-4000-8000-000000000001".into(),
        tone(220., 48000, 0.3, 1),
    )]);
    let m = mix();
    for (format, bits, rate) in [
        ("pcm16", 16, 44100),
        ("pcm24", 24, 48000),
        ("float32", 32, 96000),
    ] {
        let path = dir.path().join(format!("{format}.wav"));
        let r = v::export::write(
            &path,
            &audio,
            &m,
            &[],
            48000,
            rate,
            format,
            &mut || false,
            &mut |_, _| {},
        )
        .unwrap();
        let w = hound::WavReader::open(path).unwrap();
        assert_eq!(w.spec().bits_per_sample, bits);
        assert_eq!(w.spec().sample_rate, rate);
        assert_eq!(r.frames, (rate as f64 * 0.3) as usize);
    }
    let path = dir.path().join("cancel.wav");
    assert!(v::export::write(
        &path,
        &audio,
        &m,
        &[],
        48000,
        48000,
        "pcm24",
        &mut || true,
        &mut |_, _| {}
    )
    .is_err());
    assert!(!path.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}
#[test]
fn runaway_export_fails_without_silent_normalization() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = mix();
    m.tracks
        .get_mut("00000000-0000-4000-8000-000000000001")
        .unwrap()
        .gain = 12.;
    m.master = 12.;
    let audio = BTreeMap::from([(
        "00000000-0000-4000-8000-000000000001".into(),
        tone(220., 48000, 0.2, 1),
    )]);
    let path = dir.path().join("clip.wav");
    assert!(v::export::write(
        &path,
        &audio,
        &m,
        &[],
        48000,
        48000,
        "pcm24",
        &mut || false,
        &mut |_, _| {}
    )
    .is_err());
    assert!(!path.exists());
}
#[test]
fn legacy_mix_defaults_and_vocal_project_reopen() {
    let mut m = mix();
    let legacy = serde_json::to_value(&m).unwrap();
    let mut legacy = legacy.as_object().unwrap().clone();
    legacy.remove("vocal");
    let back: Mix = serde_json::from_value(serde_json::Value::Object(legacy)).unwrap();
    assert!(back.vocal.tracks.is_empty());
    m.vocal.tracks.insert(
        "00000000-0000-4000-8000-000000000001".into(),
        v::State::default(),
    );
    let encoded = serde_json::to_string(&m).unwrap();
    assert_eq!(m, serde_json::from_str::<Mix>(&encoded).unwrap());
}
#[test]
fn native_renderer_and_vocal_bus_use_same_dsp() {
    let a = tone(6000., 48000, 0.5, 1);
    let audio = BTreeMap::from([("00000000-0000-4000-8000-000000000001".into(), a)]);
    let mut m = mix();
    let mut s = v::State::default();
    s.deess = true;
    s.threshold = -35.;
    m.vocal
        .tracks
        .insert("00000000-0000-4000-8000-000000000001".into(), s);
    let mut processed = Renderer::new(&audio, &m, &[], 48000).unwrap();
    m.vocal.bypass = true;
    let mut raw = Renderer::new(&audio, &m, &[], 48000).unwrap();
    let mut pe = 0.;
    let mut re = 0.;
    for _ in 0..24000 {
        pe += processed.next_frame()[0].powi(2);
        re += raw.next_frame()[0].powi(2)
    }
    assert!(pe < re * 0.85);
}
#[test]
fn delay_tail_and_seek_are_finite() {
    let a = tone(220., 44100, 0.2, 2);
    let mut s = v::State::default();
    s.delay = true;
    s.feedback = 0.6;
    s.wet = 0.5;
    let mut p = Processor::new(s, 44100).unwrap();
    for i in 0..44100 {
        assert!(p.frame(&a, i).iter().all(|v| v.is_finite() && v.abs() < 1.))
    }
    let first = p.frame(&a, 100);
    p.reset();
    assert_eq!(first, p.frame(&a, 100));
}
