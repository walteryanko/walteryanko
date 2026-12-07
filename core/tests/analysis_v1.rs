use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{analysis, audio::Audio, spectrum::*, Mix, Processing, Project};

fn signal(seconds: f64, f: impl Fn(usize, f64) -> f32) -> Audio {
    let sr = 48000;
    Audio { disk: None, samples: Arc::new(
            (0..(seconds * sr as f64) as usize)
                .map(|i| f(i, i as f64 / sr as f64))
                .collect(),
        ),
        channels: 1,
        sr,
    }
}
fn request(post: bool) -> SpectrumRequest {
    SpectrumRequest {
        track_ids: vec!["tone".into()],
        position_seconds: 0.4,
        post,
        smoothing: 0.0,
    }
}
fn state(audio: Audio) -> (BTreeMap<String, Audio>, Mix) {
    let mut mix = Mix::default();
    mix.tracks.insert("tone".into(), Processing::default());
    (BTreeMap::from([("tone".into(), audio)]), mix)
}
fn maximum(trace: &SpectrumTrace) -> (usize, f64) {
    trace
        .magnitudes_db
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

#[test]
fn real_fft_finds_tone_and_calibrated_amplitude() {
    let hz = 48000.0 * 171.0 / FFT_SIZE as f64;
    let audio = signal(1.0, |_, t| {
        (0.5 * (std::f64::consts::TAU * hz * t).sin()) as f32
    });
    let (sources, mix) = state(audio);
    let spectrum = snapshot(&sources, &mix, &[], 48000, &request(false)).unwrap();
    let (bin, db) = maximum(&spectrum.tracks[0]);
    assert!((spectrum.frequencies_hz[bin] / hz - 1.0).abs() < 0.06);
    assert!((db + 6.0206).abs() < 0.15, "amplitude {db}");
    assert!(spectrum.tracks[0]
        .magnitudes_db
        .iter()
        .all(|x| x.is_finite()));
}

#[test]
fn post_fft_observes_real_eq_and_gain_without_mutating_state() {
    let audio = signal(1.0, |_, t| {
        (0.25 * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32
    });
    let (sources, mut mix) = state(audio);
    let pre = snapshot(&sources, &mix, &[], 48000, &request(false)).unwrap();
    let p = mix.tracks.get_mut("tone").unwrap();
    p.gain = -6.0;
    p.eq[5].enabled = true;
    p.eq[5].frequency = 1000.0;
    p.eq[5].gain = -12.0;
    p.eq[5].q = 1.0;
    let before = serde_json::to_string(&mix).unwrap();
    let post = snapshot(&sources, &mix, &[], 48000, &request(true)).unwrap();
    let reduction = maximum(&pre.tracks[0]).1 - maximum(&post.tracks[0]).1;
    assert!(
        (reduction - 21.0103).abs() < 0.25,
        "includes -6 gain, -12 EQ, mono center -3 dB; reduction {reduction}"
    );
    assert_eq!(before, serde_json::to_string(&mix).unwrap());
}

#[test]
fn spectrum_stereo_energy_does_not_cancel_antiphase_audio() {
    let mut samples = vec![];
    for i in 0..48000 {
        let v = (0.4 * (std::f64::consts::TAU * 1000.0 * i as f64 / 48000.0).sin()) as f32;
        samples.extend([v, -v]);
    }
    let (sources, mix) = state(Audio { disk: None, samples: Arc::new(samples),
        channels: 2,
        sr: 48000,
    });
    let spectrum = snapshot(&sources, &mix, &[], 48000, &request(false)).unwrap();
    assert!(maximum(&spectrum.tracks[0]).1 > -10.0);
    assert!(spectrum.tracks[0].correlation < -0.999);
}

#[test]
fn spectrum_rejects_unknown_track_and_unbounded_parameters() {
    let (sources, mix) = state(signal(1.0, |_, _| 0.0));
    for position in [f64::NAN, f64::INFINITY, -1.0, 1000000.0] {
        let mut q = request(false);
        q.position_seconds = position;
        assert!(snapshot(&sources, &mix, &[], 48000, &q).is_err());
    }
    let mut q = request(false);
    q.track_ids = vec!["../../Windows/System32".into()];
    assert!(snapshot(&sources, &mix, &[], 48000, &q).is_err());
    q = request(false);
    q.track_ids = vec!["tone".into(); 9];
    assert!(snapshot(&sources, &mix, &[], 48000, &q).is_err());
    q = request(false);
    q.smoothing = f64::NAN;
    assert!(snapshot(&sources, &mix, &[], 48000, &q).is_err());
}

#[test]
fn silence_has_no_invented_tempo_key_or_sections() {
    let music = analyze_music(&signal(24.0, |_, _| 0.0));
    assert!(music.bpm.is_none());
    assert!(music.key.is_none());
    assert!(music.sections.is_empty());
    assert_eq!(music.bpm_confidence, "Low");
    assert_eq!(music.metrics.spectral_flatness, 0.0);
    let empty = Audio { disk: None, samples: Arc::new(vec![]),
        channels: 1,
        sr: 48000,
    };
    let empty = analyze_music(&empty);
    assert!(empty.bpm.is_none());
    assert!(empty.key.is_none());
    assert!(empty.sections.is_empty());
}

#[test]
fn tempo_tracks_measured_120_bpm_attack_periodicity() {
    let music = analyze_music(&signal(16.0, |_, t| {
        let phase = t % 0.5;
        (0.7 * (-phase * 40.0).exp() * (std::f64::consts::TAU * 80.0 * t).sin()) as f32
    }));
    let bpm = music
        .bpm
        .expect("regular synthetic kick must have a tempo candidate");
    assert!((bpm - 120.0).abs() < 2.0, "estimated {bpm}");
}

#[test]
fn constant_tone_has_no_fabricated_key_or_section_labels() {
    let music = analyze_music(&signal(24.0, |_, t| {
        (0.25 * (std::f64::consts::TAU * 440.0 * t).sin()) as f32
    }));
    assert!(music.key.is_none(), "one note does not establish a key");
    assert!(
        music.sections.is_empty(),
        "steady signal does not imply verse/chorus"
    );
    assert!(music.metrics.spectral_flatness < 0.01);
}

#[test]
fn key_estimate_uses_actual_chroma_of_tonal_sequence() {
    // A synthetic C-major phrase with weighted tonic/third/fifth plus the other
    // scale tones provides enough evidence for a candidate, unlike one sine.
    let notes = [60, 64, 67, 60, 65, 69, 60, 62, 71, 64, 67, 60];
    let music = analyze_music(&signal(24.0, |_, t| {
        let note = notes[((t / 2.0) as usize).min(notes.len() - 1)];
        let hz = 440.0 * 2.0_f64.powf((note as f64 - 69.0) / 12.0);
        (0.3 * (std::f64::consts::TAU * hz * t).sin()) as f32
    }));
    assert_eq!(music.key.as_deref(), Some("C major"));
    assert!(matches!(music.key_confidence.as_str(), "Low" | "Medium"));
}

#[test]
fn section_boundaries_follow_actual_energy_and_spectral_changes() {
    let music = analyze_music(&signal(48.0, |_, t| {
        let (amp, hz) = if t < 12.0 {
            (0.025, 180.0)
        } else if t < 28.0 {
            (0.3, 1800.0)
        } else {
            (0.05, 380.0)
        };
        (amp * (std::f64::consts::TAU * hz * t).sin()) as f32
    }));
    assert!(music.sections.len() >= 3, "{:?}", music.sections);
    assert!(music.sections.iter().any(|s| (s.start - 12.0).abs() <= 2.0));
    assert!(music.sections.iter().any(|s| (s.start - 28.0).abs() <= 2.0));
    assert!(music
        .sections
        .iter()
        .all(|s| s.confidence == "Low" && s.name.contains("estimate") && s.start < s.end));
}

#[test]
fn spectral_flatness_distinguishes_noise_from_tone() {
    let tone = analysis::analyze(&signal(1.0, |_, t| {
        (0.3 * (std::f64::consts::TAU * 440.0 * t).sin()) as f32
    }));
    let mut rng = 0x31415926u32;
    let samples: Vec<_> = (0..48000)
        .map(|_| {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            (rng as f64 / u32::MAX as f64 * 0.6 - 0.3) as f32
        })
        .collect();
    let noise = analysis::analyze(&Audio { disk: None, samples: Arc::new(samples),
        channels: 1,
        sr: 48000,
    });
    assert!(noise.spectral_flatness > 0.8, "{}", noise.spectral_flatness);
    assert!(noise.spectral_flatness > tone.spectral_flatness + 0.5);
}

#[test]
fn health_uses_actual_clipping_measurement_and_remains_finite() {
    let project = Project::new("Synthetic", 48000);
    let safe = mix_health(&project, -6.0, -18.0);
    let clipped = mix_health(&project, 2.0, -8.0);
    assert!(
        clipped
            .categories
            .iter()
            .find(|c| c.name == "Headroom")
            .unwrap()
            .score
            < safe
                .categories
                .iter()
                .find(|c| c.name == "Headroom")
                .unwrap()
                .score
    );
    assert_eq!(safe.headroom_db, 6.0);
    assert!(safe.note.contains("heurístico"));
    assert!(serde_json::to_string(&mix_health(&project, f64::NAN, f64::INFINITY)).is_ok());
}
