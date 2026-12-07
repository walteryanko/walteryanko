//! Regression for a valid zero-bit MPEG-1 granule/channel at the main-data end.
//! Fixtures contain generated silence only; no user music is distributed.
use std::path::{Path, PathBuf};
use stempilot_core::audio::{self, Audio};

const FRAMES: usize = 4 * 1152;
const CHANNELS: usize = 2;
const PCM_BYTES: usize = FRAMES * CHANNELS * std::mem::size_of::<f32>();

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn assert_aligned_silence(audio: &Audio) {
    assert_eq!(audio.sr, 44100);
    assert_eq!(audio.channels, CHANNELS);
    assert_eq!(audio.frames(), FRAMES, "No MPEG frames may be skipped");
    assert_eq!(audio.samples.len(), FRAMES * CHANNELS);
    assert!(audio.samples.iter().all(|sample| *sample == 0.0));
}

#[test]
fn empty_final_granule_decodes_all_frames_without_concealment() {
    let path = fixture("zero-length-final-granule.mp3");
    let before = std::fs::read(&path).unwrap();
    let decoded = audio::decode(&path, PCM_BYTES).expect("Valid silent granule at EOF");
    assert_aligned_silence(&decoded);
    assert_eq!(std::fs::read(&path).unwrap(), before, "Import is non-destructive");
}

#[test]
fn nonempty_final_granule_with_missing_bits_is_still_rejected() {
    let result = audio::decode(&fixture("invalid-nonempty-final-granule.mp3"), PCM_BYTES);
    assert!(result.is_err(), "A nonempty channel cannot read beyond EOF");
}

#[test]
fn valid_mp3_still_obeys_decoded_memory_budget() {
    let result = audio::decode(&fixture("zero-length-final-granule.mp3"), PCM_BYTES - 1);
    match result {
        Err(error) => assert!(
            error.contains("GiB") || error.contains("memória"),
            "Expected memory limit failure, got: {error}"
        ),
        Ok(_) => panic!("Decoded PCM must not exceed its budget, even by one byte"),
    }
}

#[test]
fn id3v1_trailer_preserves_exact_decoded_frame_count() {
    let source = fixture("zero-length-final-granule.mp3");
    let mut bytes = std::fs::read(&source).unwrap();
    let mut tag = [0u8; 128];
    tag[..3].copy_from_slice(b"TAG");
    tag[3..20].copy_from_slice(b"Synthetic silence");
    bytes.extend_from_slice(&tag);
    let file = tempfile::Builder::new().suffix(".mp3").tempfile().unwrap();
    std::fs::write(file.path(), bytes).unwrap();
    let with_tag = audio::decode(file.path(), PCM_BYTES).expect("ID3v1 is metadata, not PCM");
    let without_tag = audio::decode(&source, PCM_BYTES).unwrap();
    assert_aligned_silence(&with_tag);
    assert_eq!(*with_tag.samples, *without_tag.samples);
}
