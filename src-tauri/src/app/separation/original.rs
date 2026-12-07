//! Read-only original-master persistence. No arbitrary manifest paths are trusted.
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use stempilot_core::{
    audio::{self, Audio},
    project,
    spectrum::MusicAnalysis,
    Result,
};

const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
const ORIGINAL_PCM_BUDGET: usize = stempilot_separation::INPUT_PCM_BUDGET;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Metadata {
    pub format_version: u32,
    pub relative_file: String,
    pub source_name: String,
    pub sha256: String,
    pub original_sample_rate: u32,
    pub original_channels: usize,
    pub analysis: MusicAnalysis,
    pub separation_model: String,
    pub model_sha256: String,
}

pub(crate) fn copy_and_analyze(input: &Path, root: &Path) -> Result<Metadata> {
    let ext = input
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !audio::IMPORT_EXTENSIONS.contains(&ext.as_str()) {
        return Err("Formato de áudio não suportado.".into());
    }
    if fs::metadata(input)
        .map_err(|_| "Música indisponível")?
        .len()
        > 512 * 1024 * 1024
    {
        return Err(
            "O arquivo de origem excede 512 MB. Use um WAV, FLAC ou MP3 de até 10 minutos.".into(),
        );
    }
    // Never process a file that can change underneath inference. Retain the exact
    // bytes used for analysis, separation and the ORIGINAL MASTER comparison.
    let sha256 = audio::hash(input)?;
    let relative_file = format!("audio/original-master.{ext}");
    let copy = root.join(&relative_file);
    if copy.exists() {
        return Err("O projeto já contém um master original.".into());
    }
    let staging = root
        .join("audio")
        .join(format!(".original-{}.tmp", stempilot_core::id()));
    copy_synced(input, &staging)?;
    if audio::hash(&staging)? != sha256 {
        return Err("A música mudou durante a cópia. Tente importar novamente.".into());
    }
    fs::rename(&staging, &copy).map_err(|_| "Falha ao concluir cópia do original")?;
    analyze_preserved(
        root,
        &relative_file,
        input
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref(),
        sha256,
    )
}

// Windows FlushFileBuffers requires a writable handle. Keep the handle that
// wrote the temporary file through sync_all, then close it before promotion.
// Creating our own staging file also avoids inheriting read-only source flags.
fn copy_synced(input: &Path, staging: &Path) -> Result<()> {
    let mut source = fs::File::open(input)
        .map_err(|_| "Não foi possível ler a música original")?;
    let mut destination = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(staging)
        .map_err(|_| "Não foi possível criar a cópia temporária no projeto")?;
    let result = std::io::copy(&mut source, &mut destination)
        .and_then(|_| destination.sync_all());
    drop(destination);
    if let Err(e) = result {
        // Only the temporary file created by this call is ours to remove.
        let _ = fs::remove_file(staging);
        return Err(format!(
            "Falha ao gravar a cópia no projeto ({:?}; código {:?}). Verifique espaço e acesso à pasta.",
            e.kind(), e.raw_os_error()
        ));
    }
    Ok(())
}

// A fully copied original survives a crash before its analysis/metadata commit.
// Unfinished .tmp copies are never accepted as original audio.
pub(crate) fn recover_or_copy(input: Option<&Path>, root: &Path) -> Result<Metadata> {
    let files: Vec<_> = audio::IMPORT_EXTENSIONS
        .iter()
        .map(|e| format!("audio/original-master.{e}"))
        .filter(|f| root.join(f).is_file())
        .collect();
    match files.as_slice() {
        [file] => {
            let path = project::safe_audio(root, file)?;
            analyze_preserved(root, file, "Original preservado", audio::hash(&path)?)
        }
        [] => copy_and_analyze(
            input.ok_or("Selecione novamente a música para retomar a cópia inicial")?,
            root,
        ),
        _ => Err("Mais de um original preservado; restaure o projeto antes de retomar".into()),
    }
}
fn analyze_preserved(
    root: &Path,
    relative_file: &str,
    source_name: &str,
    sha256: String,
) -> Result<Metadata> {
    let copy = project::safe_audio(root, relative_file)?;
    let raw = stempilot_separation::decode_input(&copy)?;
    let metadata = Metadata {
        format_version: 1,
        relative_file: relative_file.into(),
        source_name: source_name.chars().take(512).collect(),
        sha256,
        original_sample_rate: raw.sr,
        original_channels: raw.channels,
        analysis: stempilot_core::spectrum::analyze_music(&raw),
        separation_model: stempilot_separation::MODEL_NAME.into(),
        model_sha256: stempilot_separation::MODEL_SHA256.into(),
    };
    fs::create_dir_all(root.join("separation"))
        .map_err(|_| "Não foi possível criar o cache de separação")?;
    project::atomic_json(&root.join("separation/original.json"), &metadata)?;
    Ok(metadata)
}

