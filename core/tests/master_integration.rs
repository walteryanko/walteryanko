use std::{collections::BTreeMap, fs, sync::Arc};
use stempilot_core::{
    audio::{self, Audio},
    dsp,
    master_export::{self, ExportOptions},
    master_plan,
    mastering::MasterState,
    project, Processing, Project,
};
fn source() -> BTreeMap<String, Audio> {
    let samples = (0..48000)
        .flat_map(|i| {
            let v = (i as f64 * 2.0 * std::f64::consts::PI * 440.0 / 48000.0).sin() as f32 * 0.1;
            [v, v * 0.8]
        })
        .collect();
    BTreeMap::from([(
        "source".into(),
        Audio { disk: None, samples: Arc::new(samples),
            channels: 2,
            sr: 48000,
        },
    )])
}
fn project() -> Project {
    let mut p = Project::new("Integration", 48000);
    p.mix.master = 0.0;
    p.mix.tracks.insert("source".into(), Processing::default());
    p
}
#[test]
fn bypass_master_is_bit_identical_and_translation_does_not_export() {
    let audios = source();
    let p = project();
    let before = dsp::render(&audios, &p.mix, &[], 48000, false).unwrap();
    let mut q = p.clone();
    q.mix.mastering.enabled = true;
    let after = dsp::render(&audios, &q.mix, &[], 48000, false).unwrap();
    assert_eq!(before, after);
    let mut player = dsp::Renderer::new(&audios, &q.mix, &[], 48000).unwrap();
    player.set_translation("phone").unwrap();
    let monitor: Vec<_> = (0..48000).map(|_| player.next_frame()).collect();
    assert_ne!(monitor, after);
    assert_eq!(
        before,
        master_export::render_mix(&p, &audios, "master").unwrap()
    );
}
#[test]
fn lookahead_keeps_first_and_last_transient_aligned() {
    let mut samples = vec![0.0f32; 2000];
    samples[20] = 0.1;
    samples[21] = 0.1;
    samples[1998] = 0.2;
    samples[1999] = 0.2;
    let audios = BTreeMap::from([(
        "source".into(),
        Audio { disk: None, samples: Arc::new(samples),
            channels: 2,
            sr: 48000,
        },
    )]);
    let mut p = project();
    p.mix.mastering.enabled = true;
    p.mix.mastering.limiter.enabled = true;
    let out = dsp::render(&audios, &p.mix, &[], 48000, false).unwrap();
    assert_eq!(out.len(), 1000);
    assert_eq!(out[10], [0.1, 0.1]);
    assert_eq!(out[999], [0.2, 0.2]);
    assert_eq!(out[9], [0.0, 0.0]);
    let mut r = dsp::Renderer::new(&audios, &p.mix, &[], 48000).unwrap();
    r.seek(10);
    assert_eq!(r.next_frame(), [0.1, 0.1]);
    assert_eq!(r.position, 11);
}
#[test]
fn master_plan_is_preview_only_then_history_restores_exact_state() {
    let mut p = project();
    p.snapshot("Pre-master", None);
    let before = p.mix.clone();
    let plan = master_plan::preset_plan(&p.mix.mastering, "Warm", 48000).unwrap();
    let candidate = master_plan::validate_plan(&p.mix.mastering, &plan, 48000).unwrap();
    assert_eq!(p.mix, before);
    p.mix.mastering = candidate;
    p.master_plans.push(plan.clone());
    p.snapshot("Warm master", None);
    p.versions.last_mut().unwrap().master_plan = Some(plan);
    let after = p.mix.clone();
    p.restore(1).unwrap();
    assert_eq!(p.mix, before);
    p.restore(2).unwrap();
    assert_eq!(p.mix, after);
    assert!(p.versions[2].master_plan.is_some());
}
#[test]
fn wav_formats_dither_and_reports_measure_actual_master() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = project();
    let audios = source();
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -6.0;
    for format in ["pcm16", "pcm24", "float32"] {
        let dither = format != "float32";
        let options = ExportOptions {
            name: "QA".into(),
            sample_rate: 48000,
            format: format.into(),
            dither,
            mode: "master".into(),
        };
        let (path, report_path, report) =
            master_export::export(dir.path(), &p, &audios, &options).unwrap();
        assert!(report_path.exists());
        assert_eq!(report.file_sha256, audio::hash(&path).unwrap());
        assert!(report.metrics.sample_peak_dbfs.unwrap() < -25.9);
        assert!(report.metrics.integrated_lufs.is_some());
        let reader = hound::WavReader::open(path).unwrap();
        assert_eq!(reader.spec().bits_per_sample, report.bits_per_sample);
    }
    let frames = vec![[0.0; 2]; 48000];
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    master_export::write_wav(&a, &frames, 48000, "pcm16", false).unwrap();
    master_export::write_wav(&b, &frames, 48000, "pcm16", true).unwrap();
    assert_ne!(fs::read(a).unwrap(), fs::read(b).unwrap());
    assert!(
        master_export::write_wav(&dir.path().join("bad.wav"), &frames, 48000, "float32", true)
            .is_err()
    );
}
#[test]
fn migration_backups_exact_legacy_manifest_and_adds_bypassed_state() {
    let dir = tempfile::tempdir().unwrap();
    let (root, p) = project::create(dir.path(), "Legacy", 48000).unwrap();
    let mut raw = serde_json::to_value(p).unwrap();
    raw["format_version"] = 2.into();
    raw["mix"].as_object_mut().unwrap().remove("mastering");
    raw["mix"].as_object_mut().unwrap().remove("master_target");
    for v in raw["versions"].as_array_mut().unwrap() {
        v["mix"].as_object_mut().unwrap().remove("mastering");
        v["mix"].as_object_mut().unwrap().remove("master_target");
    }
    let bytes = serde_json::to_vec(&raw).unwrap();
    fs::write(root.join("project.json"), &bytes).unwrap();
    let (_, loaded, _) = project::open(&root).unwrap();
    assert_eq!(loaded.format_version, 3);
    assert_eq!(loaded.mix.mastering, MasterState::default());
    assert_eq!(
        fs::read(root.join("project.pre-stempilot-2-mastering.json")).unwrap(),
        bytes
    );
    project::save(&root, &loaded).unwrap();
    project::open(&root).unwrap();
    assert_eq!(
        fs::read(root.join("project.pre-stempilot-2-mastering.json")).unwrap(),
        bytes
    );
}
#[test]
fn rollback_flag_bypasses_without_losing_parameters() {
    let audios = source();
    let mut p = project();
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -12.;
    let state = p.mix.mastering.clone();
    let processed = master_export::render_mix(&p, &audios, "master").unwrap();
    p.feature_flags.mastering_v2 = false;
    let bypass = master_export::render_mix(&p, &audios, "master").unwrap();
    assert_ne!(processed, bypass);
    assert_eq!(p.mix.mastering, state);
}

#[test]
fn render_memory_budget_uses_decoded_pcm_not_declared_project_duration() {
    let audios = source();
    let p = project();
    assert_eq!(p.duration(), 0.0); // No metadata tracks; decoded audio is one second.
    let expected = 48000usize * (1 + 7) * 16 + 16 * 1024 * 1024;
    assert_eq!(
        master_export::working_buffer_bytes(&audios, 48000, 48000),
        expected
    );
    assert_eq!(
        master_export::working_buffer_bytes(&audios, 48000, 44100),
        expected
    );
    assert_eq!(master_export::render_buffer_bytes(&audios, 48000), 48000 * 8 * 8 + 16 * 1024 * 1024);
    assert!(expected > (p.duration() + 7.0) as usize * 48000 * 16);
}
