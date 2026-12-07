use std::collections::BTreeMap;
use stempilot_core::{audio, dsp, music::*, project, *};
fn track(instrument: &str) -> MidiTrack {
    MidiTrack {
        id: id(),
        name: instrument.into(),
        instrument: instrument.into(),
        notes: vec![Note {
            id: id(),
            beat: 0.,
            length: 1.,
            pitch: if instrument == "drums" { 36 } else { 62 },
            velocity: 100,
        }],
        controllers: vec![],
        frozen: false,
        locked: false,
    }
}
#[test]
fn every_instrument_has_real_finite_audio() {
    for instrument in INSTRUMENTS {
        let mut s = Synth::new(&track(instrument), 120., 48000);
        let mut peak = 0f32;
        let mut sum = 0f64;
        for _ in 0..s.frames() {
            let f = s.next(120.);
            assert!(f.iter().all(|v| v.is_finite()));
            peak = peak.max(f[0].abs());
            sum += (f[0] as f64).powi(2);
        }
        assert!(peak > 0.02, "{instrument} peak={peak}");
        assert!(sum > 0.1);
    }
}
#[test]
fn velocity_and_pitch_change_the_actual_wave() {
    let t = track("piano");
    let mut soft = t.clone();
    soft.notes[0].velocity = 30;
    let mut high = t.clone();
    high.notes[0].pitch += 12;
    let mut a = Synth::new(&t, 120., 48000);
    let mut b = Synth::new(&soft, 120., 48000);
    let mut c = Synth::new(&high, 120., 48000);
    let mut ea = 0.;
    let mut eb = 0.;
    let mut diff = 0.;
    for _ in 0..24000 {
        let x = a.next(120.)[0] as f64;
        let y = b.next(120.)[0] as f64;
        let z = c.next(120.)[0] as f64;
        ea += x * x;
        eb += y * y;
        diff += (x - z).abs();
    }
    assert!(ea > eb * 5.);
    assert!(diff > 100.);
}
#[test]
fn midi_roundtrip_preserves_notes_tempo_and_controllers() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("song.mid");
    let mut m = MusicState::default();
    m.bpm = 138.;
    m.midi = vec![track("piano"), track("drums")];
    m.midi[0].controllers = vec![
        Controller {
            beat: 0.25,
            channel: 0,
            kind: "bend".into(),
            value: 2048,
        },
        Controller {
            beat: 0.,
            channel: 0,
            kind: "sustain".into(),
            value: 127,
        },
        Controller {
            beat: 1.5,
            channel: 0,
            kind: "sustain".into(),
            value: 0,
        },
    ];
    export_midi(&file, &m).unwrap();
    let mut restored = MusicState::default();
    restored.midi = import_midi(&file, &mut restored).unwrap();
    assert_eq!(restored.midi.len(), 2);
    assert!((restored.bpm - m.bpm).abs() < 0.001);
    for (a, b) in m.midi.iter().zip(&restored.midi) {
        assert_eq!(a.notes.len(), b.notes.len());
        assert_eq!(a.notes[0].pitch, b.notes[0].pitch);
        assert!((a.notes[0].length - b.notes[0].length).abs() < 1e-6);
    }
    assert_eq!(restored.midi[1].instrument, "drums");
    assert!(restored.midi[0]
        .controllers
        .iter()
        .any(|c| c.kind == "bend" && c.value == 2048));
}
#[test]
fn edit_save_reopen_render_and_undo_use_the_real_graph() {
    let parent = tempfile::tempdir().unwrap();
    let (root, mut p) = project::create(parent.path(), "music", 48000).unwrap();
    let mut sources = BTreeMap::new();
    p.music.midi.push(track("lead"));
    materialize_midi(&root, &mut p, &mut sources).unwrap();
    p.snapshot("Original MIDI", None);
    let first = p.music.midi[0].notes[0].pitch;
    p.music.midi[0].notes[0].pitch += 7;
    materialize_midi(&root, &mut p, &mut sources).unwrap();
    p.snapshot("Edited MIDI", None);
    let tid = p.music.midi[0].id.clone();
    p.mix.tracks.get_mut(&tid).unwrap().gain = -12.;
    project::save(&root, &p).unwrap();
    let (_, mut reopened, a) = project::open(&root).unwrap();
    assert_eq!(reopened.music.midi[0].notes[0].pitch, first + 7);
    let render = dsp::render(&a, &reopened.mix, &[], 48000, false).unwrap();
    assert!(render.iter().any(|f| f[0].abs() > 0.001));
    let file = root.join("exports/master.wav");
    audio::write_wav24(&file, &render, 48000).unwrap();
    let check = hound::WavReader::open(&file).unwrap();
    assert_eq!(check.spec().bits_per_sample, 24);
    assert_eq!(check.spec().sample_rate, 48000);
    assert!(check.duration() > 20000);
    reopened.restore(1).unwrap();
    assert_eq!(reopened.music.midi[0].notes[0].pitch, first);
    assert_eq!(reopened.music.neural_mode, "Disabled");
}
#[test]
fn audio_clips_fades_splits_and_gain_preserve_original() {
    let dir = tempfile::tempdir().unwrap();
    let (root, mut p) = project::create(dir.path(), "audio", 48000).unwrap();
    let source = dir.path().join("original.wav");
    let frames = vec![[0.25, 0.25]; 48000];
    audio::write_wav24(&source, &frames, 48000).unwrap();
    let hash = audio::hash(&source).unwrap();
    let mut sources = BTreeMap::new();
    project::import(&root, &mut p, &mut sources, &[source.clone()]).unwrap();
    let tid = p.tracks[0].id.clone();
    p.music.clips.insert(
        tid.clone(),
        vec![AudioClip {
            id: id(),
            start: 0.5,
            offset: 0.,
            length: 0.5,
            gain: -6.,
            fade_in: 0.1,
            fade_out: 0.1,
                    muted: false,
        }],
    );
    materialize_clips(&root, &mut p, &mut sources).unwrap();
    let a = &sources[&tid];
    assert_eq!(a.frame(1), [0., 0.]);
    assert!(a.frame(26000)[0] > 0.01 && a.frame(26000)[0] < 0.126);
    assert!(a.frame(47500)[0] < 0.02);
    assert_eq!(audio::hash(&source).unwrap(), hash);
    project::save(&root, &p).unwrap();
    let (_, q, s) = project::open(&root).unwrap();
    assert_eq!(q.music.clips[&tid], p.music.clips[&tid]);
    assert_eq!(s[&tid].frame(1), [0., 0.]);
}
#[test]
fn recovery_retains_music_after_corrupt_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let (root, mut p) = project::create(dir.path(), "recover", 48000).unwrap();
    p.music.bpm = 129.;
    project::save(&root, &p).unwrap();
    p.music.bpm = 137.;
    project::save(&root, &p).unwrap();
    std::fs::write(root.join("project.json"), b"{broken").unwrap();
    let (_, q, _) = project::open(&root).unwrap();
    assert_eq!(q.music.bpm, 129.);
    assert!(root.join("cache/recovery.json").exists());
}
#[test]
fn invalid_notes_are_rejected_before_render() {
    let mut m = MusicState::default();
    m.midi.push(track("bass"));
    m.midi[0].notes[0].beat = f64::NAN;
    assert!(validate(&m).is_err());
    m.midi[0].notes[0].beat = 0.;
    m.midi[0].notes[0].length = -1.;
    assert!(validate(&m).is_err());
}

