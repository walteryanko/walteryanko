//! Background/offline diagnostic; prints measured values, not audio or credentials.
use stempilot_core::{audio, loudness};
fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: measure_loudness path.wav");
    let audio =
        audio::decode(std::path::Path::new(&path), 1024 * 1024 * 1024).expect("decode failed");
    let metrics = loudness::analyze(&audio).expect("measurement failed");
    println!("{}", serde_json::to_string_pretty(&metrics).unwrap());
}
