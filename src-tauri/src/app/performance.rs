//! Local, opt-out performance history and CPU engine coordination. No network calls.
use super::*;
use stempilot_separation::{self as engine, engine::StemSeparationEngine, hardware, Mode, Options};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    pub mode: Mode,
    pub workers: Option<usize>,
    pub history: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            workers: None,
            history: true,
        }
    }
}
fn preferences(shared: &Shared) -> Preferences {
    fs::read(shared.config.join("separation-preferences.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
#[derive(Clone, Serialize)]
struct Selection { workers: usize, source: String, reason: String, cpu_limit: usize, memory_limit: usize, calibration_valid: bool }
fn selection(h: &hardware::HardwareProfile, prefs: &Preferences, tuned: Option<&engine::engine::Calibration>) -> Selection {
    let (cpu_limit,memory_limit)=hardware::worker_limits(h.physical_cores,h.effective_cores,h.memory_available_mb);
    let calibration_valid=tuned.is_some_and(|c|c.engine_revision==hardware::ENGINE_REVISION && c.profile_revision==hardware::PROFILE_REVISION && c.cpu==h.cpu && c.backend==engine::kernel::name(engine::kernel::resolve(engine::kernel::KernelChoice::Auto).unwrap_or_default()));
    let (requested,source)=if let Some(n)=prefs.workers {(n,"manual")} else if calibration_valid {(tuned.unwrap().recommended_worker_count,"calibration")} else {(h.recommended_worker_count,"hardware")};
    let workers=requested.clamp(1,h.recommended_worker_count);
    let choice=match source {"manual"=>"preferência manual", "calibration"=>"calibração válida deste PC", _=>"orçamento de hardware"};
    let limit=if h.memory_available_mb.is_none() || h.physical_cores.is_none() {"Detecção incompleta; fallback conservador.".into()} else if memory_limit<cpu_limit {format!("Limitado pela RAM disponível ({:.1} GB). Feche outros aplicativos e atualize o perfil.",h.memory_available_mb.unwrap_or(0) as f64/1024.)} else {format!("Limite de CPU: {cpu_limit} workers; uma thread lógica fica reservada para a interface.")};
    let calibration=if source=="manual" && workers<h.recommended_worker_count {" A preferência manual limita o paralelismo; use Automático nas configurações."} else if tuned.is_some() && !calibration_valid {" Calibração antiga ignorada; você pode medir novamente este PC."} else {""};
    Selection {workers,source:source.into(),reason:format!("{workers} worker(s) por {choice}. {limit}{calibration}"),cpu_limit,memory_limit,calibration_valid}
}
fn calibration(shared:&Shared)->Option<engine::engine::Calibration> {
    fs::read(shared.config.join("separation-calibration.json")).ok().and_then(|v|serde_json::from_slice(&v).ok())
}
pub(super) fn options(shared: &Shared) -> Options {
    let prefs=preferences(shared);
    let selected=selection(&hardware::detect(),&prefs,calibration(shared).as_ref());
    Options { mode:prefs.mode, workers:Some(selected.workers),resume:true,..Default::default() }
}
pub(super) fn status(shared: &Shared) -> Result<Value> {
    let path = shared.config.join("hardware-profile.json");
    let h = hardware::detect();
    let old = fs::read(&path)
        .ok()
        .and_then(|v| serde_json::from_slice::<hardware::HardwareProfile>(&v).ok());
    if old
        .as_ref()
        .is_none_or(|p| p.engine_revision != h.engine_revision || p.profile_version != h.profile_version || p.cpu != h.cpu)
    {
        project::atomic_json(&path, &h)?;
    }
    let read = |name: &str| {
        fs::read(shared.config.join(name))
            .ok()
            .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
    };
    Ok(
        json!({"hardware":h,"selection":selection(&h,&preferences(shared),calibration(shared).as_ref()),"preferences":preferences(shared),"options":options(shared),"capabilities":engine::engine::capabilities(),
        "lifecycle":engine::kernel::lifecycle(),"calibration":read("separation-calibration.json"),"history":read("separation-history.json").unwrap_or(json!([]))}),
    )
}
pub(super) fn configure(shared: &Shared, data: Value) -> Result<Value> {
    let prefs: Preferences =
        serde_json::from_value(data).map_err(|_| "Preferências de separação inválidas")?;
    if prefs
        .workers
        .is_some_and(|n| n == 0 || n > hardware::detect().recommended_worker_count)
    {
        return Err("Workers acima do orçamento atual".into());
    }
    project::atomic_json(&shared.config.join("separation-preferences.json"), &prefs)?;
    if !prefs.history {
        let _ = fs::remove_file(shared.config.join("separation-history.json"));
    }
    status(shared)
}
pub(super) fn calibrate(shared: &Shared) -> Result<Value> {
    let _active = shared.separation.begin()?;
    shared.player.send(Control::Pause);
    let root = shared.config.join(format!("calibration-{}", id()));
    let result = engine::engine::calibrate(&shared.model, &root, |i, n, e| {
        shared.separation.update(
            "calibrating",
            e.fraction.unwrap_or(0.),
            &format!("Calibração neural {}/{} · {}", i + 1, n, e.phase),
        );
        shared.separation.is_cancelled()
    });
    match result {
        Ok(c) => {
            project::atomic_json(&shared.config.join("separation-calibration.json"), &c)?;
            shared
                .separation
                .update("idle", 0., "Perfil medido e salvo neste computador");
            status(shared)
        }
        Err(e) => {
            shared.separation.update("failed", 0., &e);
            Err(e)
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Completion {
    report: engine::telemetry::SeparationReport,
    hashes: Vec<String>,
}
pub(super) fn run(
    shared: &Shared,
    input: &Path,
    work: &Path,
    mut options: Options,
) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(work).map_err(|_| "Cache de separação sem permissão")?;
    let parent = work.parent().ok_or("Cache de separação inválido")?
        .canonicalize().map_err(|_| "Cache de separação indisponível")?;
    let resolved = work.canonicalize().map_err(|_| "Cache de separação indisponível")?;
    if resolved.parent() != Some(parent.as_path()) {
        return Err("Cache de separação aponta para fora da área autorizada".into());
    }
    let completion = work.with_extension("complete.json");
    let paths: Vec<_> = engine::SOURCES
        .iter()
        .map(|s| work.join(format!("{s}.wav")))
        .collect();
    if let Some(c) = fs::read(&completion)
        .ok()
        .and_then(|v| serde_json::from_slice::<Completion>(&v).ok())
    {
        if c.hashes.len() == 4
            && paths
                .iter()
                .zip(&c.hashes)
                .all(|(p, h)| audio::hash(p).ok().as_ref() == Some(h))
        {
            shared.separation.set_report(c.report);
            shared.separation.update(
                "ready",
                1.,
                "Separação concluída recuperada do disco; sem repetir inferência",
            );
            return Ok(paths);
        }
        // Only application-owned, previously committed outputs; originals are elsewhere.
        for p in &paths {
            let _ = fs::remove_file(p);
        }
        let _ = fs::remove_file(&completion);
    }
    options.workers = options
        .workers
        .map(|n| n.clamp(1, hardware::detect().recommended_worker_count));
    let selected=selection(&hardware::detect(),&preferences(shared),calibration(shared).as_ref());
    let mode=options.mode.label();
    let backend=engine::kernel::name(engine::kernel::resolve(options.kernel)?);
    let mut cpu = engine::engine::CpuEngine::new(options);
    let paths = cpu.separate(input, &shared.model, work, &mut |e| {
        let label = match e.phase {
            "analyzing_input" => "Lendo e preparando áudio em blocos",
            "loading_model" => "Preparando pesos e workspaces locais",
            "separating" => "Separando segmentos · CPU local",
            "writing_stems" => "Concluindo as quatro stems",
            "ready" => "Separação concluída",
            _ => "Processando",
        };
        shared.separation.set_runtime(json!({"mode":mode,"backend":backend,"workers":e.workers,
            "completed_segments":e.completed_segments,"total_segments":e.total_segments,
            "resumed_segments":e.resumed_segments,"remaining_seconds":e.remaining_seconds,
            "reason":selected.reason}));
        shared.separation.update(
            e.phase,
            e.fraction.unwrap_or(0.),
            &format!(
                "{label} · {} workers · {}/{} segmentos",
                e.workers, e.completed_segments, e.total_segments
            ),
        );
        shared.separation.is_cancelled()
    })?;
    if let Some(report) = cpu.metrics() {
        let hashes = paths
            .iter()
            .map(|p| audio::hash(p))
            .collect::<Result<Vec<_>>>()?;
        project::atomic_json(
            &completion,
            &Completion {
                report: report.clone(),
                hashes,
            },
        )?;
        shared.separation.set_report(report.clone());
        if preferences(shared).history {
            let path = shared.config.join("separation-history.json");
            let mut history: Vec<Value> = fs::read(&path)
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
                .unwrap_or_default();
            history.insert(0,json!({"app_version":env!("CARGO_PKG_VERSION"),"engine_revision":hardware::ENGINE_REVISION,"cpu":hardware::detect().cpu,"measured_at":now(),"report":report}));
            history.truncate(30);
            // Recording metrics cannot make an already successful separation fail.
            let _ = project::atomic_json(&path, &history);
        }
    }
    Ok(paths)
}
pub(super) fn cleanup(work: &Path) {
    let _ = fs::remove_dir_all(work);
    let _ = fs::remove_file(work.with_extension("complete.json"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_respects_manual_ram_and_invalidates_old_calibration() {
        let mut h=hardware::detect(); h.physical_cores=Some(2);h.effective_cores=4;h.memory_available_mb=Some(8192);h.recommended_worker_count=2;
        let prefs=Preferences::default();
        assert_eq!(selection(&h,&prefs,None).workers,2);
        let manual=Preferences {workers:Some(1),..prefs.clone()};
        assert!(selection(&h,&manual,None).reason.contains("manual limita"));
        let old=engine::engine::Calibration{profile_revision:0,engine_revision:hardware::ENGINE_REVISION.into(),cpu:h.cpu.clone(),backend:engine::kernel::name(engine::kernel::resolve(engine::kernel::KernelChoice::Auto).unwrap()).into(),duration_seconds:23.4,trials:vec![],recommended_worker_count:1,recommended_internal_threads:1,recommended_mode:"auto".into()};
        assert_eq!(selection(&h,&prefs,Some(&old)).workers,2);
        let valid=engine::engine::Calibration{profile_revision:hardware::PROFILE_REVISION,..old};
        assert_eq!(selection(&h,&prefs,Some(&valid)).workers,1);
        h.memory_available_mb=Some(3000);h.recommended_worker_count=1;
        assert_eq!(selection(&h,&Preferences{workers:Some(4),..prefs},None).workers,1);
        assert!(selection(&h,&manual,None).reason.contains("Limitado pela RAM"));
    }
}