fn validate_path(relative_file: &str, sha256: &str) -> Result<()> {
    let allowed = audio::IMPORT_EXTENSIONS;
    if !allowed
        .iter()
        .any(|ext| relative_file == format!("audio/original-master.{ext}"))
        || sha256.len() != 64
        || !sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Manifesto do master original inválido.".into());
    }
    Ok(())
}

pub(crate) fn read(root: &Path) -> Result<Option<Metadata>> {
    let path = root.join("separation/original.json");
    let file = match fs::metadata(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Não foi possível ler o manifesto do master original.".into()),
    };
    if file.len() > MAX_MANIFEST_BYTES {
        return Err("Manifesto do master original excede o limite.".into());
    }
    let data: Metadata =
        serde_json::from_slice(&fs::read(path).map_err(|_| "Master original indisponível")?)
            .map_err(|_| "Manifesto do master original corrompido")?;
    validate_path(&data.relative_file, &data.sha256)?;
    if data.format_version != 1
        || !(8_000..=192_000).contains(&data.original_sample_rate)
        || !(1..=2).contains(&data.original_channels)
        || !data.analysis.duration_seconds.is_finite()
        || data.analysis.duration_seconds <= 0.0
        || data.analysis.duration_seconds > stempilot_separation::MAX_SECONDS
    {
        return Err("Metadados do master original inválidos.".into());
    }
    Ok(Some(data))
}

