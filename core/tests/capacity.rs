use std::sync::Arc;
use stempilot_core::{audio::{self, Audio}, project};

#[test]
fn pcm_accounting_includes_unused_capacity() {
    let mut samples = Vec::with_capacity(1000);
    samples.extend([0.0; 10]);
    let a = Audio { disk: None, samples: Arc::new(samples), channels: 1, sr: 48000 };
    assert_eq!(a.bytes(), 4000);
}
#[test]
fn stereo_flatten_reuses_allocation_and_preserves_channels() {
    let frames = vec![[0.1, -0.2], [0.3, -0.4]];
    let ptr = frames.as_ptr() as *const f32;
    let a = Audio::from_stereo(frames, 48000);
    assert_eq!(a.samples.as_ptr(), ptr);
    assert_eq!(a.samples.as_slice(), &[0.1, -0.2, 0.3, -0.4]);
}
#[test]
fn resampling_accounts_for_both_live_buffers() {
    let a = Audio { disk: None, samples: Arc::new(vec![0.0; 480]), channels: 1, sr: 48000 };
    assert!(audio::resample_with_budget(&a, 48000, a.bytes()).is_ok());
    assert!(audio::resample_with_budget(&a, 44100, a.bytes()).is_err());
    assert_eq!(audio::resample_with_budget(&a, 44100, 4000).unwrap().frames(), 441);
}
#[test]
fn longer_than_twenty_minutes_is_not_rejected_by_duration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.wav");
    let frames = 1201 * 8000;
    let mut w = hound::WavWriter::create(&path, hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).unwrap();
    for n in 0..frames { w.write_sample(if n == frames - 1 { 1000i16 } else { 0 }).unwrap(); }
    w.finalize().unwrap();
    let a = audio::decode(&path, frames * 4).unwrap();
    assert_eq!(a.frames(), frames);
    assert_eq!(a.bytes(), frames * 4);
    assert_eq!(a.duration(), 1201.0);
    assert!(a.samples[frames - 1] > 0.0);
    assert!(audio::decode(&path, frames * 4 - 1).is_err());
}
#[test]
fn aggregate_96_minutes_fits_import_master_and_export_with_reference_reserve() {
    // Allocation-free planning test; real stereo import/render is exercised by
    // the separately executed capacity_qa example.
    let sr = 48000usize;
    for (tracks, seconds) in [(8, 720), (12, 480)] {
        let sources = tracks * seconds * sr * 2 * 4;
        let render = (seconds + 7) * sr * 8 + 16 * 1024 * 1024;
        let export = (seconds + 7) * sr * 16 + 16 * 1024 * 1024;
        let reference = 256 * 1024 * 1024;
        assert_eq!(tracks * seconds, 96 * 60);
        assert!(sources + render + reference <= project::MEMORY_BUDGET);
        assert!(sources + export + reference <= project::MEMORY_BUDGET);
    }
}
