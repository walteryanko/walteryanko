use std::collections::BTreeMap;
use stempilot_core::{
    audio::{self, Audio},
    console::*,
    dsp, project, *,
};
fn fixture() -> (Mix, BTreeMap<String, Audio>, String, String) {
    let (a, b) = (id(), id());
    let mut mix = Mix::default();
    mix.master = 0.;
    mix.tracks.insert(a.clone(), Processing::default());
    mix.tracks.insert(b.clone(), Processing::default());
    let sources = BTreeMap::from([
        (
            a.clone(),
            Audio::from_stereo(vec![[0.1, 0.1]; 48000], 48000),
        ),
        (
            b.clone(),
            Audio::from_stereo(vec![[0.2, 0.2]; 48000], 48000),
        ),
    ]);
    (mix, sources, a, b)
}
fn sample(mix: &Mix, sources: &BTreeMap<String, Audio>, at: usize) -> [f32; 2] {
    let mut r = dsp::Renderer::new(sources, mix, &[], 48000).unwrap();
    r.seek(at);
    r.next_frame()
}
fn close(a: f32, b: f64) {
    assert!((a as f64 - b).abs() < 2e-6, "{a} != {b}");
}
#[test]
fn neutral_console_nulls_against_legacy_with_room_pan_bus_and_dynamics() {
    let (mut m, s, a, b) = fixture();
    m.tracks.get_mut(&a).unwrap().pan = -0.35;
    m.tracks.get_mut(&b).unwrap().send = 0.4;
    m.tracks.get_mut(&b).unwrap().compressor.enabled = true;
    m.buses.get_mut("music_bus").unwrap().gain = -3.;
    let old = dsp::render(&s, &m, &[], 48000, true).unwrap();
    m.console.channels.insert(a, Channel::default());
    let new = dsp::render(&s, &m, &[], 48000, true).unwrap();
    assert_eq!(old, new, "neutral routing must cancel sample for sample");
}
#[test]
fn nested_buses_sends_and_phase_have_analytical_gain() {
    let (mut m, s, a, b) = fixture();
    m.console.buses.insert(
        "bus:child".into(),
        BusStrip {
            output: "bus:parent".into(),
            gain_db: -6.,
            ..Default::default()
        },
    );
    m.console.buses.insert(
        "bus:parent".into(),
        BusStrip {
            gain_db: -3.,
            ..Default::default()
        },
    );
    m.console.channels.insert(
        a,
        Channel {
            phase_invert: true,
            trim_db: 6.,
            output: Some("bus:child".into()),
            ..Default::default()
        },
    );
    m.console.channels.insert(
        b,
        Channel {
            output: Some("bus:child".into()),
            ..Default::default()
        },
    );
    close(sample(&m, &s, 0)[0], (-0.1 * amp(6.) + 0.2) * amp(-9.));
}
#[test]
fn pre_and_post_fader_sends_are_distinct_and_mute_solo_apply_to_both() {
    let (mut m, s, a, b) = fixture();
    m.tracks.get_mut(&b).unwrap().mute = true;
    m.console.buses.insert(
        "bus:muted".into(),
        BusStrip {
            mute: true,
            ..Default::default()
        },
    );
    let c = Channel {
        output: Some("bus:muted".into()),
        fader_db: -12.,
        sends: vec![Send {
            target: "master".into(),
            level_db: -6.,
            pre_fader: true,
            enabled: true,
        }],
        ..Default::default()
    };
    m.console.channels.insert(a.clone(), c);
    close(sample(&m, &s, 0)[0], 0.1 * amp(-6.));
    let mut action = plan::action(&a, "gain", "gain", -3., "Legacy section gain");
    action.start = Some(0.); action.end = Some(1.);
    let mut renderer = dsp::Renderer::new(&s, &m, &[action], 48000).unwrap();
    renderer.seek(24000);
    close(renderer.next_frame()[0], 0.1 * amp(-9.));
    m.console.channels.get_mut(&a).unwrap().sends[0].pre_fader = false;
    close(sample(&m, &s, 0)[0], 0.1 * amp(-18.));
    m.tracks.get_mut(&a).unwrap().mute = true;
    assert_eq!(sample(&m, &s, 0), [0., 0.]);
    m.tracks.get_mut(&a).unwrap().mute = false;
    m.tracks.get_mut(&b).unwrap().solo = true;
    assert_eq!(sample(&m, &s, 0), [0., 0.]);
}
#[test]
fn continuous_automation_uses_timeline_seconds_and_db_interpolation() {
    let (mut m, s, a, b) = fixture();
    m.tracks.get_mut(&b).unwrap().mute = true;
    m.console.channels.insert(
        a.clone(),
        Channel {
            lanes: vec![Lane {
                parameter: "fader_db".into(),
                enabled: true,
                points: vec![
                    Point {
                        time: 0.,
                        value: -12.,
                    },
                    Point {
                        time: 1.,
                        value: 0.,
                    },
                ],
            }],
            ..Default::default()
        },
    );
    close(sample(&m, &s, 24000)[0], 0.1 * amp(-6.));
    let mut r = dsp::Renderer::new(&s, &m, &[], 48000).unwrap();
    let frames = dsp::render(&s, &m, &[], 48000, false).unwrap();
    for block in frames.chunks(127) {
        for f in block {
            assert_eq!(*f, r.next_frame());
        }
    }
    assert!(frames
        .windows(2)
        .all(|w| (w[1][0] - w[0][0]).abs() < 0.00001));
    m.console.channels.get_mut(&a).unwrap().read = false;
    close(sample(&m, &s, 24000)[0], 0.1);
}
#[test]
fn pan_send_and_bus_automation_reach_render_and_meter() {
    let (mut m, s, a, b) = fixture();
    m.tracks.get_mut(&b).unwrap().mute = true;
    m.console.buses.insert(
        "bus:return".into(),
        BusStrip {
            lanes: vec![Lane {
                parameter: "fader_db".into(),
                enabled: true,
                points: vec![Point {
                    time: 0.,
                    value: -6.,
                }],
            }],
            ..Default::default()
        },
    );
    m.console.channels.insert(
        a,
        Channel {
            output: Some("master".into()),
            lanes: vec![
                Lane {
                    parameter: "pan".into(),
                    enabled: true,
                    points: vec![Point {
                        time: 0.,
                        value: 1.,
                    }],
                },
                Lane {
                    parameter: "send:0".into(),
                    enabled: true,
                    points: vec![Point {
                        time: 0.,
                        value: -6.,
                    }],
                },
            ],
            sends: vec![Send {
                target: "bus:return".into(),
                level_db: -120.,
                pre_fader: true,
                enabled: true,
            }],
            ..Default::default()
        },
    );
    let mut r = dsp::Renderer::new(&s, &m, &[], 48000).unwrap();
    let f = r.next_frame();
    close(f[0], 0.1 * amp(-12.));
    close(f[1], 0.1 + 0.1 * amp(-12.));
    assert!(r.meters()["bus:return"] > -33.);
}
#[test]
fn hostile_graphs_and_curves_are_rejected_before_audio_or_snapshot() {
    let (mut m, _, a, _) = fixture();
    m.console.buses.insert(
        "bus:a".into(),
        BusStrip {
            output: "bus:b".into(),
            ..Default::default()
        },
    );
    m.console.buses.insert(
        "bus:b".into(),
        BusStrip {
            sends: vec![Send {
                target: "bus:a".into(),
                level_db: 0.,
                pre_fader: false,
                enabled: false,
            }],
            ..Default::default()
        },
    );
    assert!(validate(&m.console, &m.tracks)
        .unwrap_err()
        .contains("cíclico"));
    m.console.buses.clear();
    m.console.channels.insert(
        a.clone(),
        Channel {
            trim_db: f64::NAN,
            ..Default::default()
        },
    );
    assert!(validate(&m.console, &m.tracks).is_err());
    let c = m.console.channels.get_mut(&a).unwrap();
    c.trim_db = 0.;
    c.lanes.push(Lane {
        parameter: "pan".into(),
        enabled: true,
        points: vec![
            Point {
                time: 1.,
                value: 0.,
            },
            Point {
                time: 1.,
                value: 1.,
            },
        ],
    });
    assert!(validate(&m.console, &m.tracks).is_err());
    let mut p = Project::new("transaction", 48000);
    let before = serde_json::to_string(&p).unwrap();
    assert!(apply(&mut p, m.console).is_err());
    assert_eq!(before, serde_json::to_string(&p).unwrap());
}
#[test]
fn existing_session_without_console_defaults_to_exact_neutral() {
    let (m, _, _, _) = fixture();
    let mut json = serde_json::to_value(&m).unwrap();
    json.as_object_mut().unwrap().remove("console");
    let restored: Mix = serde_json::from_value(json).unwrap();
    assert_eq!(restored.console, Console::default());
}
#[test]
fn import_two_tracks_route_effect_automate_export_undo_redo_save_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (root, mut p) = project::create(dir.path(), "Console E2E", 48000).unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    audio::write_wav24(&a, &vec![[0.1, 0.1]; 4800], 48000).unwrap();
    audio::write_wav24(&b, &vec![[0.2, 0.2]; 4800], 48000).unwrap();
    let hashes = [audio::hash(&a).unwrap(), audio::hash(&b).unwrap()];
    let mut sources = BTreeMap::new();
    project::import(&root, &mut p, &mut sources, &[a.clone(), b.clone()]).unwrap();
    p.mix.tracks.get_mut(&p.tracks[0].id).unwrap().eq[4].enabled = true;
    p.mix.tracks.get_mut(&p.tracks[0].id).unwrap().eq[4].gain = -3.;
    p.snapshot("EQ", None);
    let baseline = dsp::render(&sources, &p.mix, &[], 48000, false).unwrap();
    let before_index = p.version_index;
    let mut c = Console::default();
    c.buses.insert(
        "bus:group".into(),
        BusStrip {
            gain_db: -3.,
            ..Default::default()
        },
    );
    for t in &p.tracks {
        c.channels.insert(
            t.id.clone(),
            Channel {
                output: Some("bus:group".into()),
                lanes: vec![Lane {
                    parameter: "fader_db".into(),
                    enabled: true,
                    points: vec![
                        Point {
                            time: 0.,
                            value: -12.,
                        },
                        Point {
                            time: 0.1,
                            value: 0.,
                        },
                    ],
                }],
                ..Default::default()
            },
        );
    }
    apply(&mut p, c.clone()).unwrap();
    let after_index = p.version_index;
    let rendered = dsp::render(&sources, &p.mix, &[], 48000, false).unwrap();
    assert_ne!(baseline, rendered);
    p.restore(before_index).unwrap();
    assert_eq!(
        dsp::render(&sources, &p.mix, &[], 48000, false).unwrap(),
        baseline
    );
    p.restore(after_index).unwrap();
    assert_eq!(
        dsp::render(&sources, &p.mix, &[], 48000, false).unwrap(),
        rendered
    );
    project::save(&root, &p).unwrap();
    let (_, reopened, sources) = project::open(&root).unwrap();
    assert_eq!(reopened.mix.console, c);
    assert_eq!(
        dsp::render(&sources, &reopened.mix, &[], 48000, false).unwrap(),
        rendered
    );
    let (wav, _) = project::export(&root, &reopened, &sources, "Console", 48000).unwrap();
    let decoded = audio::decode(&wav, 20_000_000).unwrap();
    assert!(decoded.frames() >= rendered.len());
    for (n, f) in rendered.iter().enumerate() {
        for ch in 0..2 {
            assert!((decoded.frame(n)[ch] - f[ch] as f64).abs() < 1e-6);
        }
    }
    assert_eq!(hashes, [audio::hash(&a).unwrap(), audio::hash(&b).unwrap()]);
}
