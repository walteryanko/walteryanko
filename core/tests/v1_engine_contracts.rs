use std::{collections::BTreeMap, sync::Arc};
use stempilot_core::{analysis, audio::Audio, dsp, macros, plan, project, *};
fn setup() -> (Project, BTreeMap<String, Audio>) {
    let mut p = Project::new("Engine v1", 48000);
    p.mix.master = 0.0;
    let mut audio = BTreeMap::new();
    for (i, role) in ["drums", "lead_vocal", "guitar", "fx"].iter().enumerate() {
        let a = Audio { disk: None, sr: 48000,
            channels: 2,
            samples: Arc::new(
                (0..24000)
                    .flat_map(|n| {
                        let v = (n as f64 * std::f64::consts::TAU * (120.0 + 180.0 * i as f64)
                            / 48000.0)
                            .sin() as f32
                            * 0.05;
                        [v, v * 0.6]
                    })
                    .collect(),
            ),
        };
        let tid = id();
        p.tracks.push(Track {
            id: tid.clone(),
            name: format!("{role} fixture"),
            role: (*role).into(),
            file: format!("audio/{tid}.wav"),
            sha256: String::new(),
            duration: a.duration(),
            sample_rate: a.sr,
            channels: 2,
            waveform: vec![],
            metrics: analysis::analyze(&a),
            color: i,
        });
        p.mix.tracks.insert(tid.clone(), Processing::default());
        audio.insert(tid, a);
    }
    project::sync_routing(&mut p);
    p.versions.clear();
    p.snapshot("Original", None);
    (p, audio)
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}
#[test]
fn buses_route_real_samples_and_mute_real_reverb_return() {
    let (mut p, audio) = setup();
    for t in &p.tracks {
        assert_eq!(p.mix.routing[&t.id], role_bus(&t.role));
    }
    let drum = p.tracks[0].id.clone();
    for (id, proc) in &mut p.mix.tracks {
        proc.solo = id == &drum;
    }
    let before = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    let mut proposal = MixPlan::new("DRUM BUS attenuation");
    proposal.actions.push(plan::action(
        "drum_bus",
        "bus",
        "gain",
        -12.0,
        "bus gain fixture",
    ));
    plan::apply(&mut p, &proposal).unwrap();
    let after = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    for i in [101, 207, 580, 1400] {
        close(after[i][0] as f64 / before[i][0] as f64, amp(-12.0));
    }
    p.mix.buses.get_mut("drum_bus").unwrap().mute = true;
    assert!(dsp::render(&audio, &p.mix, &[], 48000, true)
        .unwrap()
        .iter()
        .all(|f| *f == [0.0, 0.0]));
    p.mix.buses.get_mut("drum_bus").unwrap().mute = false;
    p.mix.tracks.get_mut(&drum).unwrap().send = 1.0;
    let wet = dsp::render(&audio, &p.mix, &[], 48000, true).unwrap();
    assert!(wet[25000..].iter().any(|f| f[0].abs() > 1e-7));
    p.mix.buses.get_mut("fx_bus").unwrap().mute = true;
    let dry_tail = dsp::render(&audio, &p.mix, &[], 48000, true).unwrap();
    assert!(dry_tail[25000..].iter().all(|f| *f == [0.0, 0.0]));
}
#[test]
fn macro_positions_replace_their_own_contributions_at_bounds() {
    let (mut p, audio) = setup();
    let vocal = p.tracks[1].id.clone();
    let original = p.mix.tracks[&vocal].clone();
    for name in macros::MACRO_NAMES {
        let mut candidate = p.clone();
        for value in [0.0, 1.0, 1.0, 0.5] {
            let proposal = macros::macro_plan(&candidate, &vocal, name, value).unwrap();
            plan::apply(&mut candidate, &proposal).unwrap();
        }
        let current = &candidate.mix.tracks[&vocal];
        close(current.gain, original.gain);
        close(current.send, original.send);
        close(current.saturation.drive, original.saturation.drive);
        close(current.saturation.mix, original.saturation.mix);
        close(current.saturation.output, original.saturation.output);
        close(current.compressor.attack, original.compressor.attack);
        close(current.compressor.release, original.compressor.release);
        close(current.compressor.threshold, original.compressor.threshold);
        close(current.compressor.ratio, original.compressor.ratio);
        assert_eq!(current.compressor.enabled, original.compressor.enabled);
        for (a, b) in current.eq.iter().zip(&original.eq) {
            close(a.gain, b.gain);
        }
    }
    let proposal = macros::macro_plan(&p, &vocal, "prominence", 0.8).unwrap();
    assert!(proposal
        .actions
        .iter()
        .any(|a| a.track_id == p.tracks[2].id && a.processor == "eq"));
    let before = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    plan::apply(&mut p, &proposal).unwrap();
    let after = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    assert_ne!(before, after);
    let repeat = macros::macro_plan(&p, &vocal, "prominence", 0.8).unwrap();
    let (mix, _) = plan::validate_plan(&p, &repeat).unwrap();
    assert_eq!(mix.tracks, p.mix.tracks);
    p.restore(0).unwrap();
    assert_eq!(
        before,
        dsp::render(&audio, &p.mix, &[], 48000, false).unwrap()
    );
}
#[test]
fn macros_compose_and_preserve_manual_changes() {
    let (mut p, _) = setup();
    let id = p.tracks[2].id.clone();
    for (name, value) in [("warmth", 0.8), ("aggression", 0.7)] {
        let plan = macros::macro_plan(&p, &id, name, value).unwrap();
        plan::apply(&mut p, &plan).unwrap();
    }
    let combined = p.mix.tracks[&id].saturation.drive;
    p.mix.tracks.get_mut(&id).unwrap().saturation.drive += 1.0;
    let proposal = macros::macro_plan(&p, &id, "warmth", 0.5).unwrap();
    plan::apply(&mut p, &proposal).unwrap();
    close(p.mix.tracks[&id].saturation.drive, combined + 1.0 - 3.6);
    let proposal = macros::macro_plan(&p, &id, "aggression", 0.5).unwrap();
    plan::apply(&mut p, &proposal).unwrap();
    close(p.mix.tracks[&id].saturation.drive, 1.0);
}
#[test]
fn malformed_buses_macros_and_old_project_migration_are_checked() {
    let (p, _) = setup();
    assert!(macros::macro_plan(&p, "../../Windows/System32", "warmth", 0.7).is_err());
    assert!(macros::macro_plan(&p, &p.tracks[0].id, "unknown", 0.7).is_err());
    assert!(macros::macro_plan(&p, &p.tracks[0].id, "warmth", f64::NAN).is_err());
    for (track, value) in [("fake_bus", 0.0), ("music_bus", 99999.0)] {
        let mut plan = MixPlan::new("Invalid bus");
        plan.actions
            .push(plan::action(track, "bus", "gain", value, "test"));
        assert!(plan::validate_plan(&p, &plan).is_err());
    }
    let mut legacy = serde_json::to_value(&p).unwrap();
    legacy["format_version"] = 1.into();
    let legacy_mix = legacy["mix"].as_object_mut().unwrap();
    for key in [
        "buses",
        "routing",
        "macro_values",
        "macro_bases",
        "macro_offsets",
    ] {
        legacy_mix.remove(key);
    }
    let mut loaded: Project = serde_json::from_value(legacy).unwrap();
    // Run the explicit 1 -> 2 -> 3 migration instead of stamping the old format.
    project::migrate_project(&mut loaded).unwrap();
    project::sync_routing(&mut loaded);
    project::validate_project(&loaded).unwrap();
    assert_eq!(loaded.mix.buses.len(), 4);
    assert_eq!(loaded.mix.routing[&loaded.tracks[0].id], "drum_bus");
}
#[test]
fn new_styles_and_commands_validate_without_invented_tracks() {
    let (mut p, _) = setup();
    for style in ["NATURAL", "MODERN", "WARM", "PUNCHY", "WIDE", "INTIMATE"] {
        plan::validate_plan(&p, &plan::local_mix(&p, style)).unwrap();
    }
    for cmd in [
        "drums more punch",
        "mais impacto na bateria",
        "bring the vocal closer",
        "less compression on voice",
        "less reverb on vocal",
        "make the mix warmer",
    ] {
        plan::command(&p, cmd).unwrap();
    }
    p.sections.push(Section {
        id: id(),
        name: "Refrão estimado".into(),
        start: 0.1,
        end: 0.4,
    });
    plan::command(&p, "deixa o refrão maior").unwrap();
}

