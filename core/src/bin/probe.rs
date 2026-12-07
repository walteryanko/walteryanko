use stempilot_core::{analysis, audio, Result};
fn main() -> Result<()> {
    for argument in std::env::args().skip(1) {
        let path = std::path::Path::new(&argument);
        let audio = audio::decode(path, 256 * 1024 * 1024)?;
        let metrics = analysis::analyze(&audio);
        println!(
            "{}",
            serde_json::json!({"file":path.file_name().unwrap_or_default().to_string_lossy(),"frames":audio.frames(),"sample_rate":audio.sr,"channels":audio.channels,"duration":audio.duration(),"peak_dbfs":metrics.peak_dbfs,"rms_dbfs":metrics.rms_dbfs})
        );
    }
    Ok(())
}
