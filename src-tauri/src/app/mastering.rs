//! Master operations run on the existing blocking task executor, never the audio callback.
use super::*;
use stempilot_core::{doctor, loudness, master_export, master_plan, mastering as dsp_master};
// A reference lives alongside stems; reserve its bounded allocation in workers.

#[derive(Clone, Serialize)]
pub(super) struct MasterAnalysis {
    metrics: loudness::LoudnessMetrics,
    spectral: Metrics,
    doctor: Vec<doctor::DoctorIssue>,
    scope: &'static str,
    revision: u64,
}
#[derive(Clone, Serialize)]
pub(super) struct MasterProposal {
    plan: master_plan::MasterPlan,
    state: dsp_master::MasterState,
    target: master_plan::MasterTarget,
    analysis: MasterAnalysis,
    current_analysis: MasterAnalysis,
    #[serde(skip)]
    base_revision: u64,
}
#[derive(Clone, Serialize)]
pub(super) struct MasterReferenceView {
    name: String,
    sha256: String,
    metrics: loudness::LoudnessMetrics,
    spectral: Metrics,
}
#[derive(Clone, Serialize)]
pub(super) struct MasterRuntime {
    pub proposal: Option<MasterProposal>,
    pub analysis: Option<MasterAnalysis>,
    pre_master_analysis: Option<MasterAnalysis>,
    reference: Option<MasterReferenceView>,
    pub translation: String,
    pub match_loudness: bool,
    #[serde(skip)]
    reference_audio: Option<Audio>,
}
impl Default for MasterRuntime {
    fn default() -> Self {
        Self {
            proposal: None,
            analysis: None,
            pre_master_analysis: None,
            reference: None,
            translation: "bypass".into(),
            match_loudness: true,
            reference_audio: None,
        }
    }
}
impl MasterRuntime {
    pub fn invalidate(&mut self) {
        self.proposal = None;
        self.analysis = None;
        self.pre_master_analysis = None;
    }
}
fn measured(
    shared: &Shared,
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    revision: u64,
    mode: &str,
) -> Result<MasterAnalysis> {
    // Stream through the same Renderer; never allocate programme-length PCM.
    let (metrics, spectral) = stempilot_core::master_analysis::measure_controlled(p, audios, mode, &mut || shared.jobs.cancelled(), &mut |n, total| shared.jobs.progress(n, Some(total), "frames medidos"))?;
    let issues = if p.feature_flags.mix_doctor {
        doctor::with_master_fixes(
            doctor::diagnose(p, &metrics, &spectral),
            &p.mix.mastering,
            p.sample_rate,
        )
    } else {
        vec![]
    };
    Ok(MasterAnalysis {
        metrics,
        spectral,
        doctor: issues,
        scope: "full_program",
        revision,
    })
}
fn target(data: &Value, p: &Project) -> Result<master_plan::MasterTarget> {
    match data.get("target") {
        None => Ok(p.mix.master_target.clone()),
        Some(Value::String(name)) => master_plan::target_preset(name),
        Some(v) => {
            let target: master_plan::MasterTarget =
                serde_json::from_value(v.clone()).map_err(|_| "Target inválido")?;
            master_plan::validate_target(&target)?;
            Ok(target)
        }
    }
}
fn verify<'a>(guard: &'a mut Option<Session>, id: &str, revision: u64) -> Result<&'a mut Session> {
    let s = guard.as_mut().ok_or("Projeto fechado")?;
    if s.project.id != id || s.revision != revision {
        return Err("O projeto mudou durante a análise; prepare novamente".into());
    }
    Ok(s)
}
fn comparison_target(runtime: &MasterRuntime) -> Option<f64> {
    let metrics = runtime
        .analysis
        .iter()
        .map(|m| &m.metrics)
        .chain(runtime.pre_master_analysis.iter().map(|m| &m.metrics))
        .chain(runtime.proposal.iter().map(|p| &p.analysis.metrics))
        .chain(runtime.reference.iter().map(|r| &r.metrics));
    metrics
        .filter_map(|m| {
            m.integrated_lufs
                .map(|lufs| lufs + m.true_peak_dbtp.map(|p| (-0.5 - p).min(0.0)).unwrap_or(0.0))
        })
        .reduce(f64::min)
}
fn matched_gain(target: Option<f64>, compared: &loudness::LoudnessMetrics, enabled: bool) -> f64 {
    if !enabled {
        return 1.0;
    }
    match (target, compared.integrated_lufs) {
        (Some(target), Some(current)) => amp((target - current).min(0.0)),
        _ => 1.0,
    }
}
fn load_reference(s: &mut Session) -> Result<()> {
    let metadata = s
        .project
        .master_reference
        .as_ref()
        .ok_or("Carregue uma faixa de referência")?;
    if s.mastering.reference.as_ref().map(|r| &r.sha256) == Some(&metadata.sha256)
        && s.mastering.reference_audio.is_some()
    {
        return Ok(());
    }
    let path = project::safe_audio(&s.root, &metadata.file)?;
    if audio::hash(&path)? != metadata.sha256 {
        return Err("Referência alterada ou corrompida".into());
    }
    let (a, _) = pcm_cache::load_controlled(&s.root, &path, &metadata.sha256, s.project.sample_rate, &mut || false, &mut |_| {})?;
    s.mastering.reference = Some(MasterReferenceView {
        name: metadata.name.clone(),
        sha256: metadata.sha256.clone(),
        metrics: loudness::analyze(&a)?,
        spectral: analysis::analyze(&a),
    });
    s.mastering.reference_audio = Some(a);
    Ok(())
}
fn compare(shared: &Shared, s: &mut Session, mode: &str) -> Result<()> {
    if mode == "current" {
        let gain = s
            .mastering
            .analysis
            .as_ref()
            .map(|a| {
                matched_gain(
                    comparison_target(&s.mastering),
                    &a.metrics,
                    s.mastering.match_loudness,
                )
            })
            .unwrap_or(1.0);
        load_audio(
            shared,
            s,
            &s.project.mix,
            &s.project.automation,
            false,
            gain,
        )?;
        s.comparison = mode.into();
        return Ok(());
    }
    if s.mastering.analysis.is_none() {
        return Err("Analise a master atual antes de comparar".into());
    }
    let (mix, sources, automation, metrics) = match mode {
        "master_proposal" => {
            let q = s
                .mastering
                .proposal
                .as_ref()
                .ok_or("Nenhuma proposta Master pronta")?;
            if q.base_revision != s.revision {
                return Err("Proposta obsoleta".into());
            }
            let mut mix = s.project.mix.clone();
            mix.mastering = q.state.clone();
            (
                mix,
                s.audios.clone(),
                s.project.automation.clone(),
                q.analysis.metrics.clone(),
            )
        }
        "pre_master" => {
            let a = s
                .mastering
                .pre_master_analysis
                .as_ref()
                .ok_or("Execute Analisar para medir o pré-master")?;
            let mut mix = s.project.mix.clone();
            mix.mastering.enabled = false;
            (
                mix,
                s.audios.clone(),
                s.project.automation.clone(),
                a.metrics.clone(),
            )
        }
        "reference" => {
            load_reference(s)?;
            let audio = s
                .mastering
                .reference_audio
                .clone()
                .ok_or("Referência indisponível")?;
            let mut mix = Mix::default();
            mix.master = 0.0;
            mix.tracks.insert("reference".into(), Processing::default());
            mix.routing.insert("reference".into(), "music_bus".into());
            (
                mix,
                BTreeMap::from([("reference".into(), audio)]),
                vec![],
                s.mastering.reference.as_ref().unwrap().metrics.clone(),
            )
        }
        _ => return Err("Modo de comparação Master inválido".into()),
    };
    let mut renderer = Renderer::new(&sources, &mix, &automation, s.project.sample_rate)?;
    renderer.set_translation(if s.project.feature_flags.translation_lab {
        &s.mastering.translation
    } else {
        "bypass"
    })?;
    shared.player.send(Control::Load(
        Box::new(renderer),
        false,
        matched_gain(
            comparison_target(&s.mastering),
            &metrics,
            s.mastering.match_loudness,
        ),
    ));
    s.comparison = mode.into();
    Ok(())
}
pub(super) fn prepare_online(
    shared: &Shared,
    project_id: &str,
    revision: u64,
    plan: master_plan::MasterPlan,
    requested_target: master_plan::MasterTarget,
) -> Result<Value> {
    let (project, audios) = {
        let mut guard = shared.session.lock().map_err(error)?;
        let s = verify(&mut guard, project_id, revision)?;
        (s.project.clone(), s.audios.clone())
    };
    finish_proposal(
        shared,
        &project,
        &audios,
        revision,
        plan,
        requested_target,
        None,
        false,
    )
}
fn finish_proposal(
    shared: &Shared,
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    revision: u64,
    plan: master_plan::MasterPlan,
    target: master_plan::MasterTarget,
    before: Option<MasterAnalysis>,
    refine_loudness: bool,
) -> Result<Value> {
    let plan = if refine_loudness {
        stempilot_core::master_analysis::fit_loudness(p,audios,&plan,&target,&mut || shared.jobs.cancelled(),&mut |n,total|shared.jobs.progress(n,Some(total),"frames · ajuste ao target"))?
    } else { plan };
    let state = master_plan::validate_plan(&p.mix.mastering, &plan, p.sample_rate)?;
    let current = match before {
        Some(analysis) => analysis,
        None => measured(shared, p, audios, revision, "master")?,
    };
    let pre = if !p.mix.mastering.enabled {
        current.clone()
    } else {
        measured(shared, p, audios, revision, "pre_master")?
    };
    let mut candidate = p.clone();
    candidate.mix.mastering = state.clone();
    candidate.mix.master_target = target.clone();
    let after = measured(shared, &candidate, audios, revision, "master")?;
    let mut guard = shared.session.lock().map_err(error)?;
    let s = verify(&mut guard, &p.id, revision)?;
    // Replacing a draft must never leave the old draft playing under a new label.
    load_audio(shared, s, &s.project.mix, &s.project.automation, false, 1.0)?;
    s.comparison = "current".into();
    s.mastering.analysis = Some(current.clone());
    s.mastering.pre_master_analysis = Some(pre);
    s.mastering.proposal = Some(MasterProposal {
        plan,
        state,
        target,
        analysis: after,
        current_analysis: current,
        base_revision: revision,
    });
    compare(shared, s, "current")?;
    Ok(session_json(s))
}
pub(super) fn handle(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    let (p, audios, revision, root, reference_bytes) = {
        let guard = shared.session.lock().map_err(error)?;
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        if !s.project.feature_flags.mastering_v2
            && !["master_flags", "master_export", "master_compare"].contains(&op)
        {
            return Err(
                "Mastering 2 está desativado nas feature flags; o estado foi preservado".into(),
            );
        }
        (
            s.project.clone(),
            s.audios.clone(),
            s.revision,
            s.root.clone(),
            s.mastering.reference_audio.as_ref().map(Audio::bytes).unwrap_or(0),
        )
    };
    match op {
        "master_analyze" => {
            if audios.is_empty() {
                return Err("Importe áudio antes de analisar".into());
            }
            let analysis = measured(shared, &p, &audios, revision, "master")?;
            let pre = if p.mix.mastering.enabled {
                measured(shared, &p, &audios, revision, "pre_master")?
            } else {
                analysis.clone()
            };
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            s.mastering.analysis = Some(analysis);
            s.mastering.pre_master_analysis = Some(pre);
            if s.project.master_reference.is_some() {
                load_reference(s)?;
            }
            Ok(session_json(s))
        }
        "master_propose" => {
            if audios.is_empty() {
                return Err("Importe áudio antes de propor uma master".into());
            }
            let kind = data["kind"].as_str().unwrap_or("auto");
            let requested_target = target(&data, &p)?;
            let analysis = measured(shared, &p, &audios, revision, "master")?;
            let plan = match kind {
                "auto" => master_plan::auto_master(
                    &p.mix.mastering,
                    &analysis.metrics,
                    &analysis.spectral,
                    &requested_target,
                    data["style"].as_str().unwrap_or("Natural"),
                )?,
                "preset" => master_plan::preset_plan(
                    &p.mix.mastering,
                    data["style"].as_str().unwrap_or("Natural"),
                    p.sample_rate,
                )?,
                "command" => master_plan::command(
                    &p.mix.mastering,
                    &analysis.metrics,
                    required_str(&data, "text")?,
                )?,
                "macro" => master_plan::macro_plan(
                    &p.mix.mastering,
                    required_str(&data, "name")?,
                    number(&data, "value")?,
                    p.sample_rate,
                )?,
                "plan" => serde_json::from_value(data["plan"].clone())
                    .map_err(|_| "Master Plan JSON incompatível")?,
                "reference" => {
                    let mut guard = shared.session.lock().map_err(error)?;
                    let s = verify(&mut guard, &p.id, revision)?;
                    load_reference(s)?;
                    let r = s.mastering.reference.as_ref().unwrap();
                    master_plan::reference_plan(
                        &p.mix.mastering,
                        &analysis.metrics,
                        &analysis.spectral,
                        &r.metrics,
                        &r.spectral,
                        p.sample_rate,
                    )?
                }
                _ => return Err("Tipo de proposta Master desconhecido".into()),
            };
            finish_proposal(
                shared,
                &p,
                &audios,
                revision,
                plan,
                requested_target,
                Some(analysis),
                ["auto", "reference"].contains(&kind),
            )
        }
        "master_preview" | "master_compare" | "master_translation" => {
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            if let Some(enabled) = data["match_loudness"].as_bool() {
                s.mastering.match_loudness = enabled;
            }
            let mode = if op == "master_preview" {
                "master_proposal".into()
            } else if op == "master_translation" {
                if !s.project.feature_flags.translation_lab {
                    return Err("Translation Lab desativado".into());
                }
                let preset = required_str(&data, "preset")?;
                if !translation::PRESETS.contains(&preset) {
                    return Err("Simulação não suportada".into());
                }
                s.mastering.translation = preset.into();
                if ["current", "master_proposal", "pre_master", "reference"]
                    .contains(&s.comparison.as_str())
                {
                    s.comparison.clone()
                } else {
                    "current".into()
                }
            } else {
                required_str(&data, "mode")?.into()
            };
            compare(shared, s, &mode)?;
            if op == "master_preview" {
                shared.player.send(Control::Play);
            }
            Ok(session_json(s))
        }
        "master_apply" => {
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            let q = s
                .mastering
                .proposal
                .clone()
                .ok_or("Nenhuma proposta Master pronta")?;
            if q.base_revision != s.revision {
                return Err("A mix mudou; prepare outra master".into());
            }
            let state = master_plan::validate_plan(
                &s.project.mix.mastering,
                &q.plan,
                s.project.sample_rate,
            )?;
            let backup = s.project.clone();
            let runtime = s.mastering.clone();
            let old_revision = s.revision;
            let comparison = s.comparison.clone();
            s.project.mix.mastering = state;
            s.project.mix.master_target = q.target;
            s.project.master_plans.push(q.plan.clone());
            s.project.snapshot(&q.plan.goal, None);
            s.project.versions.last_mut().unwrap().master_plan = Some(q.plan.clone());
            s.project.message("master_engineer", &q.plan.summary);
            if let Err(e) = persist(shared, s) {
                s.project = backup;
                s.mastering = runtime;
                s.revision = old_revision;
                s.comparison = comparison;
                return Err(e);
            }
            Ok(session_json(s))
        }
        "master_reject" => {
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            s.mastering.proposal = None;
            compare(shared, s, "current")?;
            Ok(session_json(s))
        }
        "master_reference_load" => {
            let path = Path::new(required_str(&data, "path")?);
            let hash = audio::hash(path)?;
            let root = shared.session.lock().map_err(error)?.as_ref().ok_or("Abra um projeto")?.root.clone();
            let (a, _) = pcm_cache::load_controlled(&root, path, &hash, p.sample_rate, &mut || shared.jobs.cancelled(), &mut |n| shared.jobs.progress(n, None, "bytes PCM da referência"))?;
            let metrics = loudness::analyze(&a)?;
            let spectral = analysis::analyze(&a);
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("wav")
                .to_lowercase();
            if !audio::IMPORT_EXTENSIONS.contains(&ext.as_str()) {
                return Err("Formato de referência não suportado".into());
            }
            let relative = format!("audio/reference-{}.{}", id(), ext);
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            fs::copy(path, s.root.join(&relative))
                .map_err(|_| "Não foi possível preservar referência local")?;
            if audio::hash(&s.root.join(&relative))? != hash {
                let _ = fs::remove_file(s.root.join(&relative));
                return Err("A referência mudou durante a cópia".into());
            }
            let previous = s.project.master_reference.clone();
            s.project.master_reference = Some(MasterReference {
                name: name.clone(),
                file: relative.clone(),
                sha256: hash.clone(),
            });
            if let Err(e) = project::save(&s.root, &s.project) {
                s.project.master_reference = previous;
                let _ = fs::remove_file(s.root.join(&relative));
                return Err(e);
            }
            s.mastering.reference = Some(MasterReferenceView {
                name,
                sha256: hash,
                metrics,
                spectral,
            });
            s.mastering.reference_audio = Some(a);
            Ok(session_json(s))
        }
        "master_export" => {
            let options: master_export::ExportOptions =
                serde_json::from_value(data).map_err(|_| "Opções de export inválidas")?;
            let expected = master_export::streaming_working_buffer_bytes();
            let original_bytes = shared.reference.lock().map_err(error)?
                .as_ref().map(|r| r.audio.bytes()).unwrap_or(0);
            if audios
                .values()
                .map(Audio::bytes)
                .sum::<usize>()
                .saturating_add(reference_bytes)
                .saturating_add(original_bytes)
                .saturating_add(expected)
                > project::MEMORY_BUDGET
            {
                return Err("PCM residente próximo do limite do projeto; descarregue referências ou comparações para liberar margem de export".into());
            }
            let (path, report_path, report) = master_export::export_controlled(&root, &p, &audios, &options, &mut || shared.jobs.cancelled(), &mut |n, total, phase| shared.jobs.progress(n, Some(total), phase))?;
            Ok(
                json!({"path":path.to_string_lossy(),"report_path":report_path.to_string_lossy(),"report":report}),
            )
        }
        "master_flags" => {
            let mut updated =
                serde_json::to_value(&p.feature_flags).map_err(|_| "Flags inválidas")?;
            let changes = data["flags"].as_object().ok_or("Informe flags")?;
            for (k, v) in changes {
                if !v.is_boolean() || updated.get(k).is_none() {
                    return Err("Feature flag desconhecida".into());
                }
                updated[k] = v.clone();
            }
            let flags: FeatureFlags =
                serde_json::from_value(updated).map_err(|_| "Flags inválidas")?;
            let mut guard = shared.session.lock().map_err(error)?;
            let s = verify(&mut guard, &p.id, revision)?;
            let backup = s.project.clone();
            let runtime = s.mastering.clone();
            let old_revision = s.revision;
            let comparison = s.comparison.clone();
            s.project.feature_flags = flags;
            if let Err(e) = persist(shared, s) {
                s.project = backup;
                s.mastering = runtime;
                s.revision = old_revision;
                s.comparison = comparison;
                return Err(e);
            }
            Ok(session_json(s))
        }
        "master_explain" => {
            let version = &p.versions[p.version_index];
            let text = if let Some(plan) = &version.master_plan {
                format!(
                    "{}\n{}\n{}",
                    plan.goal,
                    plan.summary,
                    plan.actions
                        .iter()
                        .map(|a| format!(
                            "{} · {} {} {}: {}",
                            a.module, a.parameter, a.operation, a.value, a.reason
                        ))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            } else {
                "A versão atual não foi criada por um Master Plan; consulte o histórico da mix e os parâmetros confirmados.".into()
            };
            Ok(json!({"text":text}))
        }
        _ => Err("Operação Master desconhecida".into()),
    }
}
/// Prepared online context contains measurements and parameters only, no PCM/filesystem paths.
pub(super) fn online_context(
    shared: &Shared,
    data: &Value,
) -> Result<(Value, String, u64, master_plan::MasterTarget)> {
    let (p, audios, revision) = {
        let guard = shared.session.lock().map_err(error)?;
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        if !s.project.feature_flags.mastering_v2 || !s.project.feature_flags.ai_master_engineer {
            return Err("AI Master Engineer desativado".into());
        }
        (s.project.clone(), s.audios.clone(), s.revision)
    };
    let m = measured(shared, &p, &audios, revision, "master")?;
    let requested_target = target(data, &p)?;
    Ok((
        ai::master_context(&p.mix.mastering, &m.metrics, &m.spectral, &requested_target),
        p.id,
        revision,
        requested_target,
    ))
}
