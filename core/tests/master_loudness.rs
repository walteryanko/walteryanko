use stempilot_core::loudness::{analyze_interleaved, analyze_stereo, LoudnessAnalyzer};
fn sine(sr: u32, seconds: f64, peak_db: f64, frequency: f64, phase: f64) -> Vec<f32> {
    let amp = 10f64.powf(peak_db / 20.0);
    (0..(seconds * sr as f64) as usize)
        .flat_map(|i| {
            let s = (amp
                * (2.0 * std::f64::consts::PI * frequency * i as f64 / sr as f64 + phase).sin())
                as f32;
            [s, s]
        })
        .collect()
}
fn near(a: Option<f64>, b: f64, tol: f64) {
    let a = a.expect("expected finite measurement");
    assert!((a - b).abs() <= tol, "{a} != {b} (tol {tol})");
}
#[test]
fn ebu_3341_stereo_1khz_alignment_at_44100_and_48000() {
    // EBU Tech3341 §2.9: 1kHz in-phase stereo, -18dBFS peak => -18LUFS.
    for sr in [44100, 48000] {
        let m = analyze_interleaved(&sine(sr, 4.0, -18.0, 1000.0, 0.0), 2, sr).unwrap();
        near(m.integrated_lufs, -18.0, 0.1);
        near(m.momentary_lufs, -18.0, 0.1);
        near(m.short_term_lufs, -18.0, 0.1);
        near(m.sample_peak_dbfs, -18.0, 0.002);
        near(m.crest_factor_db, 3.0103, 0.002);
        near(m.lra_lu, 0.0, 0.1);
        assert!(!m.lra_is_stable);
    }
}
#[test]
fn mono_is_not_implicitly_duplicated_for_loudness() {
    let stereo = sine(48000, 4.0, -18.0, 1000.0, 0.0);
    let mono: Vec<_> = stereo.chunks_exact(2).map(|v| v[0]).collect();
    let m = analyze_interleaved(&mono, 1, 48000).unwrap();
    near(m.integrated_lufs, -21.0103, 0.1);
    near(m.correlation, 1.0, 1e-8);
    near(m.stereo_width_ratio, 0.0, 1e-8);
}
#[test]
fn silence_has_null_metrics_not_fake_lufs_or_infinity() {
    let m = analyze_interleaved(&vec![0.0; 48000 * 8], 2, 48000).unwrap();
    assert!(
        m.integrated_lufs.is_none() && m.momentary_lufs.is_none() && m.short_term_lufs.is_none()
    );
    assert!(m.lra_lu.is_none() && m.true_peak_dbtp.is_none() && m.sample_peak_dbfs.is_none());
    assert!(m.rms_dbfs.is_none() && m.correlation.is_none() && !m.lra_is_stable);
    let json = serde_json::to_string(&m).unwrap();
    assert!(json.contains("\"integrated_lufs\":null"));
    assert!(!json.contains("NaN") && !json.contains("Infinity"));
}
#[test]
fn windows_are_unavailable_until_sufficient_audio_and_finish_does_not_pad_loudness() {
    let mut meter = LoudnessAnalyzer::new(48000, 2).unwrap();
    meter
        .push_interleaved(&sine(48000, 0.399, -18.0, 1000.0, 0.0))
        .unwrap();
    let snapshot = meter.snapshot();
    let m = meter.finish().unwrap();
    assert!(
        m.integrated_lufs.is_none() && m.momentary_lufs.is_none() && m.short_term_lufs.is_none()
    );
    assert_eq!(snapshot.frames, m.frames);
    assert_eq!(snapshot.duration_seconds, m.duration_seconds);
    let m = analyze_interleaved(&sine(48000, 0.4, -18.0, 1000.0, 0.0), 2, 48000).unwrap();
    assert!(
        m.integrated_lufs.is_some() && m.momentary_lufs.is_some() && m.short_term_lufs.is_none()
    );
}
#[test]
fn malformed_chunks_are_rejected_atomically() {
    for (sr, ch) in [(0, 2), (48000, 0), (48000, 3), (384000, 2)] {
        assert!(LoudnessAnalyzer::new(sr, ch).is_err());
    }
    let mut m = LoudnessAnalyzer::new(48000, 2).unwrap();
    m.push_interleaved(&[0.5, 0.5]).unwrap();
    let before = m.snapshot();
    for bad in [
        vec![0.1],
        vec![f32::NAN, 0.0],
        vec![0.0, f32::INFINITY],
        vec![f32::MAX, 0.0],
    ] {
        assert!(m.push_interleaved(&bad).is_err());
        assert_eq!(before, m.snapshot());
    }
}
#[test]
fn intersample_peak_is_measured_above_sample_peak() {
    // Fs/4 at pi/4 gives +/-0.707 samples although the reconstructed sinusoid peaks at1.
    let m = analyze_interleaved(
        &sine(48000, 1.0, -1.0, 12000.0, std::f64::consts::FRAC_PI_4),
        2,
        48000,
    )
    .unwrap();
    near(m.sample_peak_dbfs, -4.0103, 0.001);
    assert!(m.true_peak_dbtp.unwrap() > m.sample_peak_dbfs.unwrap() + 2.8);
    // FIR transitions may ring at boundaries; must not under-read the periodic peak.
    assert!(m.true_peak_dbtp.unwrap() >= -1.2 && m.true_peak_dbtp.unwrap() < 1.0);
    assert_eq!(m.true_peak_oversample_factor, 4);
}
#[test]
fn true_peak_flushes_the_final_fir_tail_without_changing_duration() {
    let mut samples = vec![0.0; 64 * 2];
    let n = samples.len();
    samples[n - 4..].copy_from_slice(&[0.9, 0.9, 0.9, 0.9]);
    let m = analyze_interleaved(&samples, 2, 48000).unwrap();
    let mut padded = samples.clone();
    padded.extend([0.0; 128]);
    let comparison = analyze_interleaved(&padded, 2, 48000).unwrap();
    assert_eq!(m.frames, 64);
    near(m.true_peak_dbtp, comparison.true_peak_dbtp.unwrap(), 1e-10);
    assert!(m.true_peak_dbtp > m.sample_peak_dbfs);
}
#[test]
fn relative_gate_excludes_very_quiet_section() {
    let mut audio = sine(48000, 8.0, -18.0, 1000.0, 0.0);
    audio.extend(sine(48000, 8.0, -48.0, 1000.0, 0.0));
    let m = analyze_interleaved(&audio, 2, 48000).unwrap();
    near(m.integrated_lufs, -18.0, 0.2);
    assert!(m.rms_dbfs.unwrap() < -23.8);
}
#[test]
fn absolute_gate_excludes_sub_minus70_lufs_tone() {
    let m = analyze_interleaved(&sine(48000, 4.0, -90.0, 1000.0, 0.0), 2, 48000).unwrap();
    assert!(m.integrated_lufs.is_none());
    near(m.momentary_lufs, -90.0, 0.1); // M is deliberately ungated.
    assert!(m.sample_peak_dbfs.is_some());
}
#[test]
fn gain_change_maps_one_to_one_to_lufs() {
    let a = analyze_interleaved(&sine(48000, 4.0, -24.0, 1000.0, 0.0), 2, 48000).unwrap();
    let b = analyze_interleaved(&sine(48000, 4.0, -18.0, 1000.0, 0.0), 2, 48000).unwrap();
    near(
        Some(b.integrated_lufs.unwrap() - a.integrated_lufs.unwrap()),
        6.0,
        0.001,
    );
}
#[test]
fn lra_measures_known_ten_lu_programme_and_marks_long_measurement_stable() {
    let mut meter = LoudnessAnalyzer::new(48000, 2).unwrap();
    let quiet = sine(48000, 1.0, -28.0, 1000.0, 0.0);
    let loud = sine(48000, 1.0, -18.0, 1000.0, 0.0);
    for _ in 0..30 {
        meter.push_interleaved(&quiet).unwrap();
    }
    for _ in 0..30 {
        meter.push_interleaved(&loud).unwrap();
    }
    let m = meter.finish().unwrap();
    near(m.lra_lu, 10.0, 0.2);
    assert!(m.lra_is_stable);
}
#[test]
fn chunk_boundaries_do_not_change_measurements() {
    let data = sine(44100, 3.7, -12.0, 7301.0, 0.2);
    let expected = analyze_interleaved(&data, 2, 44100).unwrap();
    for frames in [17, 127, 2048, 8192] {
        let mut meter = LoudnessAnalyzer::new(44100, 2).unwrap();
        for chunk in data.chunks(frames * 2) {
            meter.push_interleaved(chunk).unwrap();
        }
        let actual = meter.finish().unwrap();
        assert_eq!(expected, actual);
    }
}
#[test]
fn antiphase_changes_correlation_not_loudness() {
    let mut data = sine(48000, 4.0, -18.0, 1000.0, 0.0);
    for frame in data.chunks_exact_mut(2) {
        frame[1] = -frame[0];
    }
    let m = analyze_interleaved(&data, 2, 48000).unwrap();
    near(m.integrated_lufs, -18.0, 0.1);
    near(m.correlation, -1.0, 1e-8);
    near(m.stereo_width_ratio, 1.0, 1e-8);
}
#[test]
fn stereo_adapter_and_overload_count_use_actual_samples() {
    let data = [[1.1f32, -1.1], [0.5, 1.0], [0.0, 0.0]];
    let m = analyze_stereo(&data, 48000).unwrap();
    assert_eq!(m.clipped_samples, 2);
    assert_eq!(m.frames, 3);
    assert!(m.sample_peak_dbfs.unwrap() > 0.0);
}
#[test]
fn oversampling_factor_is_honest_at_high_rates() {
    for (sr, factor) in [(44100, 4), (48000, 4), (96000, 2), (176400, 2), (192000, 1)] {
        let m = analyze_interleaved(&[0.0, 0.0], 2, sr).unwrap();
        assert_eq!(m.true_peak_oversample_factor, factor);
    }
}
