use stempilot_core::{
    doctor, id, loudness::LoudnessMetrics, master_plan::*, mastering::MasterState, Metrics,
    Processing, Project, Section, Track,
};
fn measured() -> LoudnessMetrics {
    LoudnessMetrics {
        sample_rate: 48000,
        integrated_lufs: Some(-19.),
        sample_peak_dbfs: Some(-6.),
        true_peak_dbtp: Some(-5.8),
        rms_dbfs: Some(-21.),
        crest_factor_db: Some(15.),
        ..Default::default()
    }
}
#[test]
fn strict_schema_rejects_extra_fields_and_nonfinite() {
    let mut v = serde_json::to_value(MasterPlan::new("QA")).unwrap();
    v["shell"] = serde_json::json!("calc.exe");
    assert!(serde_json::from_value::<MasterPlan>(v).is_err());
    let s = MasterState::default();
    let mut p = MasterPlan::new("QA");
    p.actions
        .push(action("input_trim", "gain", f64::NAN, "bad"));
    assert!(validate_plan(&s, &p, 48000).is_err());
    p.actions[0].value = f64::INFINITY;
    assert!(validate_plan(&s, &p, 48000).is_err());
}
#[test]
fn validator_rejects_bad_paths_extremes_duplicates_and_booleans_atomically() {
    let s = MasterState::default();
    let before = s.clone();
    for (module, param, value) in [
        ("input_trim", "gain", 999999.),
        ("eq", "4.frequency", -20.),
        ("../../Windows/System32", "gain", 0.),
        ("limiter", "ceiling", 1.),
        ("dynamic_eq", "0.direction", 1.),
        ("eq", "8.gain", 1.),
        ("chain", "enabled", 0.5),
        ("eq", "04.gain", 1.),
    ] {
        let mut p = MasterPlan::new("reject");
        p.actions
            .push(action("input_trim", "gain", 1., "valid first"));
        p.actions.push(action(module, param, value, "invalid"));
        assert!(validate_plan(&s, &p, 48000).is_err(), "{module}/{param}");
        assert_eq!(s, before);
    }
    let mut p = MasterPlan::new("duplicates");
    p.actions = vec![
        action("input_trim", "gain", 1., "one"),
        action("input_trim", "gain", 2., "two"),
    ];
    assert!(validate_plan(&s, &p, 48000).is_err());
    let mut p = MasterPlan::new("boolean delta");
    let mut a = action("chain", "enabled", 1., "wrong op");
    a.operation = "delta".into();
    p.actions.push(a);
    assert!(validate_plan(&s, &p, 48000).is_err());
}
#[test]
fn target_presets_are_editable_engineering_directions() {
    for n in [
        "Streaming Balanced",
        "Dynamic",
        "Loud Modern",
        "Club-Oriented",
        "Custom",
    ] {
        validate_target(&target_preset(n).unwrap()).unwrap();
    }
    assert!(target_preset("spotify law").is_err());
    let mut t = MasterTarget::default();
    t.integrated_lufs = -40.;
    assert!(validate_target(&t).is_err());
}
#[test]
fn all_presets_are_valid_and_transparent() {
    let s = MasterState::default();
    for style in [
        "natural", "warm", "punchy", "modern", "dynamic", "loud", "club",
    ] {
        let p = preset_plan(&s, style, 48000).unwrap();
        let n = validate_plan(&s, &p, 48000).unwrap();
        assert!(n.enabled);
        assert!(!p.actions.is_empty());
        assert!(p.actions.iter().all(|a| !a.reason.is_empty()));
    }
}
#[test]
fn command_punch_without_louder_uses_real_dynamics_without_makeup_boost() {
    let s = MasterState::default();
    let p = command(&s, &measured(), "quero mais punch sem deixar tão alto").unwrap();
    let n = validate_plan(&s, &p, 48000).unwrap();
    assert!(n.enabled && n.compressor.enabled);
    assert!(n.compressor.attack >= 30.);
    assert_eq!(n.compressor.makeup, 0.);
    assert_eq!(n.limiter.input_gain, 0.);
    assert_eq!(s, MasterState::default());
}
#[test]
fn unsupported_master_intent_is_rejected() {
    assert!(command(
        &MasterState::default(),
        &measured(),
        "aumente o sax que não existe"
    )
    .is_err());
}
#[test]
fn auto_master_requires_real_lufs_and_bounds_correction() {
    let s = MasterState::default();
    let mut m = measured();
    m.integrated_lufs = None;
    assert!(auto_master(
        &s,
        &m,
        &Metrics::default(),
        &MasterTarget::default(),
        "natural"
    )
    .is_err());
    m.integrated_lufs = Some(-60.);
    let p = auto_master(
        &s,
        &m,
        &Metrics::default(),
        &MasterTarget::default(),
        "natural",
    )
    .unwrap();
    let n = validate_plan(&s, &p, 48000).unwrap();
    assert_eq!(n.input_trim.gain, 6.);
    assert_eq!(n.limiter.ceiling, -1.);
    assert_eq!(p.source, "LOCAL MASTER");
}
#[test]
fn macro_is_absolute_and_repeated_values_do_not_accumulate() {
    for name in ["warmth", "brightness", "punch", "width", "depth", "density"] {
        let s = MasterState::default();
        let p = macro_plan(&s, name, 0.8, 48000).unwrap();
        let once = validate_plan(&s, &p, 48000).unwrap();
        let repeated = macro_plan(&once, name, 0.8, 48000).unwrap();
        assert!(repeated.actions.is_empty(), "{name}");
        assert_eq!(once, validate_plan(&once, &repeated, 48000).unwrap());
    }
}
#[test]
fn reference_direction_limits_changes_and_does_not_mutate_reference() {
    let s = MasterState::default();
    let c = measured();
    let mut r = c.clone();
    r.integrated_lufs = Some(-7.);
    let mut cs = Metrics::default();
    let mut rs = Metrics::default();
    cs.bands[0] = 0.01;
    rs.bands[0] = 0.8;
    let saved = r.clone();
    let p = reference_plan(&s, &c, &cs, &r, &rs, 48000).unwrap();
    let next = validate_plan(&s, &p, 48000).unwrap();
    assert!(next.eq.bands[2].gain <= 1.5);
    assert!(next.input_trim.gain <= 3.);
    assert_eq!(r, saved);
}
fn project() -> Project {
    let mut p = Project::new("QA", 48000);
    for (name, role) in [("Vocal", "lead_vocal"), ("Synth", "synth")] {
        let id = id();
        p.mix.tracks.insert(id.clone(), Processing::default());
        p.tracks.push(Track {
            id,
            name: name.into(),
            role: role.into(),
            file: "audio/test.wav".into(),
            sha256: "".into(),
            duration: 30.,
            sample_rate: 48000,
            channels: 2,
            waveform: vec![],
            metrics: Metrics::default(),
            color: 0,
        });
    }
    p
}
#[test]
fn section_commands_require_existing_region_and_use_existing_automation() {
    let mut p = project();
    assert!(doctor::section_command(&p, "abre o estéreo no drop").is_err());
    p.sections.push(Section {
        id: id(),
        name: "Drop".into(),
        start: 10.,
        end: 20.,
    });
    let plan = doctor::section_command(&p, "abre o estéreo no drop").unwrap();
    let (mix, automation) = stempilot_core::plan::validate_plan(&p, &plan).unwrap();
    assert_eq!(mix, p.mix);
    assert_eq!(automation.len(), 1);
    assert_eq!(automation[0].start, Some(10.));
    assert_eq!(automation[0].end, Some(20.));
    assert_eq!(automation[0].parameter, "width");
    assert!(p.automation.is_empty());
}
#[test]
fn doctor_labels_inferences_and_does_not_invent_low_band_stereo_measurement() {
    let p = project();
    let m = measured();
    let mut s = Metrics::default();
    s.low_energy_ratio = 0.9;
    s.bands[5] = 0.4;
    let issues = doctor::diagnose(&p, &m, &s);
    assert!(issues
        .iter()
        .any(|i| i.category == "HEADROOM" && i.confidence == "High"));
    assert!(issues
        .iter()
        .any(|i| i.category == "HARSHNESS" && i.confidence == "Experimental"));
    assert!(!issues.iter().any(|i| i.title.contains("Stereo Low End")));
    let fixes = doctor::with_master_fixes(issues, &MasterState::default(), 48000);
    for issue in fixes {
        if let Some(plan) = issue.master_plan {
            validate_plan(&MasterState::default(), &plan, 48000).unwrap();
        }
    }
}

