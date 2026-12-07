//! Exercise the production neural tuner without a UI. QA tooling only.
use std::path::PathBuf;
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(
        args.len(),
        4,
        "calibrate MODEL NEW_TEMP_DIRECTORY REPORT_JSON"
    );
    let result = stempilot_separation::engine::calibrate(
        &PathBuf::from(&args[1]),
        &PathBuf::from(&args[2]),
        |trial, total, event| {
            if event.phase != "separating" || event.completed_segments == event.total_segments {
                eprintln!("trial {}/{}: {}", trial + 1, total, event.phase);
            }
            false
        },
    )
    .expect("real neural calibration failed");
    let bytes = serde_json::to_vec_pretty(&result).unwrap();
    std::fs::write(&args[3], bytes).unwrap();
}