// This proves the original failing Win32 operation independently of the DAW,
// then exercises publication through the same path used by real MIDI edits.
#[cfg(windows)]
#[test]
fn windows_readonly_sync_reproduces_access_denied_and_writable_publication_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("readonly-handle.wav");
    std::fs::write(&probe, b"flush probe").unwrap();
    let readonly = std::fs::File::open(&probe).unwrap();
    let error = readonly.sync_all().unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
    drop(readonly);
    {
        let (root, mut p) = project::create(dir.path(), "Writable handles", 48000).unwrap();
        let mut sources = BTreeMap::new();
        p.music.midi.push(track("piano"));
        materialize_midi(&root, &mut p, &mut sources).unwrap();
        project::save(&root, &p).unwrap();
        let (_, reopened, audio) = project::open(&root).unwrap();
        assert_eq!(reopened.music.midi, p.music.midi);
        assert!(audio.values().any(|a| a.frame(1024)[0].abs() > 0.001));
    }
    dir.close().unwrap();
}

#[test]
fn repeated_midi_and_clip_edits_release_temporary_files_and_preserve_sources() {
    let dir = tempfile::tempdir().unwrap();
    {
        let (root, mut p) = project::create(dir.path(), "Repeated edits ação", 48000).unwrap();
        let original = dir.path().join("original.wav");
        audio::write_wav24(&original, &vec![[0.25, -0.25]; 4800], 48000).unwrap();
        let hash = audio::hash(&original).unwrap();
        let mut sources = BTreeMap::new();
        project::import(&root, &mut p, &mut sources, &[original.clone()]).unwrap();
        let tid = p.tracks[0].id.clone();
        let preserved = std::fs::read(root.join(&p.tracks[0].file)).unwrap();
        p.music.midi.push(track("lead"));
        for pitch in [62, 65, 69, 62] {
            p.music.midi[0].notes[0].pitch = pitch;
            materialize_midi(&root, &mut p, &mut sources).unwrap();
            p.music.clips.insert(
                tid.clone(),
                vec![AudioClip {
                    id: id(),
                    start: 0.025,
                    offset: 0.0,
                    length: 0.075,
                    gain: -6.0,
                    fade_in: 0.01,
                    fade_out: 0.01,
                    muted: false,
                }],
            );
            materialize_clips(&root, &mut p, &mut sources).unwrap();
            project::save(&root, &p).unwrap();
            let (_, reopened, restored) = project::open(&root).unwrap();
            assert_eq!(reopened.music.midi, p.music.midi);
            assert_eq!(reopened.music.clips, p.music.clips);
            assert_eq!(restored[&tid].frame(0), [0.0, 0.0]);
            assert_eq!(audio::hash(&original).unwrap(), hash);
            assert_eq!(
                std::fs::read(root.join(&p.tracks[0].file)).unwrap(),
                preserved
            );
        }
        for folder in ["audio", "cache"] {
            assert!(std::fs::read_dir(root.join(folder)).unwrap().all(|entry| {
                entry
                    .unwrap()
                    .path()
                    .extension()
                    .is_none_or(|e| e != "part")
            }));
        }
    }
    dir.close().unwrap();
}