#[test]
fn accepted_punch_plan_changes_audio_while_original_state_remains_identical() {
    use stempilot_core::mastering::MasterProcessor;
    let state = MasterState::default();
    let plan = command(&state, &measured(), "quero mais punch sem deixar tão alto").unwrap();
    let proposal = validate_plan(&state, &plan, 48000).unwrap();
    let mut processor = MasterProcessor::new(&proposal, 48000).unwrap();
    let mut dry = MasterProcessor::new(&state, 48000).unwrap();
    let mut error = 0.0f64;
    for i in 0..48000 {
        let pulse = if i % 12000 < 1800 { 0.8 } else { 0.12 };
        let x = (i as f64 * std::f64::consts::TAU * 220. / 48000.).sin() as f32 * pulse;
        let a = dry.process([x, x]);
        let b = processor.process([x, x]);
        assert_eq!(a, [x, x]);
        error += (a[0] - b[0]).abs() as f64;
    }
    assert!(error > 1.0, "proposal must perform real DSP");
    assert_eq!(state, MasterState::default());
    assert!(processor.meters().compressor_reduction_db > 0.0);
}

#[test]
fn compressor_only_presets_preserve_other_modules() {
    let mut state = MasterState::default();
    state.eq.enabled = true;
    state.eq.bands[3].gain = 1.2;
    for name in ["transparent", "glue", "punch", "gentle"] {
        let plan = preset_plan(&state, &format!("compressor:{name}"), 48000).unwrap();
        let next = validate_plan(&state, &plan, 48000).unwrap();
        assert!(next.compressor.enabled);
        assert_eq!(next.compressor.makeup, 0.);
        assert_eq!(next.eq, state.eq);
    }
}

