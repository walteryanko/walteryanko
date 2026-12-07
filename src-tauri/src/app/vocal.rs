//! Vocal workspace orchestration. All DSP remains in stempilot-core.
use super::*;
use stempilot_core::vocal as v;
#[derive(Clone, Default)]
pub(super) struct Runtime {
    selected: Option<String>,
    context: Option<String>,
    analyses: BTreeMap<String, v::analysis::Analysis>,
    draft: Option<Draft>,
    last_export: Option<v::export::Report>,
    cache_hits: usize,
}
#[derive(Clone)]
struct Draft {
    plan: v::plan::VocalMixPlan,
    mix: Mix,
    before: Mix,
    revision: u64,
    previewed: bool,
    before_lufs: Option<f64>,
    after_lufs: Option<f64>,
}
pub(super) fn invalidate(s: &mut Session) {
    s.vocal.draft = None;
}
pub(super) fn view(s: &Session) -> Value {
    let id = s
        .vocal
        .selected
        .as_ref()
        .filter(|id| s.audios.contains_key(*id))
        .or(s.project.selected_track.as_ref());
    let mut analysis = id.and_then(|id| s.vocal.analyses.get(id)).map(|a| {
        let mut a = a.clone();
        let hop = (a.frames.len() / 4000).max(1);
        a.frames = a.frames.into_iter().step_by(hop).collect();
        a
    });
    if let (Some(a), Some(ctx)) = (
        &mut analysis,
        s.vocal
            .context
            .as_ref()
            .and_then(|id| s.vocal.analyses.get(id)),
    ) {
        let candidates =
            v::analysis::masking(id.and_then(|id| s.vocal.analyses.get(id)).unwrap_or(a), ctx);
        a.issues.extend(candidates);
    }
    let state = id
        .and_then(|id| {
            s.vocal
                .draft
                .as_ref()
                .and_then(|d| d.mix.vocal.tracks.get(id))
                .or_else(|| s.project.mix.vocal.tracks.get(id))
        })
        .cloned()
        .unwrap_or_default();
    let envelope: Vec<_> = state
        .curves
        .iter()
        .step_by((state.curves.len() / 2000).max(1))
        .copied()
        .collect();
    json!({"selected":id,"context":s.vocal.context,"analysis":analysis,"analyzed":s.vocal.analyses.keys().collect::<Vec<_>>(),"state":state,"envelope":envelope,"modes":v::MODES,"roles":v::ROLES,"cache_hits":s.vocal.cache_hits,"draft":s.vocal.draft.as_ref().map(|d|json!({"plan":d.plan,"previewed":d.previewed,"before_lufs":d.before_lufs,"after_lufs":d.after_lufs})),"last_export":s.vocal.last_export})
}
fn analyze(shared: &Shared, s: &mut Session, id: &str) -> Result<v::analysis::Analysis> {
    if let Some(a) = s.vocal.analyses.get(id) {
        s.vocal.cache_hits += 1;
        return Ok(a.clone());
    }
    let t = s
        .project
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or("Track não encontrada")?;
    let file = project::private_dir(&s.root, "cache")?.join(format!(
        "vocal-v3-{}-{}.json",
        t.sha256, s.project.sample_rate
    ));
    if fs::metadata(&file).is_ok_and(|m| m.len() < 32 * 1024 * 1024) {
        if let Ok(bytes) = fs::read(&file) {
            if let Ok(a) = serde_json::from_slice::<v::analysis::Analysis>(&bytes) {
                if a.version == 2 && a.duration == s.audios[id].duration() && !a.frames.is_empty() {
                    s.vocal.cache_hits += 1;
                    s.vocal.analyses.insert(id.into(), a.clone());
                    return Ok(a);
                }
            }
        }
    }
    let a = v::analysis::analyze(
        s.audios.get(id).ok_or("Áudio não carregado")?,
        &mut || shared.jobs.cancelled(),
        &mut |n, total| shared.jobs.progress(n, Some(total), "samples analisadas"),
    )?;
    if a.frames.len() < 80000 {
        project::atomic_json(&file, &a)?
    }
    s.vocal.analyses.insert(id.into(), a.clone());
    Ok(a)
}
fn prepare(
    shared: &Shared,
    s: &mut Session,
    plan: v::plan::VocalMixPlan,
    mut mix: Mix,
) -> Result<()> {
    let affected: Vec<_> = mix.vocal.tracks.keys().cloned().collect();
    for id in &affected {
        let a = analyze(shared, s, id)?;
        let context = mix.vocal.tracks[id].context.clone();
        let ca = if let Some(ref c) = context {
            Some(analyze(shared, s, c)?)
        } else {
            None
        };
        let state = mix.vocal.tracks.get_mut(id).unwrap();
        state.noise_floor = a.noise_floor.clamp(-100., -20.);
        v::analysis::prepare(state, &a, ca.as_ref())?;
    }
    stempilot_core::plan::validate_mix(&mix, s.project.sample_rate)?;
    let mut before = s.project.mix.clone();
    for id in &affected {
        if let Some(p) = before.tracks.get_mut(id) {
            let (gain, pan, mute, solo) = (p.gain, p.pan, p.mute, p.solo);
            *p = Processing::default();
            p.gain = gain;
            p.pan = pan;
            p.mute = mute;
            p.solo = solo;
        }
        before.vocal.tracks.remove(id);
    }
    s.vocal.draft = Some(Draft {
        plan,
        mix,
        before,
        revision: s.revision,
        previewed: false,
        before_lufs: None,
        after_lufs: None,
    });
    Ok(())
}
pub(super) fn handle(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Crie ou abra um projeto StemPilot")?;
    let id = data["id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| s.vocal.selected.clone())
        .or_else(|| s.project.selected_track.clone())
        .or_else(|| s.project.tracks.first().map(|t| t.id.clone()))
        .ok_or("Importe uma faixa vocal")?;
    if !s.audios.contains_key(&id) {
        return Err("Track inexistente".into());
    }
    let backup = s.project.clone();
    let runtime = s.vocal.clone();
    let comparison = s.comparison.clone();
    let result: Result<()> = (|| {
        match op {
            "vocal_select" => {
                s.vocal.selected = Some(id.clone());
                s.vocal.context = data["context"].as_str().map(str::to_owned);
                if s.vocal
                    .context
                    .as_ref()
                    .is_some_and(|c| c == &id || !s.audios.contains_key(c))
                {
                    return Err("Contexto inválido".into());
                }
            }
            "vocal_analyze" => {
                s.vocal.selected = Some(id.clone());
                analyze(shared, s, &id)?;
                if let Some(c) = s.vocal.context.clone() {
                    analyze(shared, s, &c)?;
                }
            }
            "vocal_plan" => {
                let a = analyze(shared, s, &id)?;
                let p = if let Some(p) = data.get("plan") {
                    serde_json::from_value(p.clone()).map_err(|_| "JSON VocalMixPlan inválido")?
                } else {
                    {
                        let intent = data["intent"].as_str().unwrap_or("Mix my vocal");
                        let mut plan = v::plan::local(&id, intent, &a, &s.project.mix);
                        let lower = intent.to_lowercase();
                        if (lower.contains("double") || lower.contains("backing"))
                            && (lower.contains("larg") || lower.contains("wide"))
                        {
                            plan.operations=s.project.tracks.iter().filter(|t|["double","double_l","double_r","backing_vocal","harmony"].contains(&t.role.as_str())).enumerate().map(|(i,t)|v::plan::op("pan",&t.id,json!({"position":if t.role=="double_l"{-0.6}else if t.role=="double_r"{0.6}else if i%2==0{-0.6}else{0.6}}),"Distribui doubles/backings por pan; sem inverter fase.")).collect();
                            if plan.operations.is_empty() {
                                return Err(
                                    "Defina as funções dos doubles/backings antes de criar width"
                                        .into(),
                                );
                            }
                        }
                        plan
                    }
                };
                let mix = v::plan::apply(&p, &s.project.mix, s.project.sample_rate)?;
                prepare(shared, s, p, mix)?;
            }
            "vocal_prepare" => {
                let mut state: v::State = serde_json::from_value(data["state"].clone())
                    .map_err(|_| "Parâmetros vocais inválidos")?;
                state.curves.clear();
                state.context = s.vocal.context.clone();
                v::validate(&state)?;
                let mut mix = s.project.mix.clone();
                if let Some(p) = data.get("processing") {
                    mix.tracks.insert(
                        id.clone(),
                        serde_json::from_value::<Processing>(p.clone())
                            .map_err(|_| "Processing manual inválido")?,
                    );
                }
                mix.vocal.tracks.insert(id.clone(), state);
                let a = analyze(shared, s, &id)?;
                let mut p = v::plan::local(&id, "Manual Edit", &a, &mix);
                let mut clean = mix.vocal.tracks[&id].clone();
                clean.curves.clear();
                p.operations=vec![v::plan::op("vocal_state",&id,json!({"state":clean}),"Módulos locais e região validados. Valores explícitos; nenhuma mudança aplicada ainda."),v::plan::op("track_chain",&id,json!({"state":mix.tracks[&id]}),"EQ, compressor, saturação e reverb do renderer StemPilot existente.")];
                prepare(shared, s, p, mix)?;
            }
            "vocal_tighten" => {
                let lead = s
                    .project
                    .mix
                    .vocal
                    .lead
                    .clone()
                    .ok_or("Defina o Lead primeiro")?;
                let a = analyze(shared, s, &lead)?;
                let ids: Vec<_> = s
                    .project
                    .tracks
                    .iter()
                    .filter(|t| t.id != lead && v::ROLES.contains(&t.role.as_str()))
                    .map(|t| t.id.clone())
                    .collect();
                if ids.is_empty() {
                    return Err("Importe doubles/backings/harmonies e defina as funções".into());
                };
                let mut operations = vec![];
                for id in ids {
                    let b = analyze(shared, s, &id)?;
                    let alignment =
                        v::timing::align(&a, &b, data["intensity"].as_str().unwrap_or("Natural"))?;
                    let old = s
                        .project
                        .mix
                        .vocal
                        .tracks
                        .get(&id)
                        .map(|s| s.offset)
                        .unwrap_or(0.);
                    operations.push(v::plan::op("timing",&id,json!({"offset":(alignment.offset_ms+s.project.mix.vocal.tracks.get(&lead).map(|s|s.offset).unwrap_or(0.)*match data["intensity"].as_str().unwrap_or("Natural"){"Natural"=>0.5,"Tight"=>0.8,_=>1.}+(old*match data["intensity"].as_str().unwrap_or("Natural"){"Natural"=>0.5,"Tight"=>0.2,_=>0.})).clamp(-500.,500.)}),&alignment.evidence));
                }
                let p=v::plan::VocalMixPlan{analysis_summary:"Alinhamento aproximado de envelopes de frases ao Lead".into(),problems:vec![],intent:"Tighten Stack".into(),operations,confidence:0.7,warnings:vec!["Deslocamento global, sem time stretch ou edição de fonemas. Natural aplica 50%.".into()]};
                let mix = v::plan::apply(&p, &s.project.mix, s.project.sample_rate)?;
                prepare(shared, s, p, mix)?;
            }
            "vocal_prominence" => {
                let amount = number(&data, "amount")?;
                v::range(amount, 0., 1.)?;
                let p0 = &s.project.mix.tracks[&id];
                let operations = vec![
                    v::plan::op(
                        "gain",
                        &id,
                        json!({"db":(p0.gain+(amount-0.5)*4.).clamp(-18.,9.)}),
                        "Prominence: ganho limitado, combinado com timbre e dinâmica.",
                    ),
                    v::plan::op(
                        "eq",
                        &id,
                        json!({"frequency":2500.,"gain":(amount-0.5)*4.,"q":0.707}),
                        "Prominence: presença moderada; não afirma resolver mascaramento.",
                    ),
                    v::plan::op(
                        "compressor",
                        &id,
                        json!({"enabled":true,"threshold":-22.,"ratio":1.5+amount*1.5,"attack":20.,"release":140.}),
                        "Prominence: estabilização suave de frases.",
                    ),
                ];
                let p = v::plan::VocalMixPlan {
                    analysis_summary: "Macro musical com alterações explícitas".into(),
                    problems: vec![],
                    intent: "Prominence".into(),
                    operations,
                    confidence: 0.8,
                    warnings: vec!["Confira a relação vocal/instrumental em A/B.".into()],
                };
                let mix = v::plan::apply(&p, &s.project.mix, s.project.sample_rate)?;
                prepare(shared, s, p, mix)?;
            }
            "vocal_width" => {
                let amount = number(&data, "amount")?;
                v::range(amount, 0., 0.8)?;
                let mut operations = vec![];
                let ids: Vec<_> = s
                    .project
                    .tracks
                    .iter()
                    .filter(|t| {
                        v::ROLES.contains(&t.role.as_str())
                            && Some(&t.id) != s.project.mix.vocal.lead.as_ref()
                            && t.role != "lead_vocal"
                    })
                    .collect();
                for (i, t) in ids.iter().enumerate() {
                    let direction = if t.role == "double_l" {
                        -1.
                    } else if t.role == "double_r" {
                        1.
                    } else if i % 2 == 0 {
                        -1.
                    } else {
                        1.
                    };
                    operations.push(v::plan::op(
                        "pan",
                        &t.id,
                        json!({"position":direction*amount}),
                        "Pan de doubles/backings; não usa inversão de fase nem Haas.",
                    ));
                }
                let p = v::plan::VocalMixPlan {
                    analysis_summary: "Width por pan do stack".into(),
                    problems: vec![],
                    intent: "Vocal Width".into(),
                    operations,
                    confidence: 0.9,
                    warnings: vec![
                        "Verifique o balanço em mono no Translation Lab existente.".into()
                    ],
                };
                let mix = v::plan::apply(&p, &s.project.mix, s.project.sample_rate)?;
                prepare(shared, s, p, mix)?;
            }
            "vocal_lead" => {
                s.project.mix.vocal.lead = Some(id.clone());
                if let Some(t) = s.project.tracks.iter_mut().find(|t| t.id == id) {
                    t.role = "lead_vocal".into();
                }
                project::sync_routing(&mut s.project);
                s.project.snapshot("Vocal Lead", None);
                persist(shared, s)?;
            }
            "vocal_preview" => {
                let mut d = s
                    .vocal
                    .draft
                    .clone()
                    .ok_or("Crie um plano antes do Preview")?;
                if d.revision != s.revision {
                    return Err("Plano desatualizado; gere novamente".into());
                }
                let before = v::export::measure(
                    &s.audios,
                    &d.before,
                    &s.project.automation,
                    s.project.sample_rate,
                    &mut || shared.jobs.cancelled(),
                    &mut |n, t| shared.jobs.progress(n, Some(t), "A/B original"),
                )?;
                let after = v::export::measure(
                    &s.audios,
                    &d.mix,
                    &s.project.automation,
                    s.project.sample_rate,
                    &mut || shared.jobs.cancelled(),
                    &mut |n, t| shared.jobs.progress(n, Some(t), "A/B processado"),
                )?;
                d.before_lufs = before.integrated_lufs.or(before.rms_dbfs);
                d.after_lufs = after.integrated_lufs.or(after.rms_dbfs);
                d.previewed = true;
                let norm = amp(
                    (d.before_lufs.unwrap_or(-24.) - d.after_lufs.unwrap_or(-24.)).clamp(-6., 6.),
                );
                load_audio(shared, s, &d.mix, &s.project.automation, false, norm)?;
                s.comparison = "vocal_processed".into();
                s.vocal.draft = Some(d);
                shared.player.send(Control::Play);
            }
            "vocal_ab" => {
                let d = s.vocal.draft.as_ref().ok_or("Sem Preview")?;
                if !d.previewed {
                    return Err("Execute Preview primeiro".into());
                }
                let original = data["original"].as_bool().unwrap_or(false);
                let norm = if original {
                    1.
                } else {
                    amp(
                        (d.before_lufs.unwrap_or(-24.) - d.after_lufs.unwrap_or(-24.))
                            .clamp(-6., 6.),
                    )
                };
                load_audio(
                    shared,
                    s,
                    if original { &d.before } else { &d.mix },
                    &s.project.automation,
                    false,
                    norm,
                )?;
                s.comparison = if original {
                    "vocal_original"
                } else {
                    "vocal_processed"
                }
                .into();
            }
            "vocal_apply" => {
                let d = s.vocal.draft.clone().ok_or("Sem plano")?;
                if !d.previewed || d.revision != s.revision {
                    return Err("Preview obrigatório ou plano desatualizado".into());
                }
                s.project.mix = d.mix;
                s.project.mix.vocal.plans.push(d.plan.clone());
                if s.project.mix.vocal.plans.len() > 32 {
                    s.project.mix.vocal.plans.remove(0);
                }
                s.project.snapshot(&d.plan.intent, None);
                persist(shared, s)?;
            }
            "vocal_reject" => {
                s.vocal.draft = None;
                s.comparison = "current".into();
                load_audio(shared, s, &s.project.mix, &s.project.automation, false, 1.)?;
            }
            "vocal_bypass" => {
                s.project.mix.vocal.bypass = data["enabled"].as_bool().ok_or("Bypass inválido")?;
                s.project.snapshot("Vocal bypass", None);
                persist(shared, s)?;
            }
            "vocal_snapshot" => {
                if s.vocal.draft.is_some() {
                    return Err("Aplique ou rejeite o Preview antes de salvar snapshot".into());
                }
                let name = data["name"].as_str().unwrap_or("Vocal Edit");
                if name.len() > 100 {
                    return Err("Nome longo demais".into());
                }
                s.project.snapshot(name, None);
                persist(shared, s)?;
            }
            "vocal_listen" => {
                let mut mix = s
                    .vocal
                    .draft
                    .as_ref()
                    .map(|d| d.mix.clone())
                    .unwrap_or_else(|| s.project.mix.clone());
                let state = mix.vocal.tracks.entry(id.clone()).or_default();
                state.enabled = true;
                state.deess = true;
                state.listen = true;
                mix.mastering.enabled = false;
                for (t, p) in &mut mix.tracks {
                    *p = Processing::default();
                    p.mute = t != &id;
                }
                load_audio(shared, s, &mix, &[], false, 1.)?;
                s.comparison = "vocal_sibilance".into();
                shared.player.send(Control::Play);
            }
            "vocal_loop" => {
                let start = number(&data, "start")?;
                let end = number(&data, "end")?;
                v::range(start, 0., s.project.duration())?;
                v::range(end, 0., s.project.duration())?;
                if end <= start {
                    return Err("Região inválida".into());
                }
                shared.player.send(Control::Loop(true, start, end));
                shared.player.send(Control::Seek(start));
                shared.player.send(Control::Play);
            }
            "vocal_export" => {
                if s.vocal.draft.is_some() {
                    return Err("Aplique ou rejeite o Preview antes de exportar".into());
                }
                let scope = data["scope"].as_str().unwrap_or("track");
                let mut mix = s.project.mix.clone();
                mix.mastering.enabled = false;
                let keep: Vec<String> = match scope {
                    "track" => vec![id.clone()],
                    "bus" => s
                        .project
                        .tracks
                        .iter()
                        .filter(|t| v::ROLES.contains(&t.role.as_str()))
                        .map(|t| t.id.clone())
                        .collect(),
                    "mix" => s.audios.keys().cloned().collect(),
                    _ => return Err("Escopo de export inválido".into()),
                };
                if keep.is_empty() {
                    return Err("Bus vocal vazio".into());
                }
                for (t, p) in &mut mix.tracks {
                    p.solo = false;
                    if !keep.contains(t) {
                        p.mute = true;
                    }
                }
                let audio: BTreeMap<_, _> = s
                    .audios
                    .iter()
                    .filter(|(id, _)| keep.contains(id))
                    .map(|(id, a)| (id.clone(), a.clone()))
                    .collect();
                let path = project::private_dir(&s.root, "exports")?.join(format!(
                    "vocal-{}-{}.wav",
                    scope,
                    stempilot_core::id()
                ));
                let report = v::export::write(
                    &path,
                    &audio,
                    &mix,
                    &s.project.automation,
                    s.project.sample_rate,
                    data["sample_rate"]
                        .as_u64()
                        .unwrap_or(s.project.sample_rate as u64) as u32,
                    data["format"].as_str().unwrap_or("pcm24"),
                    &mut || shared.jobs.cancelled(),
                    &mut |n, total| {
                        shared
                            .jobs
                            .progress(n, Some(total), "samples renderizadas/verificadas")
                    },
                )?;
                s.vocal.last_export = Some(report);
            }
            _ => return Err("Ação vocal desconhecida".into()),
        }
        Ok(())
    })();
    if let Err(e) = result {
        s.project = backup;
        s.vocal = runtime;
        s.comparison = comparison;
        return Err(e);
    }
    Ok(session_json(s))
}

pub(super) fn online_context(shared: &Shared, data: &Value) -> Result<(Value, String, u64)> {
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Abra um projeto")?;
    let id = required_str(data, "id")?;
    let a = analyze(shared, s, id)?;
    let t = s
        .project
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or("Track inexistente")?;
    let context = json!({"target":id,"role":t.role,"sample_rate":s.project.sample_rate,"duration":a.duration,"loudness":a.loudness,"noise_floor":a.noise_floor,"dynamics":a.dynamics,"voiced_fraction":a.voiced_fraction,"mean_confidence":a.mean_confidence,"sibilance_hz":a.sibilance_hz,"issues":a.issues,"processing":s.project.mix.tracks[id],"scope":"Original source metrics; no audio, names, lyrics or file paths"});
    Ok((context, s.project.id.clone(), s.revision))
}
pub(super) fn prepare_online(
    shared: &Shared,
    project_id: &str,
    revision: u64,
    p: v::plan::VocalMixPlan,
) -> Result<Value> {
    if shared.jobs.cancelled() {
        return Err("Solicitação cancelada; nada aplicado".into());
    }
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Projeto fechado")?;
    if s.project.id != project_id || s.revision != revision {
        return Err("Projeto mudou durante AI; plano descartado".into());
    }
    let mix = v::plan::apply(&p, &s.project.mix, s.project.sample_rate)?;
    prepare(shared, s, p, mix)?;
    Ok(session_json(s))
}
