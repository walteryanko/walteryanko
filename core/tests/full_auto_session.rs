use std::{collections::BTreeMap, fs};
use stempilot_core::{audio::Audio, full_auto as fa, master_export, project, Project};
fn fixture() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Project,
    BTreeMap<String, Audio>,
) {
    let dir = tempfile::tempdir().unwrap();
    let (root, mut p) = project::create(dir.path(), "Full Auto QA", 48000).unwrap();
    let mut paths = vec![];
    for (name, freq, level) in [
        ("01 Kick", 62., 0.25),
        ("02 Bass", 83., 0.1),
        ("03 Lead Vocal", 330., 0.07),
    ] {
        let f = dir.path().join(format!("{name}.wav"));
        let frames: Vec<_> = (0..48000)
            .map(|i| {
                let t = i as f64 / 48000.;
                let x = (level
                    * (std::f64::consts::TAU * freq * t).sin()
                    * (0.2 + 0.8 * (-(t % 0.25) * 15.).exp())) as f32;
                [x, x * 0.9]
            })
            .collect();
        master_export::write_wav(&f, &frames, 48000, "float32", false).unwrap();
        paths.push(f);
    }
    let mut audios = BTreeMap::new();
    project::import(&root, &mut p, &mut audios, &paths).unwrap();
    let mut f = fa::FullAutoSession::new("NATURAL").unwrap();
    f.complete("preparing");
    f.complete("separating");
    f.expected_fingerprint = fa::fingerprint(&p).unwrap();
    p.full_auto = Some(f);
    (dir, root, p, audios)
}
fn run(root: &std::path::Path, p: &mut Project, a: &BTreeMap<String, Audio>) {
    fa::run_remaining(p, a, &mut |p| project::save(root, p), &mut || false).unwrap();
}
#[test]
fn local_pipeline_is_review_only_persistent_and_exports_actual_applied_master() {
    let (_d, root, mut p, a) = fixture();
    let before = p.mix.clone();
    let versions = p.versions.len();
    run(&root, &mut p, &a);
    assert_eq!(p.mix, before);
    assert_eq!(versions, p.versions.len());
    assert_eq!(p.full_auto.as_ref().unwrap().phase, "ready_for_review");
    assert_eq!(p.full_auto.as_ref().unwrap().translations.len(), 5);
    assert!(root.join("exports").read_dir().unwrap().next().is_none());
    assert!(fa::apply(&mut p, "master").is_err());
    assert_eq!(p.mix, before);
    let (_, mut reopened, a) = project::open(&root).unwrap();
    let candidate = fa::candidate(&reopened, true).unwrap();
    let rendered = master_export::render_mix(&candidate, &a, "master").unwrap();
    fa::apply(&mut reopened, "mix").unwrap();
    assert_eq!(reopened.mix.mastering, before.mastering);
    fa::apply(&mut reopened, "master").unwrap();
    assert_eq!(reopened.mix, candidate.mix);
    let exported = master_export::render_mix(&reopened, &a, "master").unwrap();
    assert_eq!(rendered, exported);
    let final_mix = reopened.mix.clone();
    reopened.restore(versions - 1).unwrap();
    assert_eq!(reopened.mix, before);
    reopened.restore(versions + 1).unwrap();
    assert_eq!(reopened.mix, final_mix);
}
#[test]
fn crash_before_master_reuses_completed_mix_and_never_needs_separation() {
    let (_d, root, mut p, a) = fixture();
    let failure = fa::run_remaining(
        &mut p,
        &a,
        &mut |p| {
            project::save(&root, p)?;
            if p.full_auto.as_ref().unwrap().phase == "building_master" {
                Err("simulated process exit".into())
            } else {
                Ok(())
            }
        },
        &mut || false,
    );
    assert!(failure.is_err());
    let (_, mut p, a) = project::open(&root).unwrap();
    let plan = p.full_auto.as_ref().unwrap().mix_plan.clone().unwrap();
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
    assert!(!stages
        .iter()
        .any(|s| s == "building_mix" || s == "separating" || s == "analyzing"));
    assert_eq!(
        p.full_auto
            .as_ref()
            .unwrap()
            .mix_plan
            .as_ref()
            .unwrap()
            .plan_id,
        plan.plan_id
    );
}
#[test]
fn translation_failure_keeps_both_proposals_and_resume_only_checks_translation() {
    let (_d, root, mut p, a) = fixture();
    assert!(fa::run_remaining(
        &mut p,
        &a,
        &mut |p| {
            project::save(&root, p)?;
            if p.full_auto.as_ref().unwrap().phase == "translation_qa" {
                Err("crash".into())
            } else {
                Ok(())
            }
        },
        &mut || false
    )
    .is_err());
    let (_, mut p, a) = project::open(&root).unwrap();
    let old = p
        .full_auto
        .as_ref()
        .unwrap()
        .master_plan
        .as_ref()
        .unwrap()
        .plan_id
        .clone();
    run(&root, &mut p, &a);
    assert_eq!(
        p.full_auto
            .as_ref()
            .unwrap()
            .master_plan
            .as_ref()
            .unwrap()
            .plan_id,
        old
    );
}
#[test]
fn cancellation_and_resume_do_not_apply_or_lose_finished_steps() {
    let (_d, root, mut p, a) = fixture();
    let mix = p.mix.clone();
    fa::run_remaining(&mut p, &a, &mut |p| project::save(&root, p), &mut || true).unwrap();
    assert_eq!(p.full_auto.as_ref().unwrap().phase, "cancelled");
    assert_eq!(p.mix, mix);
    run(&root, &mut p, &a);
    assert_eq!(p.mix, mix);
}
#[test]
fn rejection_keeps_current_mix_and_rebuilds_only_master_on_current() {
    let (_d, root, mut p, a) = fixture();
    let before = p.mix.clone();
    run(&root, &mut p, &a);
    fa::reject(&mut p, "mix").unwrap();
    assert_eq!(p.mix, before);
    assert!(p.full_auto.as_ref().unwrap().master_plan.is_none());
    run(&root, &mut p, &a);
    fa::apply(&mut p, "master").unwrap();
    assert_eq!(p.mix.tracks, before.tracks);
}
#[test]
fn stale_proposals_and_unsafe_artifact_paths_are_rejected() {
    let (_d, root, mut p, a) = fixture();
    run(&root, &mut p, &a);
    p.mix.master -= 1.;
    assert!(fa::candidate(&p, true).is_err());
    assert!(fa::apply(&mut p, "mix").is_err());
    let f = p.full_auto.as_mut().unwrap();
    f.artifacts.push(fa::Artifact {
        file: "../../Windows/System32".into(),
        sha256: "a".repeat(64),
        bytes: 1,
    });
    assert!(fa::validate(f, 48000).is_err());
}
#[test]
fn interrupted_save_leaves_previous_manifest_and_source_bytes_unchanged() {
    let (_d, root, mut p, a) = fixture();
    run(&root, &mut p, &a);
    let before = fs::read(root.join("project.json")).unwrap();
    fs::write(root.join("project.crash.tmp"), b"{\"mix\":").unwrap();
    let (_, read, _) = project::open(&root).unwrap();
    assert_eq!(read.mix, p.mix);
    assert_eq!(fs::read(root.join("project.json")).unwrap(), before);
    for t in p.tracks {
        assert_eq!(
            stempilot_core::audio::hash(&root.join(t.file)).unwrap(),
            t.sha256
        );
    }
}
#[test]
fn flags_and_tampered_candidates_never_bypass_validation() {
    let (_d, root, mut p, a) = fixture();
    p.feature_flags.mastering_v2 = false;
    p.full_auto.as_mut().unwrap().expected_fingerprint = fa::fingerprint(&p).unwrap();
    assert!(
        fa::run_remaining(&mut p, &a, &mut |p| project::save(&root, p), &mut || false).is_err()
    );
    p.feature_flags.mastering_v2 = true;
    p.full_auto.as_mut().unwrap().expected_fingerprint = fa::fingerprint(&p).unwrap();
    run(&root, &mut p, &a);
    p.full_auto
        .as_mut()
        .unwrap()
        .candidate_mix
        .as_mut()
        .unwrap()
        .master = -50.;
    assert!(fa::candidate(&p, false).is_err());
    let f = p.full_auto.as_mut().unwrap();
    f.completed.swap(0, 1);
    assert!(fa::validate(f, 48000).is_err());
}
#[test]
fn full_auto_preserves_existing_master_until_explicit_decision() {
    let (_d, root, mut p, a) = fixture();
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -3.;
    p.full_auto.as_mut().unwrap().expected_fingerprint = fa::fingerprint(&p).unwrap();
    let master = p.mix.mastering.clone();
    run(&root, &mut p, &a);
    let proposal = fa::candidate(&p, false).unwrap();
    fa::apply(&mut p, "mix").unwrap();
    assert_eq!(p.mix, proposal.mix);
    assert_eq!(p.mix.mastering, master);
}
#[test]
fn mixed_history_regions_proposals_save_reopen_stress() {
    let (_d, root, mut p, a) = fixture();
    run(&root, &mut p, &a);
    fa::apply(&mut p, "mix").unwrap();
    fa::apply(&mut p, "master").unwrap();
    let start = p.version_index;
    let mut expected = vec![];
    for i in 0..30 {
        let mut plan = stempilot_core::MixPlan::new("QA manual transaction");
        plan.actions.push(stempilot_core::plan::action(
            "master",
            "master",
            "gain",
            -6. - (i % 5) as f64,
            "QA",
        ));
        stempilot_core::plan::apply(&mut p, &plan).unwrap();
        p.sections = vec![stempilot_core::Section {
            id: stempilot_core::id(),
            name: format!("Region {i}"),
            start: 0.1,
            end: 0.9,
        }];
        p.snapshot("Confirmed region", None);
        expected.push((p.version_index, p.mix.clone(), p.sections.clone()));
    }
    let end = p.version_index;
    for index in (start..=end).rev() {
        p.restore(index).unwrap();
    }
    for (index, mix, sections) in &expected {
        p.restore(*index).unwrap();
        assert_eq!(&p.mix, mix);
        assert_eq!(
            serde_json::to_value(&p.sections).unwrap(),
            serde_json::to_value(sections).unwrap()
        );
    }
    project::save(&root, &p).unwrap();
    let (_, q, _) = project::open(&root).unwrap();
    assert_eq!(q.mix, p.mix);
    assert_eq!(q.version_index, p.version_index);
    assert_eq!(q.automation.len(), p.automation.len());
}
#[test]
fn legacy_v1_with_audio_regions_and_history_migrates_with_exact_backup() {
    let (_d, root, mut p, a) = fixture();
    p.full_auto = None;
    p.sections = vec![stempilot_core::Section {
        id: stempilot_core::id(),
        name: "Verse".into(),
        start: 0.1,
        end: 0.8,
    }];
    p.snapshot("Legacy region", None);
    let before = master_export::render_mix(&p, &a, "master").unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["format_version"] = 1.into();
    v.as_object_mut().unwrap().remove("full_auto");
    v["mix"].as_object_mut().unwrap().remove("mastering");
    for version in v["versions"].as_array_mut().unwrap() {
        version["mix"].as_object_mut().unwrap().remove("mastering");
    }
    let bytes = serde_json::to_vec(&v).unwrap();
    fs::write(root.join("project.json"), &bytes).unwrap();
    let (_, q, a) = project::open(&root).unwrap();
    assert_eq!(q.format_version, 3);
    assert_eq!(q.sections.len(), 1);
    assert_eq!(q.versions.len(), p.versions.len());
    assert_eq!(master_export::render_mix(&q, &a, "master").unwrap(), before);
    assert_eq!(
        fs::read(root.join("project.pre-stempilot-2-mastering.json")).unwrap(),
        bytes
    );
    for t in &q.tracks {
        assert_eq!(
            stempilot_core::audio::hash(&root.join(&t.file)).unwrap(),
            t.sha256
        );
    }
    fs::write(root.join("project.json"), b"{\"format_version\":1,\"mix\":").unwrap();
    assert!(project::open(&root).is_err());
    assert_eq!(
        fs::read(root.join("project.pre-stempilot-2-mastering.json")).unwrap(),
        bytes
    );
}
