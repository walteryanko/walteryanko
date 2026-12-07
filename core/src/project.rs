use crate::{
    analysis,
    audio::{self, Audio},
    model::*,
    plan, Result,
};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub const MEMORY_BUDGET: usize = 3 * 1024 * 1024 * 1024;
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(80)
        .collect();
    if s.trim().is_empty() {
        "Untitled".into()
    } else {
        s.trim().into()
    }
}
pub fn atomic_json(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let data =
        serde_json::to_vec_pretty(value).map_err(|_| "Não foi possível serializar o projeto")?;
    let tmp = path.with_extension(format!("{}.tmp", id()));
    let mut f = fs::File::create(&tmp).map_err(|_| "Sem permissão para salvar neste local")?;
    let result = f.write_all(&data).and_then(|_| f.sync_all());
    drop(f);
    if result.is_err() { let _ = fs::remove_file(&tmp); return Err("Falha ao salvar. Verifique o espaço em disco.".into()); }
    if fs::rename(&tmp, path).is_err() { let _ = fs::remove_file(&tmp); return Err("Não foi possível concluir a gravação atômica".into()); }
    Ok(())
}
pub fn create(parent: &Path, name: &str, sr: u32) -> Result<(PathBuf, Project)> {
    if ![44100, 48000].contains(&sr) {
        return Err("Escolha 44.1 ou 48 kHz".into());
    }
    let root = parent.join(format!("{}.ycsmusic", safe_name(name)));
    if root.exists() {
        return Err(
            "Já existe um projeto com este nome. Escolha outro nome ou abra o existente.".into(),
        );
    }
    fs::create_dir_all(&root).map_err(|_| "Não foi possível criar a pasta do projeto")?;
    for dir in [
        "audio",
        "stems",
        "cache",
        "separation",
        "versions",
        "exports",
    ] {
        fs::create_dir(root.join(dir))
            .map_err(|_| "Não foi possível criar as pastas do projeto")?;
    }
    let p = Project::new(name, sr);
    save(&root, &p)?;
    Ok((root, p))
}
/// Reject project subfolders escaping the selected project through a symlink/junction.
pub fn private_dir(root: &Path, name: &str) -> Result<PathBuf> {
    if !["audio","cache","versions","exports","separation"].contains(&name) { return Err("Pasta de projeto inválida".into()); }
    let dir=root.join(name);
    fs::create_dir_all(&dir).map_err(|_| "Pasta de projeto indisponível")?;
    let resolved=dir.canonicalize().map_err(|_| "Pasta de projeto indisponível")?;
    let parent=root.canonicalize().map_err(|_| "Projeto indisponível")?;
    if !resolved.starts_with(parent) { return Err("Pasta do projeto aponta para fora da área autorizada".into()); }
    Ok(dir)
}
pub fn save(root: &Path, p: &Project) -> Result<()> {
    private_dir(root, "versions")?;
    if !p.mix.vocal.tracks.is_empty() && serde_json::to_vec_pretty(p).map_err(|_| "Projeto não serializável")?.len() > 49*1024*1024 {
        return Err("Projeto vocal excede o limite seguro de 49 MiB. Reduza snapshots antes de salvar.".into());
    }
    plan::validate_mix(&p.mix, p.sample_rate)?;
    for v in &p.versions {
        let file = root.join("versions").join(format!("{}.json", v.id));
        if !file.exists() {
            atomic_json(&file, v)?;
        }
    }
    // Preserve the last valid manifest before replacement. Never promote a
    // partially written/corrupt file to the recovery slot.
    if let Ok(bytes) = fs::read(root.join("project.json")) {
        if let Ok(old) = serde_json::from_slice::<Project>(&bytes) {
            let mut checked = old.clone();
            if migrate_project(&mut checked).and_then(|_| validate_project(&checked)).is_ok() {
                atomic_json(&root.join("project.previous.json"), &old)?;
            }
        }
    }
    atomic_json(&root.join("project.json"), p)
}
pub fn safe_audio(root: &Path, relative: &str) -> Result<PathBuf> {
    let p = Path::new(relative);
    let parts: Vec<_> = p.components().collect();
    if parts.len() != 2
        || parts[0].as_os_str() != "audio"
        || !matches!(parts[1], std::path::Component::Normal(_))
    {
        return Err("Caminho de áudio inválido no projeto".into());
    }
    let full = root.join(p);
    let canonical = full
        .canonicalize()
        .map_err(|_| "Arquivo de áudio desaparecido. Restaure a pasta audio do projeto.")?;
    let audio_root = root
        .join("audio")
        .canonicalize()
        .map_err(|_| "Pasta audio ausente")?;
    if !audio_root.starts_with(root.canonicalize().map_err(|_| "Projeto indisponível")?) || !canonical.starts_with(audio_root) {
        return Err("O projeto referencia áudio fora da pasta autorizada".into());
    }
    Ok(canonical)
}
pub fn open(path: &Path) -> Result<(PathBuf, Project, BTreeMap<String, Audio>)> {
    open_controlled(path, &mut || false, &mut |_, _| {})
}
pub fn open_controlled(path: &Path, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize, usize)) -> Result<(PathBuf, Project, BTreeMap<String, Audio>)> {
    let root = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().ok_or("Pasta inválida")?.to_path_buf()
    };
    private_dir(&root,"cache")?;
    let read_manifest = |path: &Path| -> Result<Vec<u8>> {
        if fs::metadata(path).map_err(|_| "Manifesto indisponível")?.len() > 50*1024*1024 { return Err("Manifesto excede o limite".into()); }
        fs::read(path).map_err(|_| "Manifesto indisponível".into())
    };
    let validate_bytes = |bytes: &[u8]| -> Result<Project> {
        let original: Project = serde_json::from_slice(bytes).map_err(|_| "Projeto corrompido")?;
        let mut checked = original.clone();
        migrate_project(&mut checked)?;
        validate_project(&checked)?;
        Ok(original)
    };
    let primary = read_manifest(&root.join("project.json"));
    if let Some(candidate) = primary.as_ref().ok().and_then(|b| serde_json::from_slice::<Project>(b).ok()) {
        if ![1,2,3].contains(&candidate.format_version) { return Err("Versão de projeto não suportada; use uma versão mais recente. Nenhum backup foi restaurado.".into()); }
    }
    let (mut p, data) = match primary.as_ref().ok().and_then(|b| validate_bytes(b).ok()) {
        Some(p) => (p, primary.unwrap()),
        None => {
            let previous = read_manifest(&root.join("project.previous.json"))?;
            let recovered = validate_bytes(&previous)?;
            if let Ok(bytes) = primary {
                fs::write(root.join(format!("project.corrupt-{}.json", id())), bytes).map_err(|_| "Falha ao preservar manifesto corrompido")?;
            }
            fs::create_dir_all(root.join("cache")).map_err(|_| "Cache indisponível")?;
            atomic_json(&root.join("cache/recovery.json"), &serde_json::json!({"recovered":true,"at":now(),"source":"project.previous.json","note":"Último manifesto válido recuperado; revise o histórico e salve. Áudio original preservado."}))?;
            (recovered, previous)
        }
    };
    let legacy_format = p.format_version < 3;
    migrate_project(&mut p)?;
    validate_project(&p)?;
    if legacy_format {
        // Keep exact pre-migration bytes once; never overwrite the rollback copy.
        let backup = root.join("project.pre-stempilot-2-mastering.json");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&backup)
        {
            Ok(mut f) => {
                f.write_all(&data)
                    .and_then(|_| f.sync_all())
                    .map_err(|_| "Falha no backup antes da migração")?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("Não foi possível preservar o backup anterior à migração".into()),
        }
    }
    let mut audios = BTreeMap::new();
    crate::memory::ensure_track_capacity(p.tracks.len())?;
    for (index, t) in p.tracks.iter().enumerate() {
        if cancel() { return Err("Abertura cancelada; projeto preservado".into()); }
        progress(index, p.tracks.len());
        let file = safe_audio(&root, &t.file)?;
        if audio::hash(&file)? != t.sha256 {
            return Err(format!("{} mudou desde a importação. Restaure o áudio original do projeto.", t.name));
        }
        let (a, _) = crate::pcm_cache::load_controlled(&root, &file, &t.sha256, p.sample_rate, cancel, &mut |_| {})?;
        if (a.duration() - t.duration).abs() > 1.0 / p.sample_rate as f64 {
            return Err("Duração do cache difere do projeto; original preservado".into());
        }
        audios.insert(t.id.clone(), a);
    }
    progress(p.tracks.len(), p.tracks.len());
    crate::music::materialize_clips(&root, &mut p, &mut audios)?;
    Ok((root, p, audios))
}
/// Update the active role-derived routing. A role edit must not rewrite the
/// routing captured by an earlier version. Newly imported/migrated tracks only
/// fill missing historical entries.
pub fn sync_routing(p: &mut Project) {
    let route: BTreeMap<String, String> = p
        .tracks
        .iter()
        .map(|t| (t.id.clone(), role_bus(&t.role).into()))
        .collect();
    p.mix.routing = route.clone();
    for v in &mut p.versions {
        for (id, bus) in &route {
            if v.mix.tracks.contains_key(id) {
                v.mix
                    .routing
                    .entry(id.clone())
                    .or_insert_with(|| bus.clone());
                if let Some(roles) = &mut v.roles {
                    if let Some(track) = p.tracks.iter().find(|t| &t.id == id) {
                        roles
                            .entry(id.clone())
                            .or_insert_with(|| track.role.clone());
                    }
                }
            }
        }
    }
}
/// Format-one files lack buses and historical section/role snapshots. Preserve
/// all audio/tracks, fill unavailable metadata with the project's available
/// state, and mark that fallback explicitly instead of inventing past edits.
pub fn migrate_project(p: &mut Project) -> Result<()> {
    if ![1, 2, 3].contains(&p.format_version) {
        return Err("Versão de projeto não suportada por este app".into());
    }
    if p.format_version == 1 {
        p.format_version = 2;
        sync_routing(p);
    }
    if p.format_version == 2 {
        p.format_version = 3;
    }
    let roles: BTreeMap<String, String> = p
        .tracks
        .iter()
        .map(|t| (t.id.clone(), t.role.clone()))
        .collect();
    for track in &p.tracks {
        p.mix
            .routing
            .entry(track.id.clone())
            .or_insert_with(|| role_bus(&track.role).into());
    }
    for v in &mut p.versions {
        if v.sections.is_none() {
            v.sections = Some(p.sections.clone());
            v.metadata_inferred = true;
        }
        if v.roles.is_none() {
            v.roles = Some(roles.clone());
            v.metadata_inferred = true;
        }
        for (id, role) in v.roles.as_ref().unwrap() {
            if v.mix.tracks.contains_key(id) {
                v.mix
                    .routing
                    .entry(id.clone())
                    .or_insert_with(|| role_bus(role).into());
            }
        }
    }
    Ok(())
}
fn validate_sections(sections: &[Section], duration: f64) -> Result<()> {
    let mut ids = std::collections::HashSet::new();
    for s in sections {
        if !s.start.is_finite()
            || !s.end.is_finite()
            || s.start < 0.0
            || s.end <= s.start
            || s.end > duration
            || uuid::Uuid::parse_str(&s.id).is_err()
            || !ids.insert(&s.id)
        {
            return Err("Região inválida".into());
        }
    }
    Ok(())
}
pub fn validate_project(p: &Project) -> Result<()> {
    crate::music::validate(&p.music)?;
    if let Some(f) = &p.full_auto { crate::full_auto::validate(f, p.sample_rate)?; }
    if p.format_version != 3 {
        return Err("Versão de projeto não suportada por este app".into());
    }
    if p.tracks.len() > 24 || p.versions.is_empty() || p.version_index >= p.versions.len() {
        return Err("Estrutura de projeto inválida".into());
    }
    if ![44100, 48000].contains(&p.sample_rate) {
        return Err("Sample rate do projeto inválido".into());
    }
    plan::validate_mix(&p.mix, p.sample_rate)?;
    let mut ids = std::collections::HashSet::new();
    if let Some(reference) = &p.master_reference {
        let path = Path::new(&reference.file);
        let parts: Vec<_> = path.components().collect();
        if parts.len() != 2
            || parts[0].as_os_str() != "audio"
            || !matches!(parts[1], std::path::Component::Normal(_))
            || reference.sha256.len() != 64
            || !reference.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Referência de master inválida".into());
        }
    }
    for t in &p.tracks {
        if !ids.insert(&t.id)
            || !p.mix.tracks.contains_key(&t.id)
            || uuid::Uuid::parse_str(&t.id).is_err()
            || !ROLES.contains(&t.role.as_str())
            || !t.duration.is_finite()
            || t.duration <= 0.0
            || !(1..=2).contains(&t.channels)
            || !(8000..=192000).contains(&t.sample_rate)
            || t.duration * p.sample_rate as f64 * t.channels as f64 * 4.0 > MEMORY_BUDGET as f64
        {
            return Err("Track inválida no projeto".into());
        }
    }
    if p.mix.tracks.len() != p.tracks.len() {
        return Err("Tracks e mixer não correspondem".into());
    }
    for v in &p.versions {
        if uuid::Uuid::parse_str(&v.id).is_err() {
            return Err("Versão com ID inválido".into());
        }
        plan::validate_mix(&v.mix, p.sample_rate)?;
        if let Some(sections) = &v.sections {
            validate_sections(sections, p.duration())?;
        }
        if let Some(roles) = &v.roles {
            for (id, role) in roles {
                if !p.mix.tracks.contains_key(id) || !ROLES.contains(&role.as_str()) {
                    return Err("Papel de track inválido no histórico".into());
                }
            }
        }
        let mut clone = p.clone();
        clone.mix = v.mix.clone();
        clone.automation = vec![];
        let mut test = MixPlan::new("validate");
        test.actions = v.automation.clone();
        plan::validate_plan(&clone, &test)?;
    }
    let mut clone = p.clone();
    clone.automation = vec![];
    let mut test = MixPlan::new("validate");
    test.actions = p.automation.clone();
    plan::validate_plan(&clone, &test)?;
    validate_sections(&p.sections, p.duration())?;
    Ok(())
}
pub fn import(
    root: &Path,
    p: &mut Project,
    audios: &mut BTreeMap<String, Audio>,
    paths: &[PathBuf],
) -> Result<Vec<String>> {
    import_controlled(root, p, audios, paths, &mut || false, &mut |_| {})
}
pub fn import_controlled(root: &Path, p: &mut Project, audios: &mut BTreeMap<String, Audio>, paths: &[PathBuf], cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize)) -> Result<Vec<String>> {
    private_dir(root,"audio")?;
    private_dir(root,"cache")?;
    crate::memory::ensure_track_capacity(p.tracks.len().saturating_add(paths.len()))?;
    if p.tracks.len() + paths.len() > 24 {
        return Err("Limite: 24 stems por projeto".into());
    }
    let mut warnings = vec![];
    let mut prepared = vec![];
    let mut reference_duration = p.duration();
    // Prepare the entire batch before committing project changes.
    for file in paths {
        let hash = audio::hash(file)?;
        if p.tracks.iter().any(|t| t.sha256 == hash) {
            warnings.push(format!(
                "{} já foi importado; duplicata ignorada",
                file.file_name().unwrap_or_default().to_string_lossy()
            ));
            continue;
        }
        let (a, original_sr) = crate::pcm_cache::load_controlled(root, file, &hash, p.sample_rate, cancel, progress)?;
        let original_channels = a.channels;
        let name = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let m = analysis::analyze(&a);
        a.check()?;
        if m.peak_dbfs >= 0.0 {
            warnings.push(format!(
                "{name}: pico na origem ≥ 0 dBFS. Revise o arquivo."
            ));
        }
        if reference_duration > 0.0
            && (a.duration() - reference_duration).abs() > (reference_duration * 0.25).max(1.0)
        {
            warnings.push(format!("{name}: duração diferente das outras stems. Alinhado em 00:00; silêncio após o fim."));
        }
        if reference_duration == 0.0 {
            reference_duration = a.duration();
        }
        if original_sr != p.sample_rate {
            warnings.push(format!(
                "{name}: {} → {} Hz com sinc de 64 taps; original preservado.",
                original_sr, p.sample_rate
            ));
        }
        let tid = id();
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav")
            .to_lowercase();
        let track = Track {
            id: tid.clone(),
            name: name.clone(),
            role: audio::role(&name, &m),
            file: format!("audio/{tid}.{ext}"),
            sha256: hash,
            duration: a.duration(),
            sample_rate: original_sr,
            channels: original_channels as u16,
            waveform: audio::waveform(&a),
            metrics: m,
            color: p.tracks.len() + prepared.len(),
        };
        a.check()?;
        prepared.push((file.clone(), track, a));
    }
    if cancel() { return Err("Importação cancelada; projeto anterior preservado".into()); }
    for (source, track, _) in &prepared {
        fs::copy(source, root.join(&track.file))
            .map_err(|_| "Não foi possível copiar a stem para o projeto")?;
        if audio::hash(&root.join(&track.file))? != track.sha256 { return Err("Áudio mudou durante a importação; projeto anterior preservado".into()); }
    }
    // Finish all fallible cache writes before touching any live project state.
    for (_, track, _) in &prepared {
        atomic_json(&root.join("cache").join(format!("{}.json", track.id)), track)?;
    }
    for (_, track, a) in prepared {
        let tid = track.id.clone();
        p.mix.tracks.insert(tid.clone(), Processing::default());
        for version in &mut p.versions {
            version
                .mix
                .tracks
                .insert(tid.clone(), Processing::default());
        }
        audios.insert(tid, a);
        p.tracks.push(track);
    }
    sync_routing(p);
    p.loop_end = p.duration();
    p.snapshot("Import stems", None);
    Ok(warnings)
}
pub fn export(
    root: &Path,
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    name: &str,
    sr: u32,
) -> Result<(PathBuf, f64)> {
    if audios.is_empty() {
        return Err("Importe as stems antes de exportar".into());
    }
    if ![44100, 48000].contains(&sr) {
        return Err("Sample rate de exportação inválido".into());
    }
    let (path, _, report) = crate::master_export::export(root, p, audios, &crate::master_export::ExportOptions {
        name: name.into(), sample_rate: sr, format: "pcm24".into(), dither: true, mode: "master".into()
    })?;
    Ok((path, report.metrics.sample_peak_dbfs.unwrap_or(-120.)))
}
