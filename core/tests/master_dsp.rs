use std::f64::consts::PI;
use stempilot_core::{
    mastering::*,
    model::{amp, db},
};

const SR: u32 = 48000;
fn sine(hz: f64, amplitude: f64, frames: usize) -> Vec<[f32; 2]> {
    (0..frames)
        .map(|i| {
            let x = (amplitude * (2.0 * PI * hz * i as f64 / SR as f64).sin()) as f32;
            [x, x]
        })
        .collect()
}
fn process(state: &MasterState, input: &[[f32; 2]]) -> (Vec<[f32; 2]>, MasterMeters) {
    let mut p = MasterProcessor::new(state, SR).unwrap();
    let latency = p.latency_frames();
    let mut out: Vec<_> = input.iter().map(|f| p.process(*f)).collect();
    for _ in 0..latency {
        out.push(p.process([0.0; 2]));
    }
    (out.into_iter().skip(latency).collect(), p.meters())
}
fn rms(input: &[[f32; 2]]) -> f64 {
    (input
        .iter()
        .map(|f| (f[0] as f64).powi(2) + (f[1] as f64).powi(2))
        .sum::<f64>()
        / (input.len() * 2) as f64)
        .sqrt()
}
fn on() -> MasterState {
    MasterState {
        enabled: true,
        ..Default::default()
    }
}
fn actual_true_peak(input: &[[f32; 2]], sr: u32) -> f64 {
    let mut meter = ebur128::EbuR128::new(2, sr, ebur128::Mode::TRUE_PEAK).unwrap();
    let data: Vec<f32> = input.iter().flat_map(|f| *f).collect();
    meter.add_frames_f32(&data).unwrap();
    meter.add_frames_f32(&[0.0; 128]).unwrap();
    db(meter.true_peak(0).unwrap().max(meter.true_peak(1).unwrap()))
}

