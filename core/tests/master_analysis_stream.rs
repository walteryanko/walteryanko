use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{
    analysis, audio::Audio, loudness, master_analysis, master_export, Processing, Project,
};
#[path = "oracles/beta3_analysis.rs"]
mod legacy;
fn audio(frames: usize, sr: u32, channels: usize) -> Audio {
    let samples = (0..frames)
        .flat_map(|i| {
            let t = i as f64 / sr as f64;
            let envelope = if i % (sr as usize) < sr as usize / 4 {
                0.4
            } else {
                0.1
            };
            let l = ((std::f64::consts::TAU * 117. * t).sin() * envelope) as f32;
            let r = ((std::f64::consts::TAU * 630. * t).sin() * envelope * 0.7) as f32;
            [l, r].into_iter().take(channels)
        })
        .collect();
    Audio { disk: None, samples: Arc::new(samples),
        channels,
        sr,
    }
}
fn metrics_close(a: &stempilot_core::Metrics, b: &stempilot_core::Metrics) {
    let a = serde_json::to_value(a).unwrap();
    let b = serde_json::to_value(b).unwrap();
    for (key, value) in a.as_object().unwrap() {
        if key == "bands" {
            for (x, y) in value
                .as_array()
                .unwrap()
                .iter()
                .zip(b[key].as_array().unwrap())
            {
                assert!(
                    (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-10,
                    "{key}"
                );
            }
        } else {
            assert!(
                (value.as_f64().unwrap() - b[key].as_f64().unwrap()).abs() < 1e-9,
                "{key}: {value} vs {}",
                b[key]
            );
        }
    }
}
#[test]
fn streaming_spectrum_matches_frozen_beta3_analyzer() {
    for channels in [1, 2] {
        for frames in [0, 1, 2047, 2048, 4097, 48000 * 3, 2048 * 601] {
            let a = audio(frames, 48000, channels);
            metrics_close(&analysis::analyze(&a), &legacy::analyze(&a));
        }
    }
}
#[test]
fn streamed_master_and_premaster_match_real_render_including_tail_and_lookahead() {
    for sr in [44100, 48000] {
        let a = audio(sr as usize * 4 + 13, sr, 2);
        let sources = BTreeMap::from([("source".into(), a)]);
        let mut p = Project::new("stream", sr);
        p.mix.tracks.insert("source".into(), Processing::default());
        p.tracks.push(stempilot_core::Track {
            id: "source".into(),
            name: "vocal fixture".into(),
            role: "lead_vocal".into(),
            file: "fixture.wav".into(),
            sha256: String::new(),
            duration: 4.0,
            sample_rate: sr,
            channels: 2,
            waveform: vec![],
            metrics: stempilot_core::Metrics::default(),
            color: 0,
        });
        p.mix.tracks.get_mut("source").unwrap().send = 0.1;
        p.mix.mastering.enabled = true;
        p.mix.mastering.input_trim.enabled = true;
        p.mix.mastering.input_trim.gain = -3.;
        p.mix.mastering.limiter.enabled = true;
        for mode in ["master", "pre_master", "instrumental"] {
            let pcm = master_export::render_mix(&p, &sources, mode).unwrap();
            let expected = loudness::analyze_stereo(&pcm, sr).unwrap();
            let (actual, spectral) =
                master_analysis::measure(&p, &sources, mode, &mut || false).unwrap();
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            metrics_close(&spectral, &legacy::analyze(&Audio::from_stereo(pcm, sr)));
        }
    }
}
#[test]
fn cancellation_and_invalid_mode_never_modify_project() {
    let sources = BTreeMap::from([("source".into(), audio(48000, 48000, 2))]);
    let mut p = Project::new("stream", 48000);
    p.mix.tracks.insert("source".into(), Processing::default());
    let before = serde_json::to_value(&p).unwrap();
    let mut blocks = 0;
    assert!(master_analysis::measure(&p, &sources, "master", &mut || {
        blocks += 1;
        blocks > 1
    })
    .is_err());
    assert_eq!(blocks, 2);
    assert!(master_analysis::measure(&p, &sources, "invented", &mut || false).is_err());
    assert_eq!(serde_json::to_value(p).unwrap(), before);
}
#[test]
fn analysis_does_not_charge_unused_pcm_capacity_as_a_second_render() {
    // Reproduces the old budget guard with a short valid signal and a large
    // reservation. No artificial lowering/removal of DSP is involved.
    let mut samples = Vec::with_capacity(3 * 1024 * 1024 * 1024 / 4);
    samples.extend(audio(48000, 48000, 2).samples.iter().copied());
    let a = Audio { disk: None, samples: Arc::new(samples),
        channels: 2,
        sr: 48000,
    };
    let sources = BTreeMap::from([("source".into(), a)]);
    let mut p = Project::new("near budget", 48000);
    p.mix.tracks.insert("source".into(), Processing::default());
    assert!(
        sources.values().map(Audio::bytes).sum::<usize>()
            + master_export::render_buffer_bytes(&sources, 48000)
            > stempilot_core::project::MEMORY_BUDGET
    );
    assert!(
        master_analysis::measure(&p, &sources, "master", &mut || false)
            .unwrap()
            .0
            .integrated_lufs
            .is_some()
    );
}