#[test]
fn isolated_processed_stems_resum_with_original_sidechain_and_shared_reverb() {
    let (mut p, audio) = setup();
    p.tracks[3].role = "bass".into();
    project::sync_routing(&mut p);
    let drums = p.tracks[0].id.clone();
    let vocal = p.tracks[1].id.clone();
    let guitar = p.tracks[2].id.clone();
    let bass = p.tracks[3].id.clone();
    p.mix.master = -3.0;
    p.mix.buses.get_mut("music_bus").unwrap().gain = -2.0;
    p.mix.buses.get_mut("fx_bus").unwrap().gain = -1.0;
    let bass_p = p.mix.tracks.get_mut(&bass).unwrap();
    bass_p.sidechain = Sidechain {
        source: Some(drums.clone()),
        threshold: -50.0,
        amount: 12.0,
        attack: 0.1,
        release: 90.0,
    };
    bass_p.saturation = Saturation {
        drive: 8.0,
        mix: 0.3,
        output: -1.0,
    };
    let vocal_p = p.mix.tracks.get_mut(&vocal).unwrap();
    vocal_p.send = 0.35;
    vocal_p.compressor.enabled = true;
    vocal_p.compressor.threshold = -38.0;
    vocal_p.compressor.ratio = 3.5;
    p.mix.tracks.get_mut(&guitar).unwrap().send = 0.25;
    p.mix.tracks.get_mut(&guitar).unwrap().pan = -0.4;
    let mut automation = plan::action(&vocal, "reverb", "send", 0.5, "Region send fixture");
    automation.start = Some(0.1);
    automation.end = Some(0.3);
    p.automation.push(automation);
    for solo_mode in [false, true] {
        for (id, proc) in &mut p.mix.tracks {
            proc.solo = solo_mode && (id == &vocal || id == &bass);
        }
        p.mix.tracks.get_mut(&guitar).unwrap().mute = solo_mode;
        let full = dsp::render(&audio, &p.mix, &p.automation, 48000, true).unwrap();
        let mut sum = vec![[0.0f64; 2]; full.len()];
        let any_solo = p.mix.tracks.values().any(|p| p.solo);
        for t in &p.tracks {
            let mut isolated = p.mix.clone();
            // This matches the public export_stems transaction. Every source is
            // retained so a muted/unexported kick still drives the bass detector.
            for (track, proc) in &mut isolated.tracks {
                let audible = track == &t.id && !proc.mute && (!any_solo || proc.solo);
                proc.mute = !audible;
                proc.solo = audible;
            }
            let stem = dsp::render(&audio, &isolated, &p.automation, 48000, true).unwrap();
            assert_eq!(stem.len(), sum.len());
            for (total, frame) in sum.iter_mut().zip(stem) {
                for c in 0..2 {
                    total[c] += frame[c] as f64;
                }
            }
        }
        let max_error = sum
            .iter()
            .zip(&full)
            .flat_map(|(a, b)| [(a[0] - b[0] as f64).abs(), (a[1] - b[1] as f64).abs()])
            .fold(0.0f64, f64::max);
        assert!(
            max_error < 2e-8,
            "processed stems do not reconstruct the mix: {max_error}"
        );
        // Ensure the retained pre-fader detector materially changes bass audio.
        let mut unducked = p.mix.clone();
        unducked.tracks.get_mut(&bass).unwrap().sidechain.amount = 0.0;
        assert_ne!(
            full,
            dsp::render(&audio, &unducked, &p.automation, 48000, true).unwrap()
        );
    }
}

