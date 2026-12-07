use std::{collections::BTreeMap, fs, sync::Arc};
use stempilot_core::{
    audio::{self, Audio},
    loudness,
    master_export::{self, ExportOptions},
    project, Action, Metrics, Processing, Project, Track,
};
#[path = "oracles/beta5_wav.rs"]
mod beta5;

fn fixture(sr: u32, frames: usize) -> (Project, BTreeMap<String, Audio>) {
    let mut p = Project::new("Export próprio sintético", sr);
    p.mix.master = -6.;
    let mut sources = BTreeMap::new();
    for (i, (id, role)) in [("vocal", "lead_vocal"), ("bass", "bass")]
        .into_iter()
        .enumerate()
    {
        let samples = (0..frames)
            .flat_map(|n| {
                let t = n as f64 / sr as f64;
                let freq = if i == 0 { 631. } else { 71. };
                let value = (std::f64::consts::TAU * freq * t).sin() as f32 * 0.15;
                if n == frames - 1 {
                    [0.27, -0.17]
                } else {
                    [value, value * if i == 0 { 0.4 } else { -0.7 }]
                }
            })
            .collect();
        sources.insert(
            id.into(),
            Audio { disk: None, samples: Arc::new(samples),
                channels: 2,
                sr,
            },
        );
        let mut processing = Processing::default();
        if i == 0 {
            processing.send = 0.13;
        }
        p.mix.tracks.insert(id.into(), processing);
        p.tracks.push(Track {
            id: id.into(),
            name: id.into(),
            role: role.into(),
            file: format!("{id}.wav"),
            sha256: String::new(),
            duration: frames as f64 / sr as f64,
            sample_rate: sr,
            channels: 2,
            waveform: vec![],
            metrics: Metrics::default(),
            color: i,
        });
    }
    p.mix.reverb.decay = 0.2;
    p.mix.reverb.predelay = 10.;
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -3.;
    p.mix.mastering.eq.enabled = true;
    p.mix.mastering.limiter.enabled = true;
    p.automation.push(Action {
        track_id: "vocal".into(),
        processor: "gain".into(),
        parameter: "gain".into(),
        operation: "delta".into(),
        value: 1.0,
        reason: "QA".into(),
        start: Some(0.05),
        end: Some(0.15),
        source_track: None,
    });
    (p, sources)
}
fn options(rate: u32, format: &str, mode: &str, dither: bool) -> ExportOptions {
    ExportOptions {
        name: "Ô Érica · teste próprio".into(),
        sample_rate: rate,
        format: format.into(),
        dither,
        mode: mode.into(),
    }
}

#[test]
fn wav_bytes_match_beta5_oracle_for_formats_rates_modes_tail_and_automation() {
    let dir = tempfile::tempdir().unwrap();
    for sr in [44100, 48000] {
        let (p, sources) = fixture(sr, sr as usize / 5 + 33);
        let original = serde_json::to_value(&p).unwrap();
        for target in [44100, 48000] {
            for mode in ["master", "pre_master", "instrumental"] {
                let rendered = master_export::render_mix(&p, &sources, mode).unwrap();
                let expected = if target == sr {
                    Audio::from_stereo(rendered, sr)
                } else {
                    audio::resample(&Audio::from_stereo(rendered, sr), target)
                };
                let frames: Vec<_> = expected
                    .samples
                    .chunks_exact(2)
                    .map(|v| [v[0], v[1]])
                    .collect();
                for format in ["pcm16", "pcm24", "float32"] {
                    let dither = format != "float32";
                    let oracle = dir.path().join("oracle.wav");
                    beta5::write_wav(&oracle, &frames, target, format, dither).unwrap();
                    let (wav, report, r) = master_export::export(
                        dir.path(),
                        &p,
                        &sources,
                        &options(target, format, mode, dither),
                    )
                    .unwrap();
                    assert_eq!(
                        fs::read(&wav).unwrap(),
                        fs::read(&oracle).unwrap(),
                        "{sr}->{target} {mode} {format}"
                    );
                    assert_eq!(r.metrics.frames, expected.frames() as u64);
                    assert_eq!(r.file_sha256, audio::hash(&wav).unwrap());
                    let decoded = audio::decode(&wav, expected.frames() * 8 + 1024).unwrap();
                    assert_eq!(
                        serde_json::to_value(&r.metrics).unwrap(),
                        serde_json::to_value(loudness::analyze(&decoded).unwrap()).unwrap(),
                        "written measurements {format}"
                    );
                    assert!(report.exists());
                }
            }
        }
        assert_eq!(serde_json::to_value(p).unwrap(), original);
    }
}

#[test]
fn short_endpoints_and_partial_blocks_keep_every_sample_with_resampling() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1, 31, 32, 63, 64, 2047, 2048, 2049, 4097] {
        for (sr, target) in [(44100, 48000), (48000, 44100)] {
            let (mut p, a) = fixture(sr, frames);
            p.mix.tracks.values_mut().for_each(|t| t.send = 0.);
            p.mix.mastering.enabled = false;
            let expected = audio::resample(
                &Audio::from_stereo(master_export::render_mix(&p, &a, "master").unwrap(), sr),
                target,
            );
            let (path, _, report) = master_export::export(
                dir.path(),
                &p,
                &a,
                &options(target, "float32", "master", false),
            )
            .unwrap();
            assert_eq!(
                *audio::decode(&path, expected.frames() * 8 + 1024)
                    .unwrap()
                    .samples,
                *expected.samples
            );
            assert_eq!(report.metrics.frames, expected.frames() as u64);
        }
    }
}

