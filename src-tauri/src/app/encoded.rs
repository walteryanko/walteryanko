//! Export through the existing DSP/WAV graph and bundled CPU-only codecs.
use super::*;
pub(super) fn export(shared: &Shared, s: &Session, data: &Value) -> Result<Value> {
    let format = required_str(data, "format")?;
    if !["flac", "mp3"].contains(&format) {
        return Err("Escolha FLAC ou MP3".into());
    }
    let codec = if cfg!(windows) {
        shared.resources.join("runtime/ffmpeg/ffmpeg.exe")
    } else {
        PathBuf::from("/usr/bin/ffmpeg")
    };
    if !codec.is_file() {
        return Err("Codec ausente no pacote; reinstale o pacote completo".into());
    }
    let exports = project::private_dir(&s.root, "exports")?;
    let name = data["name"].as_str().unwrap_or(&s.project.name);
    let sr = u32::try_from(
        data["sample_rate"]
            .as_u64()
            .unwrap_or(s.project.sample_rate as u64),
    )
    .map_err(|_| "Sample rate inválido")?;
    let (wav, wav_report, _) = stempilot_core::master_export::export_controlled(
        &s.root,
        &s.project,
        &s.audios,
        &stempilot_core::master_export::ExportOptions {
            name: format!("{name} codec source"),
            sample_rate: sr,
            format: "pcm24".into(),
            dither: true,
            mode: "master".into(),
        },
        &mut || shared.jobs.cancelled(),
        &mut |done, total, unit| shared.jobs.progress(done, Some(total), unit),
    )?;
    let path = exports.join(format!("{}-{}.{}", project::safe_name(name), id(), format));
    let report = path.with_extension(format!("{format}-report.json"));
    let mut published = false;
    let result = (|| {
        shared.jobs.progress(0, None, "codec verification");
        let receipt =
            stempilot_core::encoded_export::encode_wav(&codec, &wav, &path, format, &mut || {
                shared.jobs.cancelled()
            })?;
        published = true;
        project::atomic_json(&report, &receipt)?;
        Ok(json!({"path":path,"report":report,"receipt":receipt}))
    })();
    let _ = fs::remove_file(&wav);
    let _ = fs::remove_file(&wav_report);
    if result.is_err() && published {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&report);
    }
    result
}