#[test]
fn macro_metadata_rejects_unknown_sources_and_duplicate_parameter_writes() {
    let (p, _) = setup();
    let mut proposal = macros::macro_plan(&p, &p.tracks[1].id, "prominence", 0.8).unwrap();
    proposal.source = "OpenAI".into();
    assert!(plan::validate_plan(&p, &proposal).is_err());
    proposal.source = "MACRO ENGINE v1".into();
    proposal.actions.push(proposal.actions[1].clone());
    assert!(plan::validate_plan(&p, &proposal).is_err());
    let mut bad = p.mix.clone();
    bad.macro_offsets.insert(
        format!("{}:warmth", p.tracks[0].id),
        vec![MacroOffset {
            track_id: "../../Windows/System32".into(),
            processor: "gain".into(),
            parameter: "gain".into(),
            amount: 1.0,
        }],
    );
    assert!(plan::validate_mix(&bad, 48000).is_err());
}

#[test]
fn role_and_bus_changes_restore_previous_metadata_and_audio() {
    let (mut p, audio) = setup();
    let guitar = p.tracks[2].id.clone();
    p.mix.buses.get_mut("vocal_bus").unwrap().gain = -8.0;
    p.snapshot("Before role change", None);
    let before_index = p.version_index;
    let before = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    p.tracks[2].role = "lead_vocal".into();
    project::sync_routing(&mut p);
    p.snapshot("Role → Lead Vocal", None);
    let after_index = p.version_index;
    assert_eq!(p.mix.routing[&guitar], "vocal_bus");
    assert_eq!(p.versions[before_index].mix.routing[&guitar], "music_bus");
    assert_eq!(
        p.versions[before_index].roles.as_ref().unwrap()[&guitar],
        "guitar"
    );
    let after = dsp::render(&audio, &p.mix, &[], 48000, false).unwrap();
    assert_ne!(before, after);
    p.restore(before_index).unwrap();
    assert_eq!(p.tracks[2].role, "guitar");
    assert_eq!(p.mix.routing[&guitar], "music_bus");
    assert_eq!(
        before,
        dsp::render(&audio, &p.mix, &[], 48000, false).unwrap()
    );
    p.restore(after_index).unwrap();
    assert_eq!(p.tracks[2].role, "lead_vocal");
    assert_eq!(
        after,
        dsp::render(&audio, &p.mix, &[], 48000, false).unwrap()
    );
}

