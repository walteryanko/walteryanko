//! Actual model inference benchmark. Run through scripts/separation-bench.py for RSS/CPU sampling.
use std::{path::PathBuf, time::Instant};
fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    assert!(a.len() >= 5, "benchmark MODEL INPUT NEW_OUTPUT REPORT_JSON");
    let out = PathBuf::from(&a[3]);
    std::fs::create_dir(&out).expect("output must be new");
    let start = Instant::now();
    let mut last = -1;
    let mode = match std::env::var("STEMPILOT_BENCH_MODE").as_deref() {
        Ok("fast") => stempilot_separation::Mode::Fast,
        Ok("hq") => stempilot_separation::Mode::Hq,
        _ => stempilot_separation::Mode::Auto,
    };
    let kernel = match std::env::var("STEMPILOT_BENCH_KERNEL").as_deref() {
        Ok("portable") => stempilot_separation::kernel::KernelChoice::Portable,
        _ => stempilot_separation::kernel::KernelChoice::Auto,
    };
    let options = stempilot_separation::Options {
        mode,
        kernel,
        workers: std::env::var("STEMPILOT_BENCH_WORKERS")
            .ok()
            .and_then(|s| s.parse().ok()),
        ..Default::default()
    };
    let (paths, mut report) = stempilot_separation::separate_with_options(
        &PathBuf::from(&a[2]),
        &PathBuf::from(&a[1]),
        &out,
        &options,
        |event| {
            let p = event.fraction.unwrap_or(0.);
            let pct = (p * 100.) as i32;
            if pct != last {
                eprintln!("PROGRESS {pct}% {:.2}s", start.elapsed().as_secs_f64());
                last = pct;
            }
            false
        },
    )
    .expect("separation failed");
    let analysis = Instant::now();
    let mut metrics = vec![];
    for path in paths {
        let audio = stempilot_core::audio::decode(&path, 256 * 1024 * 1024).unwrap();
        metrics.push(stempilot_core::analysis::analyze(&audio));
    }
    report.analysis_ms = Some(analysis.elapsed().as_secs_f64() * 1000.);
    let value = serde_json::json!({"separation": report, "hardware":stempilot_separation::hardware::detect(),
        "app_version":env!("CARGO_PKG_VERSION"),"blas_threads":0,"external_blas":false,"analysis_includes_stem_decode": true,
        "end_to_end_seconds": start.elapsed().as_secs_f64(), "stems": metrics});
    std::fs::write(&a[4], serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    println!("{}", value);
}
