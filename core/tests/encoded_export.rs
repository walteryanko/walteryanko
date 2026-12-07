use std::path::PathBuf;
use stempilot_core::{audio, encoded_export};

fn codec() -> PathBuf {
    if let Some(path)=std::env::var_os("YCS_TEST_FFMPEG"){return PathBuf::from(path);}
    if cfg!(windows) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("runtime/ffmpeg/ffmpeg.exe")
    } else {
        PathBuf::from("/usr/bin/ffmpeg")
    }
}
fn source(dir: &std::path::Path, sr: u32) -> PathBuf {
    let p = dir.join("source ação.wav");
    let samples: Vec<_> = (0..sr)
        .map(|i| {
            let x = (i as f32 * std::f32::consts::TAU * 440.0 / sr as f32).sin() * 0.2;
            [x, -x * 0.5]
        })
        .collect();
    audio::write_wav24(&p, &samples, sr).unwrap();
    p
}
#[test]
fn flac_preserves_every_pcm24_sample_at_both_project_rates() {
    let dir = tempfile::tempdir().unwrap();
    for sr in [44100, 48000] {
        let input = source(dir.path(), sr);
        let before = audio::hash(&input).unwrap();
        let out = dir.path().join(format!("verified-{sr}.flac"));
        let r = encoded_export::encode_wav(&codec(), &input, &out, "flac", &mut || false).unwrap();
        assert!(r.lossless_pcm_match);
        assert_eq!(r.decoded_frames, sr as u64);
        assert_eq!(r.file_sha256, audio::hash(&out).unwrap());
        assert_eq!(before, audio::hash(&input).unwrap());
    }
    dir.close().unwrap();
}
#[test]
fn mp3_is_real_decodable_audio_with_preserved_duration_and_source() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 48000);
    let before = audio::hash(&input).unwrap();
    let out = dir.path().join("verified.mp3");
    let r = encoded_export::encode_wav(&codec(), &input, &out, "mp3", &mut || false).unwrap();
    assert!(r.lossy);
    assert_eq!(r.bitrate_kbps, Some(192));
    assert!(r.decoded_frames.abs_diff(48000) <= 2304);
    assert!(std::fs::metadata(&out).unwrap().len() > 1000);
    assert_eq!(before, audio::hash(&input).unwrap());
    dir.close().unwrap();
}
#[test]
fn cancellation_and_codec_failure_publish_nothing_and_keep_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 48000);
    let before = audio::hash(&input).unwrap();
    let out = dir.path().join("output.flac");
    assert!(encoded_export::encode_wav(&codec(), &input, &out, "flac", &mut || true).is_err());
    assert!(!out.exists());
    assert!(encoded_export::encode_wav(
        &dir.path().join("missing-codec"),
        &input,
        &out,
        "flac",
        &mut || false
    )
    .is_err());
    assert!(!out.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    std::fs::write(&out, b"preserve existing export").unwrap();
    assert!(encoded_export::encode_wav(&codec(), &input, &out, "flac", &mut || false).is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"preserve existing export");
    assert_eq!(before, audio::hash(&input).unwrap());
    dir.close().unwrap();
}
