use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{
    audio::Audio, full_auto as fa, loudness, master_export, project, spectrum, translation,
    Processing, Project,
};
#[path = "oracles/beta4_sections.rs"]
mod legacy;
fn audio(sr: u32, seconds: usize, extra: usize, channels: usize) -> Audio {
    let samples = (0..sr as usize * seconds + extra)
        .flat_map(|i| {
            let t = i as f64 / sr as f64;
            let part = (i / (sr as usize * 32)) % 6;
            let level = [0.008, 0.25, 0.03, 0.4, 0.06, 0.01][part];
            let hz = [120., 2400., 450., 6000., 80., 120.][part];
            let l = ((std::f64::consts::TAU * hz * t).sin() * level) as f32;
            let r = if channels == 1 {
                l
            } else {
                ((std::f64::consts::TAU * (hz + 31.) * t).sin() * level * 0.8) as f32
            };
            [l, r].into_iter().take(channels)
        })
        .collect();
    Audio { disk: None, samples: Arc::new(samples),
        channels,
        sr,
    }
}
fn setup(sr: u32, seconds: usize, extra: usize) -> (Project, BTreeMap<String, Audio>) {
    let mut p = Project::new("Full Auto stream", sr);
    p.mix.tracks.insert("track".into(), Processing::default());
    p.mix.tracks.get_mut("track").unwrap().send = 0.1;
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -3.;
    p.mix.mastering.limiter.enabled = true;
    (
        p,
        BTreeMap::from([("track".into(), audio(sr, seconds, extra, 2))]),
    )
}
fn value<T: serde::Serialize>(v: T) -> serde_json::Value {
    serde_json::to_value(v).unwrap()
}
#[test]
fn section_stream_matches_frozen_beta4_rules_including_partial_final_windows() {
    for sr in [8000, 44100, 48000] {
        for channels in [1, 2] {
            for (secs, extra) in [(0, 0), (19, 1), (20, 0), (96, 127)] {
                let a = audio(sr, secs, extra, channels);
                let mut meter = spectrum::SectionAnalyzer::new(sr, channels);
                for i in 0..a.frames() {
                    meter.push_frame(a.frame(i).map(|x| x as f32));
                }
                let expected = legacy::analyze(&a);
                if secs == 96 {
                    assert!(
                        !expected.is_empty(),
                        "fixture must have real section candidates"
                    );
                }
                assert_eq!(value(meter.finish()), value(expected));
            }
        }
    }
}
#[test]
fn full_auto_sections_use_real_dsp_with_effect_tail_and_same_candidates() {
    for sr in [44100, 48000] {
        let (p, a) = setup(sr, 48, 13);
        let before = value(&p);
        let render = master_export::render_mix(&p, &a, "master").unwrap();
        let expected = legacy::analyze(&Audio::from_stereo(render, sr));
        assert_eq!(
            value(fa::detect_sections(&p, &a, &mut || false).unwrap()),
            value(expected)
        );
        assert_eq!(value(p), before);
    }
}
#[test]
fn five_translation_metrics_are_bit_exact_against_full_render_monitors() {
    for sr in [44100, 48000] {
        let (p, a) = setup(sr, 4, 13);
        let render = master_export::render_mix(&p, &a, "master").unwrap();
        let checks = fa::measure_translation(&p, &a, &mut || false).unwrap();
        assert_eq!(checks.len(), 5);
        for check in checks {
            let mut monitor = translation::TranslationMonitor::new(&check.preset, sr).unwrap();
            let mut meter = loudness::LoudnessAnalyzer::new(sr, 2).unwrap();
            // Legacy implementation processed 4096-frame chunks after full render.
            for chunk in render.chunks(4096) {
                let pcm: Vec<_> = chunk.iter().flat_map(|f| monitor.process(*f)).collect();
                meter.push_interleaved(&pcm).unwrap();
            }
            assert_eq!(value(check.metrics), value(meter.finish().unwrap()));
        }
    }
}
#[test]
fn cancellation_mid_stream_returns_no_partial_sections_or_translation() {
    let (p, a) = setup(48000, 21, 0);
    let before = value(&p);
    let mut calls = 0;
    assert!(fa::detect_sections(&p, &a, &mut || {
        calls += 1;
        calls > 1
    })
    .is_err());
    assert_eq!(calls, 2);
    let mut calls = 0;
    assert!(fa::measure_translation(&p, &a, &mut || {
        calls += 1;
        calls > 1
    })
    .is_err());
    assert_eq!(calls, 2);
    assert_eq!(value(p), before);
}
#[test]
fn resume_after_section_memory_failure_reaches_review_near_budget_without_apply() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Bass.wav");
    let real = audio(48000, 21, 13, 2);
    let frames: Vec<_> = real.samples.chunks_exact(2).map(|f| [f[0], f[1]]).collect();
    master_export::write_wav(&input, &frames, 48000, "float32", false).unwrap();
    let source_hash = stempilot_core::audio::hash(&input).unwrap();
    let (root, mut p) = project::create(dir.path(), "Near budget resume", 48000).unwrap();
    let mut a = BTreeMap::new();
    project::import(&root, &mut p, &mut a, &[input.clone()]).unwrap();
    let original = fa::measure(&p, &a, &mut || false).unwrap();
    let mut f = fa::FullAutoSession::new("NATURAL").unwrap();
    for step in ["preparing", "separating", "analyzing"] {
        f.complete(step);
    }
    f.original = Some(original);
    f.expected_fingerprint = fa::fingerprint(&p).unwrap();
    f.phase = "detecting_sections".into();
    f.fail(
        "Sem margem de memória para Full Auto; reduza o projeto",
        false,
    );
    p.full_auto = Some(f);
    project::save(&root, &p).unwrap();
    let (_, mut p, mut a) = project::open(&root).unwrap();
    // Real signal with a large reserved capacity reproduces the old budget gate.
    let samples = Arc::make_mut(&mut a.values_mut().next().unwrap().samples);
    samples.reserve_exact(project::MEMORY_BUDGET / 4 - samples.len());
    assert!(fa::render_cancel(&p, &a, &mut || false)
        .unwrap_err()
        .contains("Sem margem"));
    let before_mix = value(&p.mix);
    let before_versions = value(&p.versions);
    let original = value(&p.full_auto.as_ref().unwrap().original);
    let mut stages = vec![];
    fa::run_remaining(
        &mut p,
        &a,
        &mut |p| {
            stages.push(p.full_auto.as_ref().unwrap().phase.clone());
            project::save(&root, p)
        },
        &mut || false,
    )
    .unwrap();
    let f = p.full_auto.as_ref().unwrap();
    assert_eq!(f.phase, "ready_for_review");
    fa::validate(f, 48000).unwrap();
    assert_eq!(f.completed, fa::STEPS);
    assert!(f.mix_plan.is_some() && f.master_plan.is_some());
    assert_eq!(f.translations.len(), 5);
    assert_eq!(value(&f.original), original);
    assert_eq!(f.errors.len(), 1);
    assert!(!stages
        .iter()
        .any(|s| ["preparing", "separating", "analyzing"].contains(&s.as_str())));
    assert_eq!(value(&p.mix), before_mix);
    assert_eq!(value(&p.versions), before_versions);
    assert!(root.join("exports").read_dir().unwrap().next().is_none());
    assert_eq!(stempilot_core::audio::hash(&input).unwrap(), source_hash);
    let (_, reopened, _) = project::open(&root).unwrap();
    assert_eq!(
        reopened.full_auto.as_ref().unwrap().phase,
        "ready_for_review"
    );
    assert_eq!(value(reopened.mix), before_mix);
}
