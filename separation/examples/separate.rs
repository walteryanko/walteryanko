use std::{path::PathBuf, time::Instant};
fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    assert!(a.len() == 4, "usage: separate MODEL INPUT OUTPUT");
    let output = PathBuf::from(&a[3]);
    std::fs::create_dir_all(&output).unwrap();
    let start = Instant::now();
    let mut last = -1;
    let result = stempilot_separation::separate(
        &PathBuf::from(&a[2]),
        &PathBuf::from(&a[1]),
        &output,
        |progress| {
            let p = (progress * 100.0) as i32;
            if p != last {
                eprintln!("PROGRESS {p}% {:.1}s", start.elapsed().as_secs_f64());
                last = p;
            }
            false
        },
    );
    match result {
        Ok(paths) => println!(
            "SUCCESS {} files {:.2}s",
            paths.len(),
            start.elapsed().as_secs_f64()
        ),
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1);
        }
    }
}
