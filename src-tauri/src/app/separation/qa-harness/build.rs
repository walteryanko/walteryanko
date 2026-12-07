// Headless tests exercise the actual original-master helper. Reuse constants
// verbatim without linking Tauri/WASAPI or recompiling the unrelated neural model.
use std::{env, fs, path::PathBuf};
fn main() {
    let source = PathBuf::from("../../../../../separation/src/lib.rs");
    println!("cargo:rerun-if-changed={}", source.display());
    let code = fs::read_to_string(source).expect("read pinned model metadata");
    let constants: String = code
        .lines()
        .filter(|line| {
            [
                "pub const MODEL_NAME:",
                "pub const MODEL_SHA256:",
            ]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        constants.lines().count(),
        2,
        "model metadata contract changed"
    );
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("model_metadata.rs"),
        constants,
    )
    .unwrap();
}