#[test]
fn old_full_buffer_guard_is_reproduced_but_streaming_export_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let (p, mut a) = fixture(48000, 48000);
    let used: usize = a.values().map(Audio::bytes).sum();
    let extra =
        (project::MEMORY_BUDGET - master_export::streaming_working_buffer_bytes() - used) / 4;
    let v = a.values_mut().next().unwrap();
    let mut reserved = Vec::with_capacity(v.samples.len() + extra);
    reserved.extend_from_slice(&v.samples);
    v.samples = Arc::new(reserved);
    let used: usize = a.values().map(Audio::bytes).sum();
    assert!(
        used + master_export::working_buffer_bytes(&a, 48000, 48000) + 256 * 1024 * 1024
            > project::MEMORY_BUDGET
    );
    let before = serde_json::to_value(&p).unwrap();
    let (wav, _, r) =
        master_export::export(dir.path(), &p, &a, &options(44100, "pcm24", "master", true))
            .unwrap();
    assert!(wav.exists());
    assert!(r.metrics.integrated_lufs.is_some());
    assert_eq!(serde_json::to_value(p).unwrap(), before);
}

#[test]
fn clipping_in_later_block_removes_all_partial_outputs_and_preserves_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut a) = fixture(48000, 10000);
    p.mix.master = 0.;
    p.mix.mastering.enabled = false;
    p.mix.tracks.values_mut().for_each(|t| {
        t.send = 0.;
        t.gain = 0.;
    });
    Arc::make_mut(&mut a.get_mut("vocal").unwrap().samples)[19998] = 0.9;
    let before = serde_json::to_value(&p).unwrap();
    assert!(
        master_export::export(dir.path(), &p, &a, &options(48000, "pcm24", "master", true))
            .unwrap_err()
            .contains("Clipping")
    );
    assert_eq!(fs::read_dir(dir.path().join("exports")).unwrap().count(), 0);
    assert_eq!(serde_json::to_value(p).unwrap(), before);
}

#[test]
fn invalid_options_never_publish_a_wav_or_a_report() {
    let dir = tempfile::tempdir().unwrap();
    let (p, a) = fixture(48000, 200);
    for o in [
        options(48000, "float32", "master", true),
        options(48000, "invented", "master", false),
        options(48000, "pcm24", "invented", false),
        options(96000, "pcm24", "master", true),
    ] {
        assert!(master_export::export(dir.path(), &p, &a, &o).is_err());
    }
    assert!(!dir.path().join("exports").exists());
}

#[test]
fn no_dither_and_silence_follow_the_original_quantization_contract() {
    let dir = tempfile::tempdir().unwrap();
    let (p, mut a) = fixture(48000, 4097);
    for v in a.values_mut() {
        Arc::make_mut(&mut v.samples).fill(0.);
    }
    let expected = master_export::render_mix(&p, &a, "master").unwrap();
    for format in ["pcm16", "pcm24", "float32"] {
        let oracle = dir.path().join("oracle.wav");
        beta5::write_wav(&oracle, &expected, 48000, format, false).unwrap();
        let (wav, _, report) =
            master_export::export(dir.path(), &p, &a, &options(48000, format, "master", false))
                .unwrap();
        assert_eq!(audio::hash(&wav).unwrap(), audio::hash(&oracle).unwrap());
        assert_eq!(report.metrics.integrated_lufs, None);
    }
}

#[test]
fn cancellation_after_samples_are_written_preserves_completed_exports() {
    use std::cell::Cell;
    let dir = tempfile::tempdir().unwrap();
    let (p, a) = fixture(48000, 12000);
    let before = serde_json::to_value(&p).unwrap();
    let (completed, report, receipt) = master_export::export(
        dir.path(), &p, &a, &options(48000, "pcm24", "master", false),
    ).unwrap();
    let original_wav = fs::read(&completed).unwrap();
    let original_report = fs::read(&report).unwrap();
    let mut names: Vec<_> = fs::read_dir(dir.path().join("exports")).unwrap()
        .map(|e| e.unwrap().file_name()).collect();
    names.sort();
    for stage in ["render", "verification"] {
        for rate in [44100, 48000] {
            let cancelled = Cell::new(false);
            let error = master_export::export_controlled(
                dir.path(), &p, &a, &options(rate, "pcm24", "master", false),
                &mut || cancelled.get(),
                &mut |done, _, phase| {
                    if phase == stage && done >= 2048 { cancelled.set(true); }
                },
            ).unwrap_err();
            assert!(cancelled.get(), "Did not reach {stage} at {rate}");
            assert!(error.to_lowercase().contains("cancelad"), "{error}");
            let mut after: Vec<_> = fs::read_dir(dir.path().join("exports")).unwrap()
                .map(|e| e.unwrap().file_name()).collect();
            after.sort();
            assert_eq!(after, names, "Unpublished files after {stage} at {rate}");
            assert_eq!(fs::read(&completed).unwrap(), original_wav);
            assert_eq!(fs::read(&report).unwrap(), original_report);
            assert_eq!(audio::hash(&completed).unwrap(), receipt.file_sha256);
            assert_eq!(serde_json::to_value(&p).unwrap(), before);
        }
    }
}
