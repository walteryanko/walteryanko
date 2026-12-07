//! Native local orchestration. Checkpoints are committed before moving on.
//! A crash during neural inference repeats only that unfinished inference; a
//! completed set of stems is hash-verified and reused on every later retry.
use super::*;
use stempilot_core::full_auto as domain;

fn checkpoint(shared: &Shared, root: &Path, p: &Project) -> Result<()> {
    project::save(root, p)?;
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Projeto fechado")?;
    if s.project.id != p.id {
        return Err("Projeto mudou durante Full Auto".into());
    }
    s.project = p.clone();
    if let Some(f) = &p.full_auto {
        shared.separation.update(
            &f.phase,
            0.,
            &format!(
                "FULL AUTO · {} · etapas salvas: {}",
                f.phase,
                f.completed.len()
            ),
        );
    }
    Ok(())
}
fn artifacts(root: &Path, f: &domain::FullAutoSession) -> Result<Vec<PathBuf>> {
    domain::validate(f, 48000)?;
    if f.artifacts.len() != 4 {
        return Err("Conjunto de stems incompleto. Resultados existentes preservados.".into());
    }
    f.artifacts
        .iter()
        .map(|a| {
            let path = root
                .join(&a.file)
                .canonicalize()
                .map_err(|_| "Stem separada desapareceu")?;
            let parent = root
                .join("separation")
                .canonicalize()
                .map_err(|_| "Pasta de separação ausente")?;
            if !path.starts_with(&parent)
                || fs::metadata(&path).map_err(|_| "Stem ausente")?.len() != a.bytes
                || audio::hash(&path)? != a.sha256
            {
                return Err("Stem separada alterada; restaure a cópia original do projeto".into());
            }
            Ok(path)
        })
        .collect()
}
pub(super) fn run(shared: &Shared, data: &Value, resume: bool) -> Result<Value> {
    // Full Auto is deliberately local. Configured credentials never enable a
    // paid call implicitly; online engineers remain separate explicit actions.
    if data["online"].as_bool() == Some(true) {
        return Err(
            "FULL AUTO SESSION é local. Use AI Mix/Master explicitamente após a revisão.".into(),
        );
    }
    let _active = shared.separation.begin()?;
    shared.player.send(Control::Pause);
    if !resume {
        if let Some(input) = data["input"].as_str() {
            let input = Path::new(input)
                .canonicalize()
                .map_err(|_| "Música indisponível")?;
            let parent = Path::new(required_str(data, "parent")?)
                .canonicalize()
                .map_err(|_| "Destino indisponível")?;
            let sr = data["sample_rate"].as_u64().unwrap_or(48000);
            if !input.is_file() || !parent.is_dir() || ![44100, 48000].contains(&sr) {
                return Err("Entrada, destino ou sample rate inválido".into());
            }
            let title = format!(
                "{} - Full Auto {}",
                input.file_stem().unwrap_or_default().to_string_lossy(),
                &id()[..8]
            );
            let mut guard = shared.session.lock().map_err(error)?;
            if let Some(s) = guard.as_ref() {
                project::save(&s.root, &s.project)?;
            }
            let (root, mut p) = project::create(&parent, &title, sr as u32)?;
            p.full_auto = Some(domain::FullAutoSession::new(
                data["style"].as_str().unwrap_or("NATURAL"),
            )?);
            project::save(&root, &p)?;
            let lock = lock_project(&root)?;
            shared.player.send(Control::Unload);
            *guard = Some(Session {
                root,
                project: p,
                audios: BTreeMap::new(),
                proposal: None,
                mastering: mastering::MasterRuntime::default(),
            vocal: vocal::Runtime::default(),
                revision: 0,
                comparison: "current".into(),
                _lock: lock,
            });
        } else {
            let mut guard = shared.session.lock().map_err(error)?;
            let s = guard.as_mut().ok_or("Abra um projeto com stems")?;
            if s.audios.is_empty() {
                return Err("Importe stems ou selecione uma música".into());
            }
            if let Some(old) = &s.project.full_auto {
                // Immutable audit copy. Do not destroy earlier proposals when starting again.
                project::atomic_json(
                    &s.root
                        .join("versions")
                        .join(format!("full-auto-{}-{}.json", old.id, id())),
                    old,
                )?;
            }
            let mut f = domain::FullAutoSession::new(data["style"].as_str().unwrap_or("NATURAL"))?;
            f.complete("preparing");
            f.complete("separating");
            f.expected_fingerprint = domain::fingerprint(&s.project)?;
            s.project.full_auto = Some(f);
            project::save(&s.root, &s.project)?;
        }
    }
    let (root, mut p, mut audios) = {
        let g = shared.session.lock().map_err(error)?;
        let s = g.as_ref().ok_or("Abra o projeto a retomar")?;
        (s.root.clone(), s.project.clone(), s.audios.clone())
    };
    domain::check_current(&p)?;
    let result: Result<()> = (|| {
        if !p.full_auto.as_ref().unwrap().done("preparing") {
            let existing = separation::original::read(&root)?;
            let original = match existing {
                Some(m) => m,
                None => separation::original::recover_or_copy(
                    data["input"].as_str().map(Path::new),
                    &root,
                )?,
            };
            project::atomic_json(&root.join("cache/music-analysis.json"), &original.analysis)?;
            let f = p.full_auto.as_mut().unwrap();
            f.source_sha256 = Some(original.sha256);
            f.complete("preparing");
            checkpoint(shared, &root, &p)?;
        }
        if shared.separation.is_cancelled() {
            return Err("Full Auto cancelado; original preservado".into());
        }
        if !p.full_auto.as_ref().unwrap().done("separating") {
            p.full_auto.as_mut().unwrap().phase = "separating".into();
            checkpoint(shared, &root, &p)?;
            stempilot_separation::verify_model(&shared.model)?;
            let original =
                separation::original::read(&root)?.ok_or("Original preservado indisponível")?;
            let source = project::safe_audio(&root, &original.relative_file)?;
            if audio::hash(&source)? != original.sha256 {
                return Err("Original mudou; separação bloqueada".into());
            }
            separation::ensure_resources(&root)?;
            // Completed neural segments survive cancellation/restart. Persist mode per journal.
            let option_path=root.join("cache").join(format!("full-auto-engine-{}.json",p.full_auto.as_ref().unwrap().id));
            let mut options:stempilot_separation::Options=if option_path.exists(){serde_json::from_slice(&fs::read(&option_path).map_err(|_|"Perfil de retomada indisponível")?).map_err(|_|"Perfil de retomada corrompido; original preservado")?}else{performance::options(shared)};
            // Scheduling is not part of audio identity. Keep mode/kernel/cache,
            // but do not freeze a transient one-worker budget across restarts.
            options.refresh_resources(&performance::options(shared));
            project::atomic_json(&option_path,&options)?;
            let backend=stempilot_separation::kernel::resolve(options.kernel)?;
            let relative=format!("separation/turbo-{}-{}-{}-{backend:?}",original.sha256,options.mode.label(),stempilot_separation::hardware::ENGINE_REVISION);
            project::private_dir(&root,"separation")?;
            let work=root.join(&relative);
            let outputs=performance::run(shared,&source,&work,options)?;
            let mut saved = vec![];
            for path in outputs {
                saved.push(domain::Artifact {
                    file: format!(
                        "{relative}/{}",
                        path.file_name().ok_or("Stem sem nome")?.to_string_lossy()
                    ),
                    sha256: audio::hash(&path)?,
                    bytes: fs::metadata(&path).map_err(|_| "Stem ausente")?.len(),
                });
            }
            let f = p.full_auto.as_mut().unwrap();
            f.artifacts = saved;
            f.complete("separating");
            checkpoint(shared, &root, &p)?;
        }
        if !p.full_auto.as_ref().unwrap().artifacts.is_empty() {
            let paths = artifacts(&root, p.full_auto.as_ref().unwrap())?;
            if p.tracks.is_empty() {
                project::import(&root, &mut p, &mut audios, &paths)?;
                for t in &mut p.tracks {
                    t.role = match t.name.as_str() {
                        "Drums" => "drums",
                        "Bass" => "bass",
                        "Lead Vocal" => "lead_vocal",
                        _ => "other",
                    }
                    .into();
                }
                project::sync_routing(&mut p);
                p.snapshot("Stems separadas · Full Auto", None);
                let fp = domain::fingerprint(&p)?;
                p.full_auto.as_mut().unwrap().expected_fingerprint = fp;
                checkpoint(shared, &root, &p)?;
            }
        }
        domain::run_remaining(
            &mut p,
            &audios,
            &mut |p| checkpoint(shared, &root, p),
            &mut || shared.separation.is_cancelled(),
        )
    })();
    if let Err(e) = &result {
        if let Some(f) = p.full_auto.as_mut() {
            if !["failed", "cancelled"].contains(&f.phase.as_str()) {
                f.fail(e, shared.separation.is_cancelled());
            }
        }
        checkpoint(shared, &root, &p)?;
    }
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Projeto fechado")?;
    s.project = p;
    s.audios = audios;
    s.proposal = None;
    s.mastering.invalidate();
    s.comparison = "current".into();
    s.revision += 1;
    load_audio(shared, s, &s.project.mix, &s.project.automation, true, 1.)?;
    let mut value = session_json(s);
    if let Err(e) = result {
        value["warnings"] = json!([format!("{e}. Projeto salvo; use Retomar Full Auto.")]);
    }
    Ok(value)
}
pub(super) fn handle(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    if op == "full_auto_start" {
        return run(shared, &data, false);
    }
    if op == "full_auto_resume" {
        return run(shared, &data, true);
    }
    if op == "full_auto_cancel" {
        shared.separation.cancel();
        return shared.separation.status();
    }
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Abra um projeto")?;
    if op == "full_auto_status" {
        return Ok(json!({"session":s.project.full_auto,"progress":shared.separation.status()?}));
    }
    if shared.separation.is_busy() {
        return Err("Aguarde ou cancele Full Auto antes de decidir".into());
    }
    domain::check_current(&s.project)?;
    let kind = data["kind"].as_str().unwrap_or("mix");
    match op {
        "full_auto_preview" => {
            let f = s.project.full_auto.as_ref().unwrap();
            let q = match kind {
                "current" => s.project.clone(),
                "mix" => domain::candidate(&s.project, false)?,
                "master" => domain::candidate(&s.project, true)?,
                _ => return Err("Preview inválido".into()),
            };
            let current = if f.master_decision == "applied" {
                f.master_analysis.as_ref()
            } else if f.mix_decision == "applied" {
                f.mix_analysis.as_ref()
            } else {
                f.original.as_ref()
            };
            let m = match kind {
                "mix" => f.mix_analysis.as_ref(),
                "master" => f.master_analysis.as_ref(),
                _ => current,
            }
            .ok_or("Medição ainda indisponível")?;
            let target = [
                f.original.as_ref(),
                f.mix_analysis.as_ref(),
                f.master_analysis.as_ref(),
            ]
            .into_iter()
            .flatten()
            .filter_map(|m| {
                m.metrics
                    .integrated_lufs
                    .map(|l| l + (-1. - m.metrics.true_peak_dbtp.unwrap_or(-1.)).min(0.))
            })
            .reduce(f64::min);
            let norm = if data["match_loudness"].as_bool().unwrap_or(true) {
                target
                    .zip(m.metrics.integrated_lufs)
                    .map(|(t, l)| amp((t - l).min(0.)))
                    .unwrap_or(1.)
            } else {
                1.
            };
            let mut r = Renderer::new(&s.audios, &q.mix, &q.automation, q.sample_rate)?;
            r.set_translation(data["translation"].as_str().unwrap_or("bypass"))?;
            shared.player.send(Control::Load(Box::new(r), false, norm));
            shared.player.send(Control::Play);
            s.comparison = format!("full_auto_{kind}");
        }
        "full_auto_apply" | "full_auto_reject" => {
            let backup = s.project.clone();
            if op == "full_auto_apply" {
                domain::apply(&mut s.project, kind)?;
            } else {
                domain::reject(&mut s.project, kind)?;
            }
            if let Err(e) = persist(shared, s) {
                s.project = backup;
                return Err(e);
            }
        }
        "full_auto_edit" => {
            let mut p = s.project.clone();
            let f = p.full_auto.as_mut().unwrap();
            if kind == "mix" {
                if f.mix_decision != "pending" {
                    return Err("Mix já decidida".into());
                }
                let plan: MixPlan = serde_json::from_value(data["plan"].clone())
                    .map_err(|_| "Mix Plan inválido")?;
                plan::validate_plan(&s.project, &plan)?;
                f.mix_plan = Some(plan);
                f.master_plan = None;
                f.master_analysis = None;
                f.translations.clear();
                f.completed.retain(|v| {
                    !["building_mix", "building_master", "translation_qa"].contains(&v.as_str())
                });
            } else if kind == "master" {
                if f.master_decision != "pending" {
                    return Err("Master já decidida".into());
                }
                let plan: master_plan::MasterPlan = serde_json::from_value(data["plan"].clone())
                    .map_err(|_| "Master Plan inválido")?;
                master_plan::validate_plan(
                    &f.candidate_mix.as_ref().ok_or("Mix ausente")?.mastering,
                    &plan,
                    p.sample_rate,
                )?;
                f.master_plan = Some(plan);
                f.master_analysis = None;
                f.translations.clear();
                f.completed
                    .retain(|v| !["building_master", "translation_qa"].contains(&v.as_str()));
            } else {
                return Err("Escolha Mix ou Master".into());
            }
            f.phase = "idle".into();
            project::save(&s.root, &p)?;
            s.project = p;
            load_audio(shared, s, &s.project.mix, &s.project.automation, false, 1.)?;
            s.comparison = "current".into();
        }
        _ => return Err("Operação Full Auto desconhecida".into()),
    }
    Ok(session_json(s))
}
