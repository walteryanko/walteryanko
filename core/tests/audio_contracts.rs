use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{
    analysis,
    audio::{self, Audio},
    dsp, plan, project, *,
};
fn sine(hz: f64, level: f64, seconds: f64) -> Audio {
    Audio { disk: None, samples: Arc::new(
            (0..(48000.0 * seconds) as usize)
                .map(|i| ((i as f64 / 48000.0 * std::f64::consts::TAU * hz).sin() * level) as f32)
                .collect(),
        ),
        channels: 1,
        sr: 48000,
    }
}
fn track(name: &str, role: &str, a: &Audio) -> Track {
    Track {
        id: id(),
        name: name.into(),
        role: role.into(),
        file: "audio/test.wav".into(),
        sha256: String::new(),
        duration: a.duration(),
        sample_rate: a.sr,
        channels: a.channels as u16,
        waveform: audio::waveform(a),
        metrics: analysis::analyze(a),
        color: 0,
    }
}
fn setup(items: Vec<(&str, &str, Audio)>) -> (Project, BTreeMap<String, Audio>) {
    let mut p = Project::new("QA", 48000);
    p.mix.master = 0.0;
    let mut sources = BTreeMap::new();
    for (n, r, a) in items {
        let t = track(n, r, &a);
        p.mix.tracks.insert(t.id.clone(), Processing::default());
        sources.insert(t.id.clone(), a);
        p.tracks.push(t);
    }
    p.versions.clear();
    p.snapshot("Original", None);
    (p, sources)
}
fn energy(samples: &[[f32; 2]], start: usize, end: usize) -> f64 {
    samples[start..end]
        .iter()
        .flat_map(|f| f.iter())
        .map(|s| (*s as f64).powi(2))
        .sum::<f64>()
        / ((end - start) * 2) as f64
}
#[test]
fn mp3_gapless_metadata_preserves_stem_alignment() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let wav = audio::decode(&root.join("tone.wav"), 1_000_000).unwrap();
    let mp3 = audio::decode(&root.join("tone.mp3"), 1_000_000).unwrap();
    assert_eq!(wav.frames(), 48000);
    assert_eq!(mp3.frames(), wav.frames());
    assert_eq!(mp3.channels, wav.channels);
    assert_eq!(mp3.sr, wav.sr);
    let dot: f64 = wav
        .samples
        .iter()
        .zip(mp3.samples.iter())
        .map(|(a, b)| *a as f64 * *b as f64)
        .sum();
    let power = |samples: &[f32]| samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
    let correlation = dot / (power(&wav.samples) * power(&mp3.samples)).sqrt();
    assert!(
        correlation > 0.995,
        "MP3 has an unexpected timing/phase shift: {correlation}"
    );
}
#[test]
fn gain_and_pan_change_real_samples() {
    let (p, s) = setup(vec![("Tone", "other", sine(1000.0, 0.2, 1.0))]);
    let id = &p.tracks[0].id;
    let original = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    let mut mix = p.mix.clone();
    mix.tracks.get_mut(id).unwrap().gain = -6.0;
    let quiet = dsp::render(&s, &mix, &[], 48000, false).unwrap();
    assert!(
        (10.0 * (energy(&quiet, 1000, 48000) / energy(&original, 1000, 48000)).log10() + 6.0).abs()
            < 0.001
    );
    mix.tracks.get_mut(id).unwrap().pan = -1.0;
    let left = dsp::render(&s, &mix, &[], 48000, false).unwrap();
    assert!(left.iter().all(|s| s[1].abs() < 1e-9));
    assert!(left.iter().any(|s| s[0].abs() > 0.05));
}
#[test]
fn parametric_eq_has_measured_cut() {
    let (p, s) = setup(vec![("Tone", "other", sine(1000.0, 0.2, 1.0))]);
    let mut m = p.mix.clone();
    let b = &mut m.tracks.get_mut(&p.tracks[0].id).unwrap().eq[5];
    b.enabled = true;
    b.frequency = 1000.0;
    b.gain = -12.0;
    b.q = 1.0;
    let before = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    let after = dsp::render(&s, &m, &[], 48000, false).unwrap();
    let cut = 10.0 * (energy(&after, 5000, 48000) / energy(&before, 5000, 48000)).log10();
    assert!((cut + 12.0).abs() < 0.05, "{cut}");
}
#[test]
fn filters_and_shelves_are_audible() {
    for (index, hz, gain, min_cut) in [
        (0, 50.0, 0.0, 8.0),
        (1, 10000.0, 0.0, 8.0),
        (2, 40.0, -9.0, 6.0),
        (3, 12000.0, -9.0, 5.0),
    ] {
        let (p, s) = setup(vec![("Tone", "other", sine(hz, 0.2, 0.4))]);
        let mut m = p.mix.clone();
        let b = &mut m.tracks.get_mut(&p.tracks[0].id).unwrap().eq[index];
        b.enabled = true;
        b.gain = gain;
        b.frequency = match index {
            0 => 200.0,
            1 => 2000.0,
            2 => 300.0,
            _ => 4000.0,
        };
        let before = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
        let after = dsp::render(&s, &m, &[], 48000, false).unwrap();
        let cut = 10.0 * (energy(&after, 4000, 19000) / energy(&before, 4000, 19000)).log10();
        assert!(cut < -min_cut, "index {index}: {cut}");
    }
}
#[test]
fn compressor_reports_reduction_and_changes_audio() {
    let (p, s) = setup(vec![("Vocal", "lead_vocal", sine(220.0, 0.7, 1.0))]);
    let mut m = p.mix.clone();
    let c = &mut m.tracks.get_mut(&p.tracks[0].id).unwrap().compressor;
    c.enabled = true;
    c.threshold = -24.0;
    c.ratio = 4.0;
    c.attack = 2.0;
    let dry = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    let compressed = dsp::render(&s, &m, &[], 48000, false).unwrap();
    assert!(energy(&compressed, 5000, 47000) < energy(&dry, 5000, 47000) * 0.2);
    let mut r = dsp::Renderer::new(&s, &m, &[], 48000).unwrap();
    for _ in 0..48000 {
        r.next_frame();
    }
    assert!(r.reductions().values().next().unwrap() > &10.0);
}
#[test]
fn saturation_generates_harmonic_content() {
    let (p, s) = setup(vec![("Bass", "bass", sine(100.0, 0.4, 1.0))]);
    let mut m = p.mix.clone();
    let sat = &mut m.tracks.get_mut(&p.tracks[0].id).unwrap().saturation;
    sat.drive = 18.0;
    sat.mix = 1.0;
    let wet = dsp::render(&s, &m, &[], 48000, false).unwrap();
    let harmonic = |hz: f64| {
        let mut re = 0.0;
        let mut im = 0.0;
        for (i, f) in wet.iter().enumerate() {
            let phase = std::f64::consts::TAU * hz * i as f64 / 48000.0;
            re += f[0] as f64 * phase.cos();
            im += f[0] as f64 * phase.sin();
        }
        (re * re + im * im).sqrt() / 48000.0
    };
    assert!(harmonic(300.0) > harmonic(100.0) * 0.05);
}
#[test]
fn shared_reverb_has_real_tail_and_predelay() {
    let mut a = sine(100.0, 0.0, 0.4);
    let mut v = (*a.samples).clone();
    v[0] = 0.5;
    a.samples = Arc::new(v);
    let (p, s) = setup(vec![("Impulse", "other", a)]);
    let mut m = p.mix.clone();
    m.tracks.get_mut(&p.tracks[0].id).unwrap().send = 1.0;
    m.reverb.predelay = 100.0;
    m.reverb.wet = 1.0;
    let out = dsp::render(&s, &m, &[], 48000, true).unwrap();
    assert!(energy(&out, 1, 4500) < 1e-20);
    assert!(energy(&out, 7000, 20000) > 1e-10);
    assert!(out.len() > 48000);
}
#[test]
fn kick_ducks_bass_pre_fader() {
    let mut kick = sine(50.0, 0.9, 1.0);
    let v = kick
        .samples
        .iter()
        .enumerate()
        .map(|(i, x)| if i < 4800 { *x } else { 0.0 })
        .collect();
    kick.samples = Arc::new(v);
    let (p, s) = setup(vec![
        ("Kick", "kick", kick),
        ("Bass", "bass", sine(80.0, 0.3, 1.0)),
    ]);
    let (k, b) = (&p.tracks[0].id, &p.tracks[1].id);
    let mut dry = p.mix.clone();
    dry.tracks.get_mut(k).unwrap().mute = true;
    let before = dsp::render(&s, &dry, &[], 48000, false).unwrap();
    let mut wet = dry.clone();
    let sc = &mut wet.tracks.get_mut(b).unwrap().sidechain;
    sc.source = Some(k.clone());
    sc.amount = 12.0;
    sc.threshold = -30.0;
    sc.attack = 1.0;
    sc.release = 70.0;
    let after = dsp::render(&s, &wet, &[], 48000, false).unwrap();
    assert!(energy(&after, 1500, 4000) < energy(&before, 1500, 4000) * 0.25);
    assert!(energy(&after, 36000, 47000) > energy(&before, 36000, 47000) * 0.98);
}
#[test]
fn stems_remain_sample_aligned_and_deterministic() {
    let mut a = sine(1.0, 0.0, 0.1);
    let mut v = (*a.samples).clone();
    v[100] = 0.2;
    a.samples = Arc::new(v);
    let (p, s) = setup(vec![("A", "other", a.clone()), ("B", "other", a)]);
    let a = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    let b = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.iter().position(|x| x[0].abs() > 0.01), Some(100));
    assert!(a[100][0] > 0.28 && a[100][0] < 0.29);
}
#[test]
fn invalid_plans_reject_atomically() {
    let (mut p, _) = setup(vec![("Vocal", "lead_vocal", sine(500.0, 0.1, 0.5))]);
    let original = p.mix.clone();
    for val in [999999.0, f64::NAN, f64::INFINITY] {
        let mut plan = MixPlan::new("bad");
        plan.actions = vec![
            plan::delta(&p.tracks[0].id, "gain", "gain", 1.0, "valid first action"),
            plan::action(&p.tracks[0].id, "gain", "gain", val, "bad"),
        ];
        assert!(plan::apply(&mut p, &plan).is_err());
        assert_eq!(p.mix, original);
    }
    for a in [
        plan::action("../../Windows/System32", "gain", "gain", 0.0, "bad"),
        plan::action(&p.tracks[0].id, "eq", "4.frequency", -20.0, "bad"),
        plan::action(&p.tracks[0].id, "vst", "load", 1.0, "bad"),
        plan::action(&p.tracks[0].id, "eq", "4.q", 0.0, "bad"),
        plan::action(&p.tracks[0].id, "gain", "invented", 0.0, "bad"),
    ] {
        let mut plan = MixPlan::new("bad");
        plan.actions = vec![a];
        assert!(plan::apply(&mut p, &plan).is_err());
        assert_eq!(p.mix, original);
    }
}
#[test]
fn requested_commands_create_valid_relational_plans() {
    let (p, _) = setup(vec![
        ("Lead Vocal", "lead_vocal", sine(500.0, 0.1, 0.5)),
        ("Bass", "bass", sine(80.0, 0.1, 0.5)),
        ("Guitars", "guitar", sine(2300.0, 0.1, 0.5)),
        ("Back L", "backing_vocal", sine(600.0, 0.1, 0.5)),
        ("Back R", "backing_vocal", sine(650.0, 0.1, 0.5)),
        ("Kick", "kick", sine(65.0, 0.1, 0.5)),
    ]);
    for cmd in [
        "traz o vocal mais pra frente",
        "baixo mais agressivo",
        "coloca mais reverb no vocal",
        "abre os backs",
        "traz o vocal mais pra frente e coloca um pouco mais de reverb",
        "menos compressão na voz",
        "tira um pouco da lama da guitarra",
        "o kick sumiu atrás do baixo",
        "deixa a mix mais quente",
        "aproxima o vocal sem simplesmente aumentar 3 dB",
        "reduz o reverb sem deixar a voz seca",
    ] {
        let plan = plan::command(&p, cmd).unwrap();
        assert!(!plan.actions.is_empty(), "{cmd}");
        plan::validate_plan(&p, &plan).unwrap();
    }
    assert!(plan::command(&p, "deixa o sax mais alto").is_err());
    assert!(plan::command(&p, "deixa o refrão maior").is_err());
}
#[test]
fn region_changes_affect_only_marked_audio() {
    let (mut p, s) = setup(vec![
        ("Back L", "backing_vocal", sine(400.0, 0.1, 2.0)),
        ("Back R", "backing_vocal", sine(450.0, 0.1, 2.0)),
    ]);
    p.sections.push(Section {
        id: id(),
        name: "Refrão".into(),
        start: 0.5,
        end: 1.5,
    });
    let plan = plan::command(&p, "quero mais contraste entre verso e refrão").unwrap();
    let dry = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    plan::apply(&mut p, &plan).unwrap();
    let out = dsp::render(&s, &p.mix, &p.automation, 48000, false).unwrap();
    assert_eq!(&out[..20000], &dry[..20000]);
    assert_ne!(&out[30000..50000], &dry[30000..50000]);
    assert_eq!(&out[76000..], &dry[76000..]);
}
#[test]
fn versions_restore_exact_audio() {
    let (mut p, s) = setup(vec![("Lead Vocal", "lead_vocal", sine(500.0, 0.2, 0.3))]);
    let before = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    let plan = plan::command(&p, "coloca mais reverb no vocal").unwrap();
    plan::apply(&mut p, &plan).unwrap();
    let after = dsp::render(&s, &p.mix, &[], 48000, false).unwrap();
    assert_ne!(before, after);
    assert!(plan::explain(&p).contains("reverb"));
    p.restore(0).unwrap();
    assert_eq!(before, dsp::render(&s, &p.mix, &[], 48000, false).unwrap());
    p.restore(1).unwrap();
    assert_eq!(after, dsp::render(&s, &p.mix, &[], 48000, false).unwrap());
}
#[test]
fn analysis_detects_known_tone_and_possible_overlap() {
    let a = sine(1000.0, 0.5, 1.0);
    let m = analysis::analyze(&a);
    assert!((m.peak_dbfs + 6.0206).abs() < 0.01);
    assert!((m.rms_dbfs + 9.0309).abs() < 0.01);
    assert!((m.spectral_centroid - 1000.0).abs() < 30.0);
    assert!((m.correlation - 1.0).abs() < 1e-6);
    let (p, _) = setup(vec![
        ("Vocal", "lead_vocal", sine(2300.0, 0.2, 1.0)),
        ("Guitar", "guitar", sine(2400.0, 0.2, 1.0)),
    ]);
    assert!(!analysis::masking(&p.tracks).is_empty());
}
#[test]
fn sinc_downsampling_rejects_aliasing() {
    let a = Audio { disk: None, samples: Arc::new(
            (0..96000)
                .map(|i| (std::f64::consts::TAU * 30000.0 * i as f64 / 96000.0).sin() as f32 * 0.5)
                .collect(),
        ),
        channels: 1,
        sr: 96000,
    };
    let b = audio::resample(&a, 48000);
    let power = b.samples[100..47000]
        .iter()
        .map(|s| (*s as f64).powi(2))
        .sum::<f64>()
        / 46900.0;
    assert!(10.0 * power.log10() < -45.0);
    assert_eq!(b.frames(), 48000);
}
#[test]
fn project_roundtrip_preserves_sources_and_exports_24bit() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Lead Vocal.wav");
    let frames: Vec<_> = (0..24000)
        .map(|i| {
            let x = (i as f64 / 48000.0 * std::f64::consts::TAU * 220.0).sin() as f32 * 0.1;
            [x, x]
        })
        .collect();
    audio::write_wav24(&src, &frames, 48000).unwrap();
    let hash = audio::hash(&src).unwrap();
    let (root, mut p) = project::create(dir.path(), "Roundtrip", 48000).unwrap();
    let mut sources = BTreeMap::new();
    project::import(&root, &mut p, &mut sources, &[src.clone()]).unwrap();
    let plan = plan::local_mix(&p, "NATURAL");
    plan::apply(&mut p, &plan).unwrap();
    project::save(&root, &p).unwrap();
    let (_, p2, s2) = project::open(&root).unwrap();
    assert_eq!(p.mix, p2.mix);
    assert_eq!(p.plans.len(), p2.plans.len());
    assert_eq!(hash, audio::hash(&src).unwrap());
    for sr in [44100, 48000] {
        let (path, peak) = project::export(&root, &p2, &s2, &format!("Mix-{sr}"), sr).unwrap();
        assert!(peak < 0.0);
        let read = hound::WavReader::open(path).unwrap();
        assert_eq!(read.spec().bits_per_sample, 24);
        assert_eq!(read.spec().sample_rate, sr);
        assert!(read.duration() > 1000);
    }
    let mut bad = p2.clone();
    bad.tracks[0].file = "../Windows/System32".into();
    project::atomic_json(&root.join("project.json"), &bad).unwrap();
    assert!(project::open(&root).is_err());
}
#[test]
fn empty_corrupt_codec_and_clip_fail_safely() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("empty.wav");
    std::fs::write(&f, []).unwrap();
    assert!(audio::decode(&f, 1_000_000).is_err());
    std::fs::write(&f, b"broken audio bytes").unwrap();
    assert!(audio::decode(&f, 1_000_000).is_err());
    assert!(audio::decode(&dir.path().join("no.mp4"), 1_000_000).is_err());
    let out = dir.path().join("clip.wav");
    assert!(audio::write_wav24(&out, &[[1.5, 0.0]], 48000).is_err());
}

#[test]
fn first_import_batch_warns_about_mismatched_durations() {
    let dir = tempfile::tempdir().unwrap();
    let short = dir.path().join("Short.wav");
    let long = dir.path().join("Long.wav");
    for (path, seconds) in [(&short, 1), (&long, 4)] {
        let frames: Vec<_> = (0..48000 * seconds)
            .map(|i| {
                let x = (i as f64 * 220.0 * std::f64::consts::TAU / 48000.0).sin() as f32 * 0.1;
                [x, x]
            })
            .collect();
        audio::write_wav24(path, &frames, 48000).unwrap();
    }
    let (root, mut p) = project::create(dir.path(), "Duration QA", 48000).unwrap();
    let mut sources = BTreeMap::new();
    let warnings = project::import(&root, &mut p, &mut sources, &[short, long]).unwrap();
    assert!(warnings.iter().any(|w| w.contains("duração diferente")));
    assert_eq!(p.tracks.len(), 2);
    assert_eq!(p.duration(), 4.0);
}