#[test]
fn regional_requests_must_not_fall_back_to_global_edits_when_region_missing() {
    let p = project();
    let text = "menos reverb no vocal no verso";
    assert!(doctor::has_section_intent(text));
    assert!(doctor::section_command(&p, text).is_err());
    // The old global parser understands the words but cannot enforce this missing region.
    // Native routing must choose section_command exclusively when has_section_intent is true.
    assert!(!doctor::has_section_intent("traz o vocal mais pra frente"));
}

#[test]
fn regional_contrast_is_preserved_but_unrecognized_vocal_or_multiregion_intent_rejects() {
    let mut p = project();
    p.sections.push(Section {
        id: id(),
        name: "Chorus".into(),
        start: 10.,
        end: 20.,
    });
    p.sections.push(Section {
        id: id(),
        name: "Verse".into(),
        start: 0.,
        end: 10.,
    });
    let plan = doctor::section_command(&p, "quero mais contraste entre verso e refrão").unwrap();
    assert!(!plan.actions.is_empty());
    assert!(plan
        .actions
        .iter()
        .all(|a| a.start == Some(10.) && a.end == Some(20.)));
    assert!(doctor::section_command(&p, "menos compressão na voz no refrão").is_err());
    assert!(doctor::section_command(&p, "mais vocal no refrão e menos reverb no verso").is_err());
}
