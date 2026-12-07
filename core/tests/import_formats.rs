use std::{collections::BTreeMap, path::Path};
use stempilot_core::{audio, project};

fn reference(frame: usize, channel: usize) -> f64 {
    if !(3107..19883).contains(&frame) { return 0.0; }
    let period = [109_i32, 197][channel];
    let phase = (frame as i32 - 3107) % period;
    let triangle = 4 * phase.min(period - phase) - period;
    (triangle * (20 + (frame as i32 / 811) % 49)) as f64 / 32768.0
}

fn check_file(name: &str, lossless: bool) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import-formats").join(name);
    let scratch = tempfile::tempdir().unwrap();
    let (root, mut session) = project::create(scratch.path(), "Import test", 48000).unwrap();
    let original = audio::hash(&source).unwrap();
    let mut assets = BTreeMap::new();
    project::import(&root, &mut session, &mut assets, &[source.clone()]).unwrap();
    project::save(&root, &session).unwrap();
    let (_, restored, streams) = project::open(&root).unwrap();
    let track = &restored.tracks[0];
    assert_eq!(track.sha256, original);
    assert_eq!(audio::hash(&source).unwrap(), original);
    let pcm = &streams[&track.id];
    let frames = pcm.frames();
    assert_eq!((pcm.sr, pcm.channels), (48000, 2));
    let mut error = 0.0;
    let mut energy = 0.0;
    let mut max_error = 0.0_f64;
    for i in 0..24000 {
        let output = pcm.frame(i);
        for (channel, value) in output.iter().enumerate() {
            let target = reference(i, channel);
            let difference = value - target;
            max_error = max_error.max(difference.abs());
            error += difference * difference;
            energy += target * target;
        }
    }
    let snr = 10.0 * (energy / error.max(1e-30)).log10();
    println!("{name} frames={frames} snr_db={snr:.2} max_error={max_error:.8}");
    assert_eq!(frames, 24000, "incorrect clip length: {name}");
    if lossless { assert_eq!(max_error, 0.0); } else { assert!(snr > 22.0, "{name}: displaced or degraded samples: {snr} dB"); }
}
#[test] fn album_lossless_m4a() { check_file("lossless.m4a", true); }
#[test] fn core_audio_pcm() { check_file("linear.caf", true); }
#[test] fn ogg_vorbis() { check_file("vorbis.ogg", false); }
#[test]
fn aac_lc_is_declined_without_modifying_the_session() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import-formats/aac-lc.m4a");
    let scratch = tempfile::tempdir().unwrap();
    let (root, mut session) = project::create(scratch.path(), "AAC", 48000).unwrap();
    let original = audio::hash(&source).unwrap();
    let mut assets = BTreeMap::new();
    let error = project::import(&root, &mut session, &mut assets, &[source.clone()]).unwrap_err();
    assert!(error.contains("AAC"), "{error}");
    assert!(session.tracks.is_empty() && assets.is_empty());
    assert_eq!(audio::hash(&source).unwrap(), original);
}

#[test]
fn bounded_decode_and_bad_input_remain_errors() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import-formats/lossless.m4a");
    assert!(audio::decode(&file, 1024).is_err());
    let bad = tempfile::Builder::new().suffix(".ogg").tempfile().unwrap();
    assert!(audio::decode(bad.path(), 1024 * 1024).is_err());
}
