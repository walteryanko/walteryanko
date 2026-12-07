//! Transactional Windows song import. The model is bundled; no network requests.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use stempilot_separation as engine;
pub(super) mod original;

#[derive(Default)]
pub(super) struct Job {
    busy: AtomicBool,
    clock: Mutex<(Option<std::time::Instant>,f64)>,
    runtime: Mutex<Option<Value>>,
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
    report: Mutex<Option<engine::telemetry::SeparationReport>>,
}
#[derive(Serialize)]
struct Progress {
    phase: String,
    progress: f32,
    detail: String,
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            phase: "idle".into(),
            progress: 0.0,
            detail: "Separação local de 4 stems · HTDemucs".into(),
        }
    }
}
impl Job {
    pub(super) fn set_runtime(&self, value:Value) {if let Ok(mut r)=self.runtime.lock(){*r=Some(value);}}
    pub(super) fn set_report(&self, report:engine::telemetry::SeparationReport) {
        if let Ok(mut rt)=self.runtime.lock(){if let Some(v)=rt.as_mut(){v["completed_segments"]=json!(report.segment_count);v["resumed_segments"]=json!(report.resumed_segments);v["remaining_seconds"]=Value::Null;}}
        if let Ok(mut r)=self.report.lock(){*r=Some(report);}
    }
    pub(super) fn begin(&self) -> Result<Active<'_>> {
        self.busy.compare_exchange(false,true,Ordering::SeqCst,Ordering::SeqCst)
            .map_err(|_| "Já existe uma operação Full Auto/separação em andamento")?;
        self.cancelled.store(false,Ordering::SeqCst);
        if let Ok(mut t)=self.clock.lock(){*t=(Some(std::time::Instant::now()),0.);}
        if let Ok(mut r)=self.runtime.lock(){*r=None;}
        if let Ok(mut report)=self.report.lock(){*report=None;}
        self.update("preparing",0.,"Preparando operação local");
        Ok(Active(self))
    }
    pub(super) fn is_cancelled(&self) -> bool { self.cancelled.load(Ordering::SeqCst) }
    pub(super) fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    pub(super) fn cancel(&self) {
        if self.is_busy() {
            self.cancelled.store(true, Ordering::SeqCst);
        }
    }
    pub(super) fn status(&self) -> Result<Value> {
        let p = self.progress.lock().map_err(error)?;
        let t=self.clock.lock().map_err(error)?;
        let elapsed=t.0.map(|v|v.elapsed().as_secs_f64()).unwrap_or(t.1);
        Ok(
            json!({"runtime":self.runtime.lock().map_err(error)?.clone(),"elapsed_seconds":elapsed,"busy":self.is_busy(),"phase":p.phase,"progress":p.progress,
            "detail":p.detail,"cancelling":self.cancelled.load(Ordering::SeqCst)&&self.is_busy(),
            "report":self.report.lock().map_err(error)?.clone(),"lifecycle":engine::kernel::lifecycle(),"model":engine::MODEL_NAME,"sources":engine::SOURCES,"local":true,"bundled":true,
            "max_seconds":engine::MAX_SECONDS,"model_bytes":engine::MODEL_BYTES,
            "model_sha256":engine::MODEL_SHA256,"model_origin":engine::MODEL_URL}),
        )
    }
    pub(super) fn update(&self, phase: &str, progress: f32, detail: &str) {
        if let Ok(mut p) = self.progress.lock() {
            *p = Progress {
                phase: phase.into(),
                progress,
                detail: detail.into(),
            };
        }
    }
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::SeqCst) {
            Err("Separação cancelada. O projeto anterior foi preservado.".into())
        } else {
            Ok(())
        }
    }
}
pub(super) struct Active<'a>(&'a Job);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        if let Ok(mut t)=self.0.clock.lock(){t.1=t.0.map(|v|v.elapsed().as_secs_f64()).unwrap_or(t.1);t.0=None;}
        self.0.busy.store(false, Ordering::SeqCst);
    }
}
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn original_metadata(s: &Session) -> Result<Option<Value>> {
    original::read(&s.root)?
        .map(|m| {
            serde_json::to_value(m)
                .map_err(|_| "Não foi possível ler os metadados do original.".into())
        })
        .transpose()
}

