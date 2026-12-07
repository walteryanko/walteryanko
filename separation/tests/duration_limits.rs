//! Real PCM decoding at the ten-minute admission boundary; no model required.
mod support;
use support::silence;
use stempilot_separation::{decode_input, INPUT_PCM_BUDGET};


#[test]
fn ten_minutes_mono_stereo_44100_48000_are_not_truncated() {
    let dir = tempfile::tempdir().unwrap();
    for sr in [44_100u32, 48_000] {
        for channels in [1u16, 2] {
            let path = dir.path().join("ten-minutes.wav");
            silence(&path, sr, channels, sr * 600);
            let a = decode_input(&path).unwrap();
            assert_eq!(a.sr, sr);
            assert_eq!(a.channels, channels as usize);
            assert_eq!(a.frames(), sr as usize * 600);
            assert_eq!(a.duration(), 600.0);
            assert_eq!(a.bytes(), sr as usize * 600 * channels as usize * 4);
            assert!(a.bytes() <= INPUT_PCM_BUDGET);
            assert!(a.samples.iter().all(|s| *s == 0.0));
        }
    }
}

#[test]
fn one_frame_over_ten_minutes_is_rejected_for_all_supported_formats() {
    let dir = tempfile::tempdir().unwrap();
    for sr in [44_100u32, 48_000] {
        for channels in [1u16, 2] {
            let path = dir.path().join("over-limit.wav");
            silence(&path, sr, channels, sr * 600 + 1);
            let err = decode_input(&path).err().unwrap();
            assert!(err.contains("10 minutos"), "{err}");
        }
    }
}

#[test]
fn high_rate_input_still_obeys_the_bounded_pcm_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large-high-rate.wav");
    silence(&path, 192_000, 2, 192_000 * 600);
    assert!(decode_input(&path).err().unwrap().contains("memória"));
}
