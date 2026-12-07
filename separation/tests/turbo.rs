//! Actual pinned neural weights; never used as a substitute for human musical QA.
use std::{
    fs,
    path::{Path, PathBuf},
};
use stempilot_core::audio;
use stempilot_separation::{self as sep, kernel::KernelChoice, Mode, Options};
fn model() -> PathBuf {
    std::env::var_os("STEMPILOT_MODEL")
        .expect("STEMPILOT_MODEL required")
        .into()
}
fn fixture(root: &Path) -> PathBuf {
    let file = root.join("Ô, Color QA.wav");
    let mut w = hound::WavWriter::create(
        &file,
        hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..269010 {
        let t = i as f64 / 44100.;
        let x = 0.15 * (std::f64::consts::TAU * 55. * t).sin() * (-20. * (t % 0.5)).exp()
            + 0.1 * (std::f64::consts::TAU * 82.41 * t).sin();
        for sign in [-1., 1.] {
            w.write_sample((x + sign * 0.02 * (std::f64::consts::TAU * 370. * t).sin()) as f32)
                .unwrap();
        }
    }
    w.finalize().unwrap();
    file
}
fn output(root: &Path, name: &str) -> PathBuf {
    let p = root.join(name);
    fs::create_dir(&p).unwrap();
    p
}
fn hashes(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| audio::hash(p).unwrap()).collect()
}
#[test]
#[ignore = "Real HTDemucs: sequential/parallel determinism, crash artifacts, resume, corrupt segment, SIMD equivalence"]
fn neural_workers_resume_and_simd_are_real() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let input = fixture(root);
    let original = audio::hash(&input).unwrap();
    let serial = Options {
        workers: Some(1),
        mode: Mode::Hq,
        kernel: KernelChoice::Portable,
        resume: true,
        keep_segments: true,
    };
    let dir = output(root, "serial");
    let (a, r) = sep::separate_with_options(&input, &model(), &dir, &serial, |_| false).unwrap();
    assert_eq!(r.segment_count, 2);
    assert!(r.inference_ms > 0.);
    let expected = hashes(&a);
    // Simulate process death after publishing one WAV and leaving other writers partial.
    for p in a.iter().skip(1) {
        fs::rename(p, p.with_extension("wav.part")).unwrap();
    }
    let (recovered, r) =
        sep::separate_with_options(&input, &model(), &dir, &serial, |_| false).unwrap();
    assert_eq!(r.resumed_segments, 2);
    assert_eq!(r.inference_ms, 0.);
    assert!(r.pcm_cache_reused);
    assert_eq!(hashes(&recovered), expected);
    fs::write(dir.join(".engine-v2/segment-0.bin"), b"broken segment").unwrap();
    let (repaired, r) =
        sep::separate_with_options(&input, &model(), &dir, &serial, |_| false).unwrap();
    assert_eq!(r.resumed_segments, 1);
    assert!(r.inference_ms > 0.);
    assert_eq!(hashes(&repaired), expected);
    if sep::hardware::detect().recommended_worker_count >= 2 {
        let parallel = Options {
            workers: Some(2),
            ..serial.clone()
        };
        let (b, r) = sep::separate_with_options(
            &input,
            &model(),
            &output(root, "parallel"),
            &parallel,
            |_| false,
        )
        .unwrap();
        assert_eq!(r.worker_count, 2);
        assert_eq!(
            hashes(&b),
            expected,
            "Ordered merge must not depend on scheduling"
        );
    }
    if sep::hardware::cpu_features().avx2 && sep::hardware::cpu_features().fma {
        let simd = Options {
            kernel: KernelChoice::Avx2,
            ..serial.clone()
        };
        let (b, _) =
            sep::separate_with_options(&input, &model(), &output(root, "simd"), &simd, |_| false)
                .unwrap();
        for (old, new) in repaired.iter().zip(b) {
            let old = audio::decode(old, 8_000_000).unwrap();
            let new = audio::decode(&new, 8_000_000).unwrap();
            assert_eq!(old.frames(), new.frames());
            let max = old
                .samples
                .iter()
                .zip(new.samples.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            let error: f64 = old
                .samples
                .iter()
                .zip(new.samples.iter())
                .map(|(a, b)| (*a as f64 - *b as f64).powi(2))
                .sum();
            let energy: f64 = old.samples.iter().map(|v| (*v as f64).powi(2)).sum();
            println!(
                "SIMD max_sample_delta={max:e} relative_error_db={}",
                10. * (error / energy.max(1e-20)).max(1e-30).log10()
            );
            assert!(max < 0.001, "SIMD changed neural output too far: {max}");
            assert!(error / energy.max(1e-20) < 1e-5);
        }
    }
    assert_eq!(audio::hash(&input).unwrap(), original);
}
#[test]
#[ignore = "Real HTDemucs: cancellation inside inference and resumable identity mismatch rejection"]
fn cancellation_and_identity_are_safe() {
    let t = tempfile::tempdir().unwrap();
    let input = fixture(t.path());
    let original = audio::hash(&input).unwrap();
    let dir = output(t.path(), "out");
    let options = Options {
        workers: Some(1),
        resume: true,
        keep_segments: true,
        ..Default::default()
    };
    let result = sep::separate_with_options(&input, &model(), &dir, &options, |e| {
        e.phase == "separating" && e.fraction.is_some_and(|p| p > 0.12)
    });
    assert!(result.unwrap_err().contains("cancelada"));
    assert!(!dir.join("Drums.wav").exists());
    assert!(!dir.join("Drums.wav.part").exists());
    assert!(dir.join(".engine-v2/session.json").is_file());
    let fast = Options {
        mode: Mode::Fast,
        ..options.clone()
    };
    assert!(
        sep::separate_with_options(&input, &model(), &dir, &fast, |_| false)
            .unwrap_err()
            .contains("mudou")
    );
    assert_eq!(audio::hash(&input).unwrap(), original);
}