#[test]
fn legacy_default_and_all_modules_bypassed_are_bit_exact() {
    let input: Vec<_> = (0..10000)
        .map(|n| {
            [
                ((n * 7919 % 10001) as f32 - 5000.0) / 2345.0,
                ((n * 7919 % 9999) as f32 - 4000.0) / 7654.0,
            ]
        })
        .collect();
    for state in [MasterState::default(), on()] {
        assert_eq!(
            MasterProcessor::new(&state, SR).unwrap().latency_frames(),
            0
        );
        let (out, _) = process(&state, &input);
        assert_eq!(out, input);
    }
}
#[test]
fn input_trim_changes_real_samples_and_headroom() {
    let mut state = on();
    state.input_trim.enabled = true;
    state.input_trim.gain = -6.0;
    let (out, m) = process(&state, &[[0.8, -0.4]; 100]);
    assert!((out[0][0] as f64 - 0.8 * amp(-6.0)).abs() < 1e-6);
    assert!((m.input_headroom_db - (-db(0.8) + 6.0)).abs() < 1e-5);
}
#[test]
fn master_eq_changes_frequency_response() {
    let input = sine(1000.0, 0.1, 48000);
    let mut state = on();
    state.eq.enabled = true;
    state.eq.bands[5].enabled = true;
    state.eq.bands[5].gain = 6.0;
    let (out, _) = process(&state, &input);
    assert!((db(rms(&out[12000..]) / rms(&input[12000..])) - 6.0).abs() < 0.05);
    state.eq.enabled = false;
    assert_eq!(process(&state, &input).0, input);
}
#[test]
fn dynamic_eq_reacts_to_band_level_and_is_quiet_below_threshold() {
    let mut state = on();
    state.dynamic_eq.enabled = true;
    let band = &mut state.dynamic_eq.bands[0];
    band.enabled = true;
    band.frequency = 1000.0;
    band.threshold = -24.0;
    band.range = 6.0;
    band.attack = 2.0;
    band.release = 200.0;
    let high = sine(1000.0, 0.7, 48000);
    let low = sine(1000.0, 0.01, 48000);
    let (out, meters) = process(&state, &high);
    assert!(meters.dynamic_eq_reduction_db[0] > 4.0);
    assert!(db(rms(&out[12000..]) / rms(&high[12000..])) < -4.0);
    assert_eq!(process(&state, &low).0, low);
}
#[test]
fn dynamic_eq_does_not_duck_unrelated_low_band_broadband() {
    let mut state = on();
    state.dynamic_eq.enabled = true;
    let band = &mut state.dynamic_eq.bands[1];
    band.enabled = true;
    band.frequency = 6000.0;
    band.q = 4.0;
    band.threshold = -12.0;
    band.range = 9.0;
    let low = sine(80.0, 0.7, 48000);
    let (out, m) = process(&state, &low);
    assert!(m.dynamic_eq_reduction_db[1] < 0.001);
    assert_eq!(out, low);
}
#[test]
fn glue_compressor_applies_and_reports_gain_reduction() {
    let mut state = on();
    state.compressor.enabled = true;
    state.compressor.threshold = -24.0;
    state.compressor.ratio = 3.0;
    state.compressor.attack = 5.0;
    let input = sine(997.0, 0.7, 48000);
    let (out, m) = process(&state, &input);
    assert!(m.compressor_reduction_db > 8.0);
    assert!(db(rms(&out[12000..]) / rms(&input[12000..])) < -8.0);
    state.compressor.mix = 0.0;
    assert_eq!(process(&state, &input).0, input);
}
#[test]
fn width_changes_side_and_preserves_mid() {
    let input: Vec<_> = sine(700.0, 0.2, 48000)
        .into_iter()
        .map(|[x, _]| [x, -x])
        .collect();
    let mut state = on();
    state.imaging.enabled = true;
    assert_eq!(process(&state, &input).0, input);
    state.imaging.low_width = 2.0;
    state.imaging.mid_width = 2.0;
    state.imaging.high_width = 2.0;
    let (out, m) = process(&state, &input);
    assert!((rms(&out) / rms(&input) - 2.0).abs() < 1e-6);
    assert!(out.iter().all(|f| (f[0] + f[1]).abs() < 1e-7));
    assert!(m.correlation.unwrap() < -0.9999);
    let mono = sine(700.0, 0.2, 48000);
    assert_eq!(process(&state, &mono).0, mono);
}
#[test]
fn mono_low_end_attenuates_only_low_side_energy() {
    let mut state = on();
    state.imaging.enabled = true;
    state.imaging.mono_low_enabled = true;
    state.imaging.mono_low_hz = 200.0;
    let low: Vec<_> = sine(20.0, 0.2, 48000)
        .into_iter()
        .map(|[x, _]| [x, -x])
        .collect();
    let high: Vec<_> = sine(8000.0, 0.2, 48000)
        .into_iter()
        .map(|[x, _]| [x, -x])
        .collect();
    let low_out = process(&state, &low).0;
    let high_out = process(&state, &high).0;
    assert!(db(rms(&low_out[12000..]) / rms(&low[12000..])) < -35.0);
    assert!(db(rms(&high_out[12000..]) / rms(&high[12000..])) > -0.5);
    let mono = sine(20.0, 0.2, 48000);
    assert_eq!(process(&state, &mono).0, mono);
}
#[test]
fn saturation_changes_real_audio_and_zero_mix_is_null() {
    let input = sine(200.0, 0.7, 4800);
    let mut state = on();
    state.saturation.enabled = true;
    state.saturation.drive = 9.0;
    assert_eq!(process(&state, &input).0, input);
    state.saturation.mix = 0.5;
    assert!(rms(&process(&state, &input).0) < rms(&input) * 0.9);
}
#[test]
fn clipper_ceiling_and_report_are_actual_peak_reduction() {
    let mut state = on();
    state.clipper.enabled = true;
    state.clipper.threshold = -6.0;
    state.clipper.ceiling = -2.0;
    state.clipper.softness = 0.0;
    let (out, m) = process(&state, &[[1.2, -1.2]; 100]);
    assert!((out[99][0] as f64 - amp(-2.0)).abs() < 1e-6);
    assert!((m.clipper_reduction_db - (db(1.2) + 6.0)).abs() < 1e-6);
    state.clipper.softness = 0.75;
    let ramp: Vec<_> = (0..10000).map(|i| [i as f32 / 2000.0; 2]).collect();
    let out = process(&state, &ramp).0;
    assert!(out.windows(2).all(|w| w[1][0] >= w[0][0]));
    assert!(out.iter().all(|f| f[0] as f64 <= amp(-2.0) + 1e-6));
}
#[test]
fn limiter_uses_real_lookahead_and_preserves_length_after_compensation() {
    let mut state = on();
    state.limiter.enabled = true;
    let mut p = MasterProcessor::new(&state, SR).unwrap();
    let latency = p.latency_frames();
    assert_eq!(latency, 252);
    let mut out = vec![p.process([0.1, -0.1])];
    for _ in 0..latency {
        out.push(p.process([0.0; 2]));
    }
    assert!(out[..latency].iter().all(|f| *f == [0.0; 2]));
    assert_eq!(out[latency], [0.1, -0.1]);
    let input = vec![[0.1, -0.1]; 480];
    assert_eq!(process(&state, &input).0, input);
}
#[test]
fn limiter_controls_independently_measured_intersample_peaks() {
    let mut state = on();
    state.limiter.enabled = true;
    state.limiter.input_gain = 9.0;
    state.limiter.ceiling = -1.0;
    let input: Vec<_> = (0..96000)
        .map(|i| {
            let t = i as f64 / SR as f64;
            let x = (0.8 * (2.0 * PI * 997.0 * t).sin()
                + 0.6 * (2.0 * PI * 13001.0 * t + 0.4).sin()) as f32;
            [x, 0.6 * x]
        })
        .collect();
    let (out, m) = process(&state, &input);
    let tp = actual_true_peak(&out, SR);
    assert!(tp <= state.limiter.ceiling + 0.05, "measured {tp} dBTP");
    assert!(m.limiter_reduction_db > 6.0);
    assert!(out.iter().all(|f| (f[1] - f[0] * 0.6).abs() < 2e-7));
}
#[test]
fn limiter_handles_adversarial_impulses_steps_and_near_nyquist_at_both_rates() {
    for sr in [44100, 48000] {
        for kind in 0..4 {
            let mut state = on();
            state.limiter.enabled = true;
            state.limiter.ceiling = -1.0;
            state.limiter.lookahead = 1.0;
            state.limiter.release = 10.0;
            let mut rng = 0x6a09e667u32;
            let input: Vec<_> = (0..12000)
                .map(|i| {
                    rng ^= rng << 13;
                    rng ^= rng >> 17;
                    rng ^= rng << 5;
                    let x = match kind {
                        0 => {
                            if i % 127 == 0 {
                                4.0
                            } else {
                                0.0
                            }
                        }
                        1 => {
                            if (i / 337) % 2 == 0 {
                                2.0
                            } else {
                                -2.0
                            }
                        }
                        2 => (2.0 * (2.0 * PI * 0.2375 * i as f64 + PI / 4.0).sin()) as f32,
                        _ => ((rng as f64 / u32::MAX as f64 * 2.0 - 1.0) * 3.0) as f32,
                    };
                    [x, x]
                })
                .collect();
            let mut p = MasterProcessor::new(&state, sr).unwrap();
            let delay = p.latency_frames();
            let mut out: Vec<_> = input.iter().map(|f| p.process(*f)).collect();
            for _ in 0..delay {
                out.push(p.process([0.0; 2]));
            }
            let tp = actual_true_peak(&out[delay..], sr);
            assert!(
                tp <= state.limiter.ceiling + 0.1,
                "{sr} kind{kind}: {tp} dBTP"
            );
        }
    }
}
#[test]
fn positive_output_trim_cannot_follow_and_defeat_limiter() {
    let mut state = on();
    state.limiter.enabled = true;
    state.output.enabled = true;
    state.output.gain = 12.0;
    let out = process(&state, &sine(10000.0, 0.9, 48000)).0;
    assert!(actual_true_peak(&out, SR) < -0.95);
}
#[test]
fn reset_is_deterministic_and_clears_meter_history() {
    let mut state = on();
    state.limiter.enabled = true;
    state.compressor.enabled = true;
    state.eq.enabled = true;
    state.eq.bands[5].enabled = true;
    state.eq.bands[5].gain = 3.0;
    state.dynamic_eq.enabled = true;
    state.dynamic_eq.bands[1].enabled = true;
    state.dynamic_eq.bands[1].threshold = -30.0;
    state.imaging.enabled = true;
    state.imaging.mid_width = 1.2;
    state.imaging.mono_low_enabled = true;
    state.saturation.enabled = true;
    state.saturation.drive = 2.0;
    state.saturation.mix = 0.2;
    state.clipper.enabled = true;
    state.clipper.threshold = -3.0;
    let input = sine(997.0, 0.5, 5000);
    let mut p = MasterProcessor::new(&state, SR).unwrap();
    let first: Vec<_> = input.iter().map(|f| p.process(*f)).collect();
    p.reset();
    assert_eq!(p.meters().output_peak_dbfs, -120.0);
    assert_eq!(p.meters().correlation, None);
    let second: Vec<_> = input.iter().map(|f| p.process(*f)).collect();
    assert_eq!(first, second);
}
#[test]
fn nonfinite_audio_is_silenced_and_fault_is_explicit() {
    let mut p = MasterProcessor::new(&on(), SR).unwrap();
    assert_eq!(p.process([f32::NAN, 0.5]), [0.0; 2]);
    assert_eq!(p.process([0.5, f32::INFINITY]), [0.0; 2]);
    assert!(p.meters().fault);
    assert_eq!(p.process([0.2, 0.2]), [0.2, 0.2]);
}
#[test]
fn validator_rejects_nonfinite_unknown_and_unsafe_state() {
    let mut state = MasterState::default();
    state.input_trim.gain = f64::NAN;
    assert!(validate_state(&state, SR).is_err());
    state.input_trim.gain = f64::INFINITY;
    assert!(validate_state(&state, SR).is_err());
    state.input_trim.gain = 999999.0;
    assert!(validate_state(&state, SR).is_err());
    state.input_trim.gain = 0.0;
    state.dynamic_eq.bands[0].frequency = -20.0;
    assert!(validate_state(&state, SR).is_err());
    state = MasterState::default();
    state.eq.bands[0].kind = "arbitrary-code".into();
    assert!(validate_state(&state, SR).is_err());
    state = MasterState::default();
    state.eq.bands.pop();
    assert!(validate_state(&state, SR).is_err());
    state = MasterState::default();
    state.limiter.lookahead = 0.0;
    assert!(validate_state(&state, SR).is_err());
    let mut json = serde_json::to_value(MasterState::default()).unwrap();
    json["unknown_module"] = serde_json::json!(true);
    assert!(serde_json::from_value::<MasterState>(json).is_err());
}
#[test]
fn serialized_state_roundtrips_exactly() {
    let mut state = on();
    state.dynamic_eq.bands[1].range = 2.25;
    state.imaging.high_width = 1.125;
    state.limiter.enabled = true;
    let copy: MasterState = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(copy, state);
}