pub(super) fn load(root: &Path, sample_rate: u32, remaining_budget: usize) -> Result<Audio> {
    if ![44_100, 48_000].contains(&sample_rate) {
        return Err("Sample rate do projeto inválido".into());
    }
    let meta = read(root)?.ok_or("Este projeto não possui um master original preservado.")?;
    let file = root
        .join(&meta.relative_file)
        .canonicalize()
        .map_err(|_| "O master original desapareceu da pasta audio.")?;
    let audio_root = root
        .join("audio")
        .canonicalize()
        .map_err(|_| "Pasta audio ausente")?;
    if file.parent() != Some(audio_root.as_path()) {
        return Err("Master original referencia um arquivo fora da pasta autorizada.".into());
    }
    if audio::hash(&file)? != meta.sha256 {
        return Err("O master original foi alterado. Restaure a cópia original do projeto.".into());
    }
    let raw = audio::decode(&file, remaining_budget.min(ORIGINAL_PCM_BUDGET))?;
    let needed = (raw.frames() as f64 * sample_rate as f64 / raw.sr as f64).ceil() as usize
        * raw.channels
        * 4;
    if needed > remaining_budget {
        return Err("Memória insuficiente para comparar o master original.".into());
    }
    Ok(audio::resample(&raw, sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> Fixture {
        let root =
            std::env::temp_dir().join(format!("stempilot-original-qa-{}", stempilot_core::id()));
        fs::create_dir_all(root.join("project/audio")).unwrap();
        fs::create_dir_all(root.join("project/separation")).unwrap();
        let signal: Vec<[f32; 2]> = (0..2_205)
            .map(|i| {
                let x = (i as f32 * std::f32::consts::TAU * 440.0 / 44_100.0).sin() * 0.12;
                [x, x * 0.8]
            })
            .collect();
        audio::write_wav24(&root.join("synthetic.wav"), &signal, 44_100).unwrap();
        Fixture(root)
    }
    #[test]
    fn synced_copy_preserves_unicode_source_and_refuses_existing_staging() {
        let fixture = fixture();
        let source = fixture.0.join("Ô, Érica-v1.wav");
        fs::copy(fixture.0.join("synthetic.wav"), &source).unwrap();
        let before = fs::read(&source).unwrap();
        let staging = fixture.0.join("project/audio/.copy.tmp");
        copy_synced(&source, &staging).unwrap();
        assert_eq!(fs::read(&staging).unwrap(), before);
        assert!(copy_synced(&source, &staging).is_err());
        assert_eq!(fs::read(&staging).unwrap(), before);
        assert_eq!(fs::read(&source).unwrap(), before);
    }

    #[test]
    fn synced_copy_missing_source_does_not_touch_existing_destination() {
        let fixture = fixture();
        let staging = fixture.0.join("project/audio/.existing.tmp");
        fs::write(&staging, b"preserve me").unwrap();
        assert!(copy_synced(&fixture.0.join("missing.wav"), &staging).is_err());
        assert_eq!(fs::read(staging).unwrap(), b"preserve me");
    }

    #[test]
    fn manually_preserved_original_recovers_without_source_selection() {
        let fixture = fixture();
        let source = fixture.0.join("synthetic.wav");
        let root = fixture.0.join("project");
        fs::copy(&source, root.join("audio/original-master.wav")).unwrap();
        // A failed earlier attempt may leave an unrelated incomplete temp file.
        fs::write(root.join("audio/.original-interrupted.tmp"), b"partial").unwrap();
        let meta = recover_or_copy(None, &root).unwrap();
        assert_eq!(meta.sha256, audio::hash(&source).unwrap());
        assert_eq!(meta.relative_file, "audio/original-master.wav");
        assert!(read(&root).unwrap().is_some());
    }

    #[test]
    #[ignore = "Requires authorized local audio via STEMPILOT_ORIGINAL_QA_AUDIO"]
    fn authorized_audio_copy_analysis_and_recovery() {
        let source = std::path::PathBuf::from(
            std::env::var_os("STEMPILOT_ORIGINAL_QA_AUDIO").expect("Set local audio path"),
        );
        let fixture = fixture();
        let root = fixture.0.join("project");
        let before = audio::hash(&source).unwrap();
        let meta = copy_and_analyze(&source, &root).unwrap();
        assert_eq!(meta.sha256, before);
        assert_eq!(fs::read(&source).unwrap(), fs::read(root.join(&meta.relative_file)).unwrap());
        assert!(meta.analysis.duration_seconds > 0.);
        fs::remove_file(root.join("separation/original.json")).unwrap();
        let recovered = recover_or_copy(None, &root).unwrap();
        assert_eq!(recovered.sha256, before);
        assert_eq!(recovered.analysis.duration_seconds, meta.analysis.duration_seconds);
        assert_eq!(audio::hash(&source).unwrap(), before);
        println!("Authorized audio preserved and recovered: {} seconds, {} Hz, {} channels", meta.analysis.duration_seconds, meta.original_sample_rate, meta.original_channels);
    }

    #[cfg(windows)]
    #[test]
    fn windows_readonly_source_is_copied_and_synced_without_changing_source() {
        let fixture = fixture();
        let source = fixture.0.join("synthetic.wav");
        let original_permissions = fs::metadata(&source).unwrap().permissions();
        let mut readonly = original_permissions.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&source, readonly).unwrap();
        let staging = fixture.0.join("project/audio/.readonly.tmp");
        let result = copy_synced(&source, &staging);
        let still_readonly = fs::metadata(&source).unwrap().permissions().readonly();
        fs::set_permissions(&source, original_permissions).unwrap();
        result.unwrap();
        assert!(still_readonly);
        assert!(!fs::metadata(&staging).unwrap().permissions().readonly());
        assert_eq!(fs::read(&source).unwrap(), fs::read(staging).unwrap());
    }

    #[test]
    fn original_paths_and_hashes_are_closed() {
        let hash = "a".repeat(64);
        for file in ["audio/original-master.wav", "audio/original-master.mp3"] {
            assert!(validate_path(file, &hash).is_ok());
        }
        for file in [
            "../../Windows/System32",
            "audio/../original-master.wav",
            "/audio/original-master.wav",
            "audio/original-master.wav/other",
            "audio\\original-master.wav",
            "audio/other.wav",
        ] {
            assert!(validate_path(file, &hash).is_err(), "accepted {file}");
        }
        assert!(validate_path("audio/original-master.wav", &"z".repeat(64)).is_err());
        assert!(validate_path("audio/original-master.wav", "abc").is_err());
    }

    #[test]
    fn original_copy_roundtrip_hash_budget_and_tamper() {
        let fixture = fixture();
        let root = fixture.0.join("project");
        assert!(read(&root).unwrap().is_none());
        let source = fixture.0.join("synthetic.wav");
        let source_hash = audio::hash(&source).unwrap();
        let original = copy_and_analyze(&source, &root).unwrap();
        assert_eq!(original.sha256, source_hash);
        assert_eq!(read(&root).unwrap().unwrap().sha256, source_hash);
        let decoded = load(&root, 44_100, ORIGINAL_PCM_BUDGET).unwrap();
        assert_eq!(decoded.frames(), 2_205);
        assert_eq!(
            decoded.samples.as_ref(),
            audio::decode(&source, ORIGINAL_PCM_BUDGET)
                .unwrap()
                .samples
                .as_ref()
        );
        assert_eq!(
            load(&root, 48_000, ORIGINAL_PCM_BUDGET).unwrap().frames(),
            2_400
        );
        assert!(load(&root, 48_000, 10).is_err());
        assert!(load(&root, 0, ORIGINAL_PCM_BUDGET).is_err());
        assert!(copy_and_analyze(&source, &root).is_err());
        fs::write(root.join(&original.relative_file), b"modified source").unwrap();
        assert!(load(&root, 44_100, ORIGINAL_PCM_BUDGET)
            .err()
            .unwrap()
            .contains("alterado"));
        assert_eq!(
            audio::hash(&source).unwrap(),
            source_hash,
            "input was modified"
        );
    }

    #[test]
    fn original_analysis_recovers_after_copy_commit_without_overwriting_bytes() {
        let fixture = fixture();
        let root = fixture.0.join("project");
        let source = fixture.0.join("synthetic.wav");
        let copied = copy_and_analyze(&source, &root).unwrap();
        fs::remove_file(root.join("separation/original.json")).unwrap();
        let recovered = recover_or_copy(None, &root).unwrap();
        assert_eq!(copied.sha256, recovered.sha256);
        assert_eq!(audio::hash(&source).unwrap(), recovered.sha256);
    }

    #[test]
    fn original_manifest_rejects_traversal_corruption_and_oversize() {
        let fixture = fixture();
        let root = fixture.0.join("project");
        let original = copy_and_analyze(&fixture.0.join("synthetic.wav"), &root).unwrap();
        let mut value = serde_json::to_value(original).unwrap();
        let file = root.join("separation/original.json");
        value["relative_file"] = serde_json::json!("../../Windows/System32");
        project::atomic_json(&file, &value).unwrap();
        assert!(read(&root).is_err());
        fs::write(&file, b"{broken").unwrap();
        assert!(read(&root).is_err());
        fs::write(&file, vec![b' '; MAX_MANIFEST_BYTES as usize + 1]).unwrap();
        assert!(read(&root).is_err());
    }

    #[test]
    fn ten_minute_master_analysis_persistence_and_ab_reload() {
        use std::io::Write;
        let fixture = fixture();
        let root = fixture.0.join("project");
        let source = fixture.0.join("ten-minutes.wav");
        let frames = 48_000u32 * 600;
        let bytes = frames * 4;
        let mut file = fs::File::create(&source).unwrap();
        let mut header = Vec::new();
        header.extend(b"RIFF");
        header.extend((36 + bytes).to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16u32.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(2u16.to_le_bytes());
        header.extend(48_000u32.to_le_bytes());
        header.extend(192_000u32.to_le_bytes());
        header.extend(4u16.to_le_bytes());
        header.extend(16u16.to_le_bytes());
        header.extend(b"data");
        header.extend(bytes.to_le_bytes());
        file.write_all(&header).unwrap();
        file.set_len(44 + u64::from(bytes)).unwrap();
        drop(file);
        let before = audio::hash(&source).unwrap();
        let meta = copy_and_analyze(&source, &root).unwrap();
        assert_eq!(meta.analysis.duration_seconds, 600.0);
        assert_eq!(meta.sha256, before);
        let loaded = load(&root, 48_000, ORIGINAL_PCM_BUDGET).unwrap();
        assert_eq!(loaded.frames(), frames as usize);
        assert_eq!(loaded.channels, 2);
        drop(loaded);
        assert!(
            load(&root, 48_000, 160 * 1024 * 1024).is_err(),
            "Old budget is insufficient"
        );
        assert_eq!(audio::hash(&source).unwrap(), before);
        let mut value = serde_json::to_value(meta).unwrap();
        value["analysis"]["duration_seconds"] = serde_json::json!(600.0 + 1.0 / 48_000.0);
        project::atomic_json(&root.join("separation/original.json"), &value).unwrap();
        assert!(read(&root).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn original_rejects_audio_symlink_outside_project() {
        let fixture = fixture();
        let root = fixture.0.join("project");
        let source = fixture.0.join("synthetic.wav");
        let original = copy_and_analyze(&source, &root).unwrap();
        let stored = root.join(&original.relative_file);
        fs::remove_file(&stored).unwrap();
        std::os::unix::fs::symlink(source, stored).unwrap();
        assert!(load(&root, 44_100, ORIGINAL_PCM_BUDGET).is_err());
    }
}