#[test]
fn section_versions_restore_boundaries_automation_and_exact_audio() {
    let (mut p, audio) = setup();
    p.sections.push(Section {
        id: id(),
        name: "Refrão".into(),
        start: 0.1,
        end: 0.4,
    });
    p.snapshot("Add chorus", None);
    let with_section = p.version_index;
    let plan = plan::command(&p, "deixa o refrão maior").unwrap();
    plan::apply(&mut p, &plan).unwrap();
    let with_automation = p.version_index;
    let wet = dsp::render(&audio, &p.mix, &p.automation, 48000, true).unwrap();
    p.sections[0].start = 0.2;
    p.snapshot("Edit chorus", None);
    let edited_section = p.version_index;
    p.sections.clear();
    p.snapshot("Delete chorus", None);
    let deleted_section = p.version_index;
    p.restore(edited_section).unwrap();
    close(p.sections[0].start, 0.2);
    p.restore(with_automation).unwrap();
    close(p.sections[0].start, 0.1);
    assert_eq!(
        wet,
        dsp::render(&audio, &p.mix, &p.automation, 48000, true).unwrap()
    );
    p.restore(with_section).unwrap();
    assert!(p.automation.is_empty());
    assert_eq!(p.sections.len(), 1);
    p.restore(0).unwrap();
    assert!(p.sections.is_empty());
    p.restore(deleted_section).unwrap();
    assert!(p.sections.is_empty());
}

#[test]
fn legacy_history_migration_preserves_all_24_tracks_and_marks_unknown_metadata() {
    let (base, _) = setup();
    let mut p = Project::new("Legacy24", 48000);
    for i in 0..24 {
        let mut track = base.tracks[i % base.tracks.len()].clone();
        track.id = id();
        track.name = format!("Legacy {i}");
        p.mix.tracks.insert(track.id.clone(), Processing::default());
        p.tracks.push(track);
    }
    p.sections.push(Section {
        id: id(),
        name: "Current available section".into(),
        start: 0.1,
        end: 0.4,
    });
    project::sync_routing(&mut p);
    p.versions.clear();
    p.snapshot("Legacy snapshot", None);
    let mut raw = serde_json::to_value(&p).unwrap();
    raw["format_version"] = 1.into();
    raw["mix"].as_object_mut().unwrap().remove("routing");
    raw["mix"].as_object_mut().unwrap().remove("buses");
    for version in raw["versions"].as_array_mut().unwrap() {
        for key in ["sections", "roles", "metadata_inferred"] {
            version.as_object_mut().unwrap().remove(key);
        }
        version["mix"].as_object_mut().unwrap().remove("routing");
        version["mix"].as_object_mut().unwrap().remove("buses");
    }
    let mut loaded: Project = serde_json::from_value(raw).unwrap();
    project::migrate_project(&mut loaded).unwrap();
    project::validate_project(&loaded).unwrap();
    // Format 3 adds a bypassed master chain; all legacy audio assertions stay unchanged.
    assert_eq!(loaded.format_version, 3);
    assert_eq!(loaded.tracks.len(), 24);
    assert_eq!(loaded.mix.tracks.len(), 24);
    assert_eq!(loaded.versions[0].mix.tracks.len(), 24);
    assert!(loaded.versions[0].metadata_inferred);
    assert_eq!(loaded.versions[0].roles.as_ref().unwrap().len(), 24);
    assert_eq!(
        loaded.versions[0].sections.as_ref().unwrap()[0].name,
        "Current available section"
    );
    for t in &loaded.tracks {
        assert_eq!(loaded.mix.routing[&t.id], role_bus(&t.role));
    }
    let before = serde_json::to_value(&loaded).unwrap();
    project::migrate_project(&mut loaded).unwrap();
    assert_eq!(
        before,
        serde_json::to_value(&loaded).unwrap(),
        "Migration must be idempotent"
    );
}
