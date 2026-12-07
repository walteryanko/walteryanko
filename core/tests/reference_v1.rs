use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{amp, analysis, audio::Audio, db, dsp, Mix, Processing};

fn audio(channels: usize) -> Audio {
    let samples = (0..24_000)
        .flat_map(|i| {
            let signal = (std::f64::consts::TAU * 700.0 * i as f64 / 48_000.0).sin() as f32 * 0.2;
            if channels == 1 {
                vec![signal]
            } else {
                vec![signal, -signal * 0.8]
            }
        })
        .collect();
    Audio { disk: None, samples: Arc::new(samples),
        channels,
        sr: 48_000,
    }
}

fn reference(source: Audio) -> (BTreeMap<String, Audio>, Mix) {
    let mut mix = Mix::default();
    mix.master = 0.0;
    mix.tracks
        .insert("original-master".into(), Processing::default());
    mix.routing
        .insert("original-master".into(), "music_bus".into());
    (BTreeMap::from([("original-master".into(), source)]), mix)
}

#[test]
fn mono_reference_loudness_matches_current_when_measured_through_actual_renderer() {
    let source = audio(1);
    let raw_rms = analysis::analyze(&source).rms_dbfs;
    let (sources, mix) = reference(source);
    let (peak, rendered_rms) = dsp::measure(&sources, &mix, &[], 48_000, None).unwrap();
    // The application's equal-power mono panner reduces each center channel by
    // sqrt(1/2). Measuring the file alone misses this audible 3.01 dB difference.
    assert!((raw_rms - rendered_rms - 3.010_299_96).abs() < 0.001);
    let desired_rms = -28.0;
    let normalization = amp((desired_rms - rendered_rms).clamp(-24.0, 9.0)).min(amp(-0.5 - peak));
    let rendered = dsp::render(&sources, &mix, &[], 48_000, false).unwrap();
    let energy = rendered
        .iter()
        .flat_map(|frame| frame.iter())
        .map(|sample| (*sample as f64 * normalization).powi(2))
        .sum::<f64>();
    let actual_rms = db((energy / (rendered.len() * 2) as f64).sqrt());
    assert!((actual_rms - desired_rms).abs() < 0.001);
}

#[test]
fn stereo_reference_renderer_preserves_original_pcm_at_unity() {
    let source = audio(2);
    let original = source.clone();
    let (sources, mix) = reference(source);
    let rendered = dsp::render(&sources, &mix, &[], 48_000, false).unwrap();
    for (i, frame) in rendered.iter().enumerate() {
        let raw = original.frame(i);
        assert_eq!(frame[0], raw[0] as f32);
        assert_eq!(frame[1], raw[1] as f32);
    }
    let (_, rms) = dsp::measure(&sources, &mix, &[], 48_000, None).unwrap();
    assert!((analysis::analyze(&original).rms_dbfs - rms).abs() < 0.000_01);
}

#[test]
fn reference_compensation_retains_peak_safety_when_loudness_match_cannot_fit() {
    let mut samples = vec![0.005; 24_000 * 2];
    samples[5_000] = 0.99;
    samples[5_001] = -0.99;
    let (sources, mix) = reference(Audio { disk: None, samples: Arc::new(samples),
        channels: 2,
        sr: 48_000,
    });
    let (peak, rms) = dsp::measure(&sources, &mix, &[], 48_000, None).unwrap();
    let desired_rms = -14.0;
    let normalization = amp((desired_rms - rms).clamp(-24.0, 9.0)).min(amp(-0.5 - peak));
    let rendered = dsp::render(&sources, &mix, &[], 48_000, false).unwrap();
    let actual_peak = rendered
        .iter()
        .flat_map(|frame| frame.iter())
        .map(|sample| (*sample as f64 * normalization).abs())
        .fold(0.0_f64, f64::max);
    assert!((db(actual_peak) + 0.5).abs() < 0.001);
    assert!(
        rms + db(normalization) < desired_rms - 6.0,
        "Peak protection must take priority when reference dynamics prevent an RMS match"
    );
}
