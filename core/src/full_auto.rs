//! Local, review-first orchestration. The journal is part of project.json, so
//! committing a step and its artifacts/decisions uses the same atomic save.
//! No provider, export, network request or automatic Apply exists in this module.
use crate::{
    analysis, audio::Audio, doctor, dsp, loudness, master_export, master_plan, model::*, plan,
    project, spectrum, translation, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const STEPS: &[&str] = &[
    "preparing",
    "separating",
    "analyzing",
    "detecting_sections",
    "building_mix",
    "building_master",
    "translation_qa",
];
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageError {
    pub stage: String,
    pub message: String,
    pub at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub metrics: loudness::LoudnessMetrics,
    pub spectral: Metrics,
    pub doctor: Vec<doctor::DoctorIssue>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TranslationCheck {
    pub preset: String,
    pub metrics: loudness::LoudnessMetrics,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FullAutoSession {
    pub format_version: u32,
    pub id: String,
    pub phase: String,
    pub completed: Vec<String>,
    pub errors: Vec<StageError>,
    pub style: String,
    pub source_sha256: Option<String>,
    pub artifacts: Vec<Artifact>,
    pub expected_fingerprint: String,
    pub original: Option<Measurement>,
    pub mix_analysis: Option<Measurement>,
    pub master_analysis: Option<Measurement>,
    pub sections: Vec<spectrum::EstimatedSection>,
    pub mix_plan: Option<MixPlan>,
    pub master_plan: Option<master_plan::MasterPlan>,
    pub candidate_mix: Option<Mix>,
    pub candidate_automation: Vec<Action>,
    pub mix_decision: String,
    pub master_decision: String,
    pub translations: Vec<TranslationCheck>,
    pub updated_at: u64,
}
impl FullAutoSession {
    pub fn new(style: &str) -> Result<Self> {
        if !["NATURAL", "MODERN", "WARM", "PUNCHY", "WIDE", "INTIMATE"].contains(&style) {
            return Err("Direção Full Auto desconhecida".into());
        }
        Ok(Self {
            format_version: 1,
            id: id(),
            phase: "preparing".into(),
            completed: vec![],
            errors: vec![],
            style: style.into(),
            source_sha256: None,
            artifacts: vec![],
            expected_fingerprint: String::new(),
            original: None,
            mix_analysis: None,
            master_analysis: None,
            sections: vec![],
            mix_plan: None,
            master_plan: None,
            candidate_mix: None,
            candidate_automation: vec![],
            mix_decision: "pending".into(),
            master_decision: "pending".into(),
            translations: vec![],
            updated_at: now(),
        })
    }
    pub fn done(&self, step: &str) -> bool {
        self.completed.iter().any(|s| s == step)
    }
    pub fn complete(&mut self, step: &str) {
        if !self.done(step) {
            self.completed.push(step.into());
        }
        self.updated_at = now();
    }
    pub fn fail(&mut self, message: &str, cancelled: bool) {
        self.errors.push(StageError {
            stage: self.phase.clone(),
            message: message.chars().take(500).collect(),
            at: now(),
        });
        self.phase = if cancelled { "cancelled" } else { "failed" }.into();
        self.updated_at = now();
    }
}
/// Excludes history, messages, display names and the journal itself. Detects
/// changes in audio identities, roles, regions, flags, automation and DSP.
pub fn fingerprint(p: &Project) -> Result<String> {
    let tracks: Vec<_> = p
        .tracks
        .iter()
        .map(|t| (&t.id, &t.sha256, &t.role))
        .collect();
    let data = serde_json::to_vec(&(
        &p.id,
        p.sample_rate,
        &tracks,
        &p.mix,
        &p.automation,
        &p.sections,
        &p.feature_flags,
    ))
    .map_err(|_| "Estado incompatível para Full Auto")?;
    Ok(format!("{:x}", Sha256::digest(data)))
}
pub fn check_current(p: &Project) -> Result<()> {
    let f = p
        .full_auto
        .as_ref()
        .ok_or("Nenhuma sessão Full Auto salva")?;
    if !f.expected_fingerprint.is_empty() && f.expected_fingerprint != fingerprint(p)? {
        return Err("O projeto mudou após esta proposta. Os resultados foram preservados; inicie uma nova sessão para recalcular.".into());
    }
    Ok(())
}
pub fn validate(f: &FullAutoSession, sr: u32) -> Result<()> {
    let hash = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
    if f.format_version != 1
        || uuid::Uuid::parse_str(&f.id).is_err()
        || !STEPS
            .iter()
            .chain(["idle", "ready_for_review", "failed", "cancelled"].iter())
            .any(|v| *v == f.phase)
        || f.completed.len() > STEPS.len()
        || f.completed.iter().any(|s| !STEPS.contains(&s.as_str()))
        || f.completed.iter().enumerate().any(|(i, s)| s != STEPS[i])
        || (!f.expected_fingerprint.is_empty() && !hash(&f.expected_fingerprint))
        || f.source_sha256.as_ref().is_some_and(|h| !hash(h))
        || !["NATURAL", "MODERN", "WARM", "PUNCHY", "WIDE", "INTIMATE"].contains(&f.style.as_str())
        || f.errors.len() > 1000
        || f.artifacts.len() > 4
        || !["pending", "applied", "rejected"].contains(&f.mix_decision.as_str())
        || !["pending", "applied", "rejected"].contains(&f.master_decision.as_str())
    {
        return Err("Registro Full Auto inválido; preserve o projeto para recuperação".into());
    }
    if (f.done("analyzing") && f.original.is_none())
        || (f.done("building_mix")
            && (f.mix_plan.is_none() || f.candidate_mix.is_none() || f.mix_analysis.is_none()))
        || (f.done("building_master") && (f.master_plan.is_none() || f.master_analysis.is_none()))
        || (f.done("translation_qa") && f.translations.len() != 5)
        || (f.phase == "ready_for_review" && f.completed.len() != STEPS.len())
    {
        return Err(
            "Checkpoint Full Auto incompleto; resultados preservados para recuperação".into(),
        );
    }
    if let Some(m) = &f.candidate_mix {
        plan::validate_mix(m, sr)?;
    }
    for a in &f.artifacts {
        let path = std::path::Path::new(&a.file);
        let parts: Vec<_> = path.components().collect();
        if parts.len() != 3
            || parts[0].as_os_str() != "separation"
            || !parts
                .iter()
                .all(|p| matches!(p, std::path::Component::Normal(_)))
            || a.sha256.len() != 64
            || !a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || a.bytes == 0
        {
            return Err("Artefato de separação inválido".into());
        }
    }
    Ok(())
}
/// Compatibility full-render API. No production Full Auto stage calls this.
pub fn render_cancel(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Vec<[f32; 2]>> {
    if audios
        .values()
        .map(Audio::bytes)
        .sum::<usize>()
        .saturating_add(master_export::render_buffer_bytes(audios, p.sample_rate))
        > project::MEMORY_BUDGET
    {
        return Err("Sem margem de memória para Full Auto; reduza o projeto".into());
    }
    let mix = master_export::effective_mix(p);
    let mut r = dsp::Renderer::new(audios, &mix, &p.automation, p.sample_rate)?;
    let tail = if mix.tracks.values().any(|t| t.send > 0.) {
        ((mix.reverb.decay + mix.reverb.predelay / 1000.) * p.sample_rate as f64) as usize
    } else {
        0
    };
    let mut frames = Vec::with_capacity(r.duration + tail);
    for i in 0..r.duration + tail {
        if i % 4096 == 0 && cancel() {
            return Err("Full Auto cancelado; etapas concluídas preservadas".into());
        }
        frames.push(r.next_frame());
    }
    if r.fault || r.master_meters().fault {
        return Err("DSP não finito; proposta bloqueada".into());
    }
    Ok(frames)
}
/// Section candidates consume RenderStream; no full PCM or discarded tempo/key work.
pub fn detect_sections(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Vec<spectrum::EstimatedSection>> {
    let stream = crate::master_analysis::RenderStream::new(p, audios, "master")?;
    let mut sections = spectrum::SectionAnalyzer::new(p.sample_rate, 2);
    stream.run(cancel, &mut |frames| {
        for frame in frames {
            sections.push_frame(*frame);
        }
        Ok(())
    })?;
    Ok(sections.finish())
}
/// All five independent monitor meters consume the same single DSP render.
/// No EQ-only codec imitation, output normalisation, Apply or export occurs.
pub fn measure_translation(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Vec<TranslationCheck>> {
    let stream = crate::master_analysis::RenderStream::new(p, audios, "master")?;
    let mut checks = ["mono", "phone", "laptop", "small_speaker", "cheap_earbuds"]
        .into_iter()
        .map(|name| {
            Ok((
                name,
                translation::TranslationMonitor::new(name, p.sample_rate)?,
                loudness::LoudnessAnalyzer::new(p.sample_rate, 2)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut block = [0f32; 4096];
    stream.run(cancel, &mut |frames| {
        for (_, monitor, meter) in &mut checks {
            for (i, frame) in frames.iter().enumerate() {
                let f = monitor.process(*frame);
                block[2 * i] = f[0];
                block[2 * i + 1] = f[1];
            }
            meter.push_interleaved(&block[..frames.len() * 2])?;
        }
        Ok(())
    })?;
    checks
        .into_iter()
        .map(|(name, _, meter)| {
            Ok(TranslationCheck {
                preset: name.into(),
                metrics: meter.finish()?,
            })
        })
        .collect()
}
pub fn measure(
    p: &Project,
    audios: &BTreeMap<String, Audio>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Measurement> {
    let (metrics, spectral) = crate::master_analysis::measure(p, audios, "master", cancel)?;
    let issues = doctor::diagnose(p, &metrics, &spectral);
    Ok(Measurement {
        metrics,
        spectral,
        doctor: issues,
    })
}
pub fn candidate(p: &Project, mastered: bool) -> Result<Project> {
    check_current(p)?;
    let f = p.full_auto.as_ref().unwrap();
    let mut q = p.clone();
    q.mix = f
        .candidate_mix
        .clone()
        .ok_or("Proposta Mix ainda não está pronta")?;
    q.automation = f.candidate_automation.clone();
    // A persisted candidate is not authority to bypass the Plan validator.
    if f.mix_decision == "pending" {
        let (mix, automation) =
            plan::validate_plan(p, f.mix_plan.as_ref().ok_or("Mix Plan ausente")?)?;
        if q.mix != mix
            || serde_json::to_value(&q.automation).ok() != serde_json::to_value(&automation).ok()
        {
            return Err("Proposta Mix diverge do plano validado; recalcule a sessão".into());
        }
    }
    if mastered {
        let plan = f
            .master_plan
            .as_ref()
            .ok_or("Proposta Master ainda não está pronta")?;
        q.mix.mastering = master_plan::validate_plan(&q.mix.mastering, plan, p.sample_rate)?;
    }
    Ok(q)
}
/// Import/separation is supplied by the native adapter. All later stages use the
/// existing core DSP. Every successful stage is saved before the next begins.
pub fn run_remaining(
    p: &mut Project,
    audios: &BTreeMap<String, Audio>,
    save: &mut impl FnMut(&Project) -> Result<()>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<()> {
    check_current(p)?;
    if !p.feature_flags.mastering_v2
        || !p.feature_flags.translation_lab
        || !p.feature_flags.section_intelligence
    {
        return Err("Full Auto requer Master, Translation e Section Intelligence habilitados. O rollback permanece respeitado.".into());
    }
    if audios.is_empty() {
        return Err("Importe stems ou conclua a separação antes de continuar".into());
    }
    for step in &STEPS[2..] {
        if p.full_auto.as_ref().unwrap().done(step) {
            continue;
        }
        if cancel() {
            p.full_auto
                .as_mut()
                .unwrap()
                .fail("Cancelado pelo produtor", true);
            save(p)?;
            return Ok(());
        }
        p.full_auto.as_mut().unwrap().phase = (*step).into();
        save(p)?;
        let result: Result<()> = (|| {
            match *step {
                "analyzing" => {
                    for t in &mut p.tracks {
                        t.metrics =
                            analysis::analyze(audios.get(&t.id).ok_or("Stem não carregada")?);
                    }
                    let m = measure(p, audios, cancel)?;
                    let fp = fingerprint(p)?;
                    let f = p.full_auto.as_mut().unwrap();
                    f.original = Some(m);
                    f.expected_fingerprint = fp;
                }
                "detecting_sections" => {
                    // Suggestions only; no full render or unused BPM/key analysis.
                    let sections = detect_sections(p, audios, cancel)?;
                    p.full_auto.as_mut().unwrap().sections = sections;
                }
                "building_mix" => {
                    let f = p.full_auto.as_ref().unwrap();
                    let mut proposed = f
                        .mix_plan
                        .clone()
                        .unwrap_or_else(|| plan::local_mix(p, &f.style));
                    let (mix, automation) = plan::validate_plan(p, &proposed)?;
                    let mut temp = p.clone();
                    temp.mix = mix.clone();
                    temp.automation = automation;
                    let measured = measure(&temp, audios, cancel)?;
                    let gain =
                        (mix.master - 6. - measured.metrics.sample_peak_dbfs.unwrap_or(-120.))
                            .clamp(-60., 6.);
                    if let Some(a) = proposed.actions.iter_mut().find(|a| {
                        a.track_id == "master" && a.processor == "master" && a.parameter == "gain"
                    }) {
                        a.value = gain;
                        a.operation = "set".into();
                    } else {
                        proposed.actions.push(plan::action(
                            "master",
                            "master",
                            "gain",
                            gain,
                            "Headroom do render medido; direção -6 dBFS",
                        ));
                    }
                    let (mix, automation) = plan::validate_plan(p, &proposed)?;
                    temp.mix = mix.clone();
                    temp.automation = automation.clone();
                    let measured = measure(&temp, audios, cancel)?;
                    let f = p.full_auto.as_mut().unwrap();
                    f.mix_plan = Some(proposed);
                    f.candidate_mix = Some(mix);
                    f.candidate_automation = automation;
                    f.mix_analysis = Some(measured);
                }
                "building_master" => {
                    let mut q = candidate(p, false)?;
                    let f = p.full_auto.as_ref().unwrap();
                    let before = f.mix_analysis.as_ref().ok_or("Análise Mix ausente")?;
                    let style = match f.style.as_str() {
                        "WARM" => "Warm",
                        "PUNCHY" => "Punchy",
                        "MODERN" => "Modern",
                        _ => "Natural",
                    };
                    let proposed = match &f.master_plan {
                        Some(plan) => plan.clone(),
                        None => master_plan::auto_master(
                            &q.mix.mastering,
                            &before.metrics,
                            &before.spectral,
                            &q.mix.master_target,
                            style,
                        )?,
                    };
                    let proposed = if f.master_plan.is_none() {
                        crate::master_analysis::fit_loudness(&q,audios,&proposed,&q.mix.master_target,cancel,&mut |_,_| {})?
                    } else { proposed };
                    q.mix.mastering =
                        master_plan::validate_plan(&q.mix.mastering, &proposed, p.sample_rate)?;
                    let m = measure(&q, audios, cancel)?;
                    if m.metrics.clipped_samples > 0
                        || m.metrics.true_peak_dbtp.is_some_and(|v| v > 0.)
                    {
                        return Err(
                            "Picos inseguros na proposta Master; revise o plano antes de continuar"
                                .into(),
                        );
                    }
                    let f = p.full_auto.as_mut().unwrap();
                    f.master_plan = Some(proposed);
                    f.master_analysis = Some(m);
                }
                "translation_qa" => {
                    let q = candidate(p, true)?;
                    let checks = measure_translation(&q, audios, cancel)?;
                    p.full_auto.as_mut().unwrap().translations = checks;
                }
                _ => unreachable!(),
            }
            Ok(())
        })();
        if let Err(e) = result {
            p.full_auto.as_mut().unwrap().fail(&e, cancel());
            save(p)?;
            return Err(e);
        }
        p.full_auto.as_mut().unwrap().complete(step);
        save(p)?;
    }
    p.full_auto.as_mut().unwrap().phase = "ready_for_review".into();
    save(p)
}
/// Explicit decisions alter only the selected scope. Master depends on the mix
/// used to measure it; applying it cannot implicitly apply that Mix proposal.
pub fn apply(p: &mut Project, kind: &str) -> Result<()> {
    check_current(p)?;
    let f = p.full_auto.as_ref().unwrap();
    if f.phase != "ready_for_review" {
        return Err("Conclua o Full Auto antes de aplicar".into());
    }
    let mut q = p.clone();
    match kind {
        "mix" => {
            if f.mix_decision != "pending" {
                return Err("A proposta Mix já foi decidida".into());
            }
            plan::apply(&mut q, f.mix_plan.as_ref().ok_or("Mix Plan ausente")?)?;
            q.full_auto.as_mut().unwrap().mix_decision = "applied".into();
        }
        "master" => {
            if f.mix_decision == "pending" {
                return Err("A Master foi medida sobre a proposta Mix. Aplique a Mix ou rejeite-a e recalcule só a Master.".into());
            }
            if f.master_decision != "pending" {
                return Err("A proposta Master já foi decidida".into());
            }
            let plan = f.master_plan.as_ref().ok_or("Master Plan ausente")?;
            q.mix.mastering = master_plan::validate_plan(&q.mix.mastering, plan, q.sample_rate)?;
            q.master_plans.push(plan.clone());
            q.snapshot(&plan.goal, None);
            q.versions.last_mut().unwrap().master_plan = Some(plan.clone());
            q.full_auto.as_mut().unwrap().master_decision = "applied".into();
        }
        _ => return Err("Escolha Mix ou Master".into()),
    }
    let fp = fingerprint(&q)?;
    q.full_auto.as_mut().unwrap().expected_fingerprint = fp;
    *p = q;
    Ok(())
}
pub fn reject(p: &mut Project, kind: &str) -> Result<()> {
    check_current(p)?;
    let f = p.full_auto.as_mut().ok_or("Nenhuma sessão Full Auto")?;
    match kind {
        "mix" => {
            if f.mix_decision != "pending" {
                return Err("Mix já decidida".into());
            }
            f.mix_decision = "rejected".into();
            f.candidate_mix = Some(p.mix.clone());
            f.candidate_automation = p.automation.clone();
            f.mix_analysis = f.original.clone();
            f.master_plan = None;
            f.master_analysis = None;
            f.translations.clear();
            f.completed
                .retain(|s| !["building_master", "translation_qa"].contains(&s.as_str()));
            f.phase = "idle".into();
        }
        "master" => {
            if f.master_decision != "pending" {
                return Err("Master já decidida".into());
            }
            f.master_decision = "rejected".into();
        }
        _ => return Err("Escolha Mix ou Master".into()),
    }
    Ok(())
}