pub(super) fn original_audio(s: &Session) -> Result<Audio> {
    let used = s.audios.values().map(Audio::bytes).sum::<usize>();
    original::load(
        &s.root,
        s.project.sample_rate,
        project::MEMORY_BUDGET.saturating_sub(used),
    )
}

pub(super) fn run(shared: &Shared, data: &Value) -> Result<Value> {
    let full = data["full_automix"].as_bool().unwrap_or(false);
    let online_requested = full && data["online_requested"].as_bool().unwrap_or(false);
    // Online requests must go through the asynchronous provider coordinator. A
    // failed remote provider is never silently replaced by deterministic rules.
    if full && data["online"].as_bool().unwrap_or(false) {
        return Err("FULL AUTOMIX prepara uma proposta LOCAL. Após criar o projeto, use AUTO MIX WITH AI para solicitar uma proposta online.".into());
    }
    let style = data["style"].as_str().unwrap_or("NATURAL");
    if !["NATURAL", "MODERN", "WARM", "PUNCHY", "WIDE", "INTIMATE"].contains(&style) {
        return Err("Estilo de mix desconhecido.".into());
    }
    let direction = data["direction"].as_str().unwrap_or("").trim();
    if direction.len() > 2_000 {
        return Err("Use uma direção musical de até 2.000 caracteres.".into());
    }
    let job = &shared.separation;
    let _active = job.begin()?;
    job.update(
        "preparing",
        0.0,
        "Conferindo a música, a memória e a pasta do projeto",
    );
    shared.player.send(Control::Pause);
    let result: Result<Value> = (|| {
        let input = Path::new(required_str(data, "input")?)
            .canonicalize()
            .map_err(|_| "A música selecionada não está disponível")?;
        let parent = Path::new(required_str(data, "parent")?)
            .canonicalize()
            .map_err(|_| "A pasta de destino não está disponível")?;
        if !input.is_file() || !parent.is_dir() {
            return Err("Selecione uma música e uma pasta válida".into());
        }
        let sample_rate = data["sample_rate"].as_u64().unwrap_or(48000);
        if ![44100, 48000].contains(&sample_rate) {
            return Err("Escolha 44.1 ou 48 kHz".into());
        }
        ensure_resources(&parent)?;
        // Stage on the destination volume so the project can be published atomically.
        let transaction = parent.join(format!(".stempilot-separation-{}", id()));
        fs::create_dir(&transaction).map_err(|_| "Sem permissão para gravar no destino")?;
        let _transaction = Temporary(transaction.clone());
        job.check()?;

        job.update(
            "preparing",
            0.0,
            "Preparando o modelo incluído no aplicativo",
        );
        let model = &shared.model;
        engine::verify_model(model)?;
        job.check()?;
        // Save and release decoded tracks + playback graph before neural inference.
        let previous_root = {
            let mut guard = shared.session.lock().map_err(error)?;
            if let Some(s) = guard.as_ref() {
                project::save(&s.root, &s.project)?;
            }
            shared.player.send(Control::Unload);
            guard.take().map(|s| s.root)
        };
        let processing: Result<Value> = (|| {
            let source_name = input.file_stem().unwrap_or_default().to_string_lossy();
            let title = format!(
                "{} - {} {}",
                source_name.trim_start_matches("00-"),
                if full { "Full Automix" } else { "Stems" },
                &id()[..8]
            );
            let staging = transaction.join("project");
            fs::create_dir_all(&staging).map_err(|_| "Sem espaço para preparar o projeto")?;
            let (mut root, mut p) = project::create(&staging, &title, sample_rate as u32)?;
            job.update("analyzing_original", 0.0, "Preservando o master e analisando duração, dinâmica, estéreo, BPM e tonalidade estimados");
            let original = original::copy_and_analyze(&input, &root)?;
            project::atomic_json(&root.join("cache/music-analysis.json"), &original.analysis)?;
            job.check()?;
            let preserved_input = root.join(&original.relative_file);
            let options=performance::options(shared);
            let backend=engine::kernel::resolve(options.kernel)?;
            let work=shared.config.join("separation-jobs").join(format!("{}-{}-{}-{backend:?}",original.sha256,options.mode.label(),engine::hardware::ENGINE_REVISION));
            let outputs=performance::run(shared,&preserved_input,&work,options)?;
            job.check()?;
            job.update(
                "importing",
                0.0,
                "Importando e analisando as quatro stems alinhadas",
            );
            let mut audios = BTreeMap::new();
            let imported: Result<Value> = (|| {
                let mut warnings = project::import(&root, &mut p, &mut audios, &outputs)?;
                // Source classes come from this pinned four-output network;
                // filename/spectral heuristics must not reclassify Other as bass.
                for track in &mut p.tracks {
                    track.role = match track.name.as_str() {
                        "Drums" => "drums",
                        "Bass" => "bass",
                        "Lead Vocal" => "lead_vocal",
                        _ => "other",
                    }
                    .into();
                }
                project::sync_routing(&mut p);
                let duration = p.duration();
                p.sections = original
                    .analysis
                    .sections
                    .iter()
                    .filter_map(|region| {
                        let start = region.start.max(0.0);
                        let end = region.end.min(duration);
                        (end > start).then(|| Section {
                            id: id(),
                            name: region.name.clone(),
                            start,
                            end,
                        })
                    })
                    .collect();
                p.versions.clear();
                p.version_index = 0;
                p.snapshot("Original · stems separadas", None);
                job.check()?;
                p.message("engineer", "Separação local HTDemucs: voz, bateria, baixo e outros. Inferência neural independente da OpenAI; fontes alinhadas em 00:00. O master original foi preservado para comparação A/B. Revise possíveis vazamentos e artefatos antes de mixar.");
                if !p.sections.is_empty() {
                    p.message("engineer", "Seções, BPM e tonalidade são estimativas locais. Confirme os limites no Timeline antes de usar automação por seção.");
                }
                if !direction.is_empty() {
                    p.message("user", direction);
                    if !online_requested {
                        p.message("engineer", "Direção registrada no projeto. O FULL AUTOMIX local usa o estilo escolhido; a interpretação livre dessa direção requer AUTO MIX WITH AI após abrir o mixer.");
                    }
                }
                project::save(&root, &p)?;
                let destination = parent.join(root.file_name().ok_or("Nome de projeto inválido")?);
                if destination.exists() {
                    return Err("Já existe um projeto com esse nome.".into());
                }
                fs::rename(&root, &destination)
                    .map_err(|_| "Não foi possível concluir o novo projeto")?;
                root = destination;
                let mut s = Session {
                    _lock: lock_project(&root)?,
                    root: root.clone(),
                    project: p,
                    audios,
                    proposal: None,
                    mastering: mastering::MasterRuntime::default(),
            vocal: vocal::Runtime::default(),
                    revision: 0,
                    comparison: "current".into(),
                };
                if full && !online_requested {
                    job.update(
                        "planning",
                        0.0,
                        "Criando o plano LOCAL: balanço, EQ, dinâmica e espaço",
                    );
                    let mut plan = plan::local_mix(&s.project, style);
                    plan.goal = format!("Full Automix · {style}");
                    plan.summary = "FULL AUTOMIX · LOCAL: quatro stems reconstruídas, roteadas aos buses e uma proposta determinística de mix. O master original está disponível em A/B. Ouça PREVIEW antes de APPLY; nenhuma decisão foi aplicada.".into();
                    job.check()?;
                    job.update(
                        "measuring_dsp",
                        0.0,
                        "Renderizando o DSP da proposta para medir headroom e compensação A/B",
                    );
                    prepare(shared, &mut s, plan, true)?;
                    job.check()?;
                }
                load_audio(shared, &s, &s.project.mix, &s.project.automation, true, 1.0)?;
                let mut value = session_json(&s);
                warnings.push(if online_requested {
                    "Stems e análise salvas; a IA online preparará o Mix Plan usando apenas métricas e direção musical. Nenhuma proposta local foi aplicada.".into()
                } else if full {
                    "FULL AUTOMIX local concluído. Plano pronto para PREVIEW; APPLY confirma e cria uma versão. Compare ORIGINAL MASTER com CURRENT REMIX no A/B.".into()
                } else {
                    "4 stems separadas localmente em 44.1 kHz. O arquivo original foi preservado para A/B. Use LOCAL MIX para preparar o balanço e o headroom.".into()
                });
                value["warnings"] = json!(warnings);
                *shared.session.lock().map_err(error)? = Some(s);
                Ok(value)
            })();
            // A project already published to the destination is a recovery
            // artifact. A later planning/playback failure must never delete it.
            if imported.is_err() && root.starts_with(&transaction) {
                let _ = fs::remove_dir_all(root);
            }
            if imported.is_ok(){performance::cleanup(&work);}
            imported
        })();
        if processing.is_err() {
            if let Some(root) = previous_root {
                // Existing manifest was saved before unload. Restore it after cancel/error.
                if let Ok((root, p, audios)) = project::open(&root) {
                    if let Ok(lock) = lock_project(&root) {
                        let s = Session {
                            root,
                            project: p,
                            audios,
                            proposal: None,
                            mastering: mastering::MasterRuntime::default(),
            vocal: vocal::Runtime::default(),
                            revision: 0,
                            comparison: "current".into(),
                            _lock: lock,
                        };
                        let _ = load_audio(
                            shared,
                            &s,
                            &s.project.mix,
                            &s.project.automation,
                            true,
                            1.0,
                        );
                        *shared.session.lock().map_err(error)? = Some(s);
                    }
                }
            }
        }
        processing
    })();
    match &result {
        Ok(_) => {
            job.update(
                "complete",
                1.0,
                if online_requested {
                    "Stems e análise prontas; aguardando o Mix Plan da IA online"
                } else if full {
                    "FULL AUTOMIX pronto: ouça PREVIEW e confirme APPLY"
                } else {
                    "4 stems prontas para mixar"
                },
            );
            log(
                shared,
                "Separation",
                "Local four-source separation completed",
            );
        }
        Err(e) => {
            job.update(
                if e.contains("cancelad") {
                    "cancelled"
                } else {
                    "failed"
                },
                0.0,
                e,
            );
            log(
                shared,
                "Separation",
                "Job cancelled or failed; input unchanged",
            );
        }
    }
    result
}

// A conservative preflight; actual allocations still report out-of-memory errors.
pub(super) fn ensure_resources(parent: &Path) -> Result<()> {
    if fs2::available_space(parent).map_err(|_| "Não foi possível consultar o espaço livre")?
        < 3 * 1024 * 1024 * 1024
    {
        return Err("Libere pelo menos 3 GB no destino para separar e salvar as stems.".into());
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatus {
            length: u32,
            load: u32,
            total_physical: u64,
            available_physical: u64,
            total_page: u64,
            available_page: u64,
            total_virtual: u64,
            available_virtual: u64,
            extended: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
        }
        let mut status: MemoryStatus = unsafe { std::mem::zeroed() };
        status.length = std::mem::size_of::<MemoryStatus>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return Err("Não foi possível consultar a memória disponível".into());
        }
        if status.available_physical < 2 * 1024 * 1024 * 1024 {
            return Err("A separação precisa de 2 GB de RAM disponível. Feche outros aplicativos e tente novamente.".into());
        }
    }
    Ok(())
}
