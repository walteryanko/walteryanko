//! Provider-independent, atomic mastering plans. No audio or network work lives here.
use crate::{
    loudness::LoudnessMetrics,
    mastering::{validate_state, MasterState},
    Metrics, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterAction {
    pub module: String,
    pub parameter: String,
    pub operation: String,
    pub value: f64,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterPlan {
    pub plan_id: String,
    pub goal: String,
    pub summary: String,
    pub source: String,
    pub confidence: String,
    pub actions: Vec<MasterAction>,
}
impl MasterPlan {
    pub fn new(goal: &str) -> Self {
        Self { plan_id: crate::id(), goal: goal.into(), summary: "Proposta local determinística. Compare o Preview com loudness compensado antes de aplicar.".into(), source: "LOCAL MASTER".into(), confidence: "Experimental".into(), actions: vec![] }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterTarget {
    pub name: String,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}
impl Default for MasterTarget {
    fn default() -> Self {
        Self {
            name: "Streaming Balanced".into(),
            integrated_lufs: -14.,
            true_peak_dbtp: -1.,
        }
    }
}
pub fn validate_target(t: &MasterTarget) -> Result<()> {
    if t.name.trim().is_empty()
        || t.name.len() > 100
        || !t.integrated_lufs.is_finite()
        || !(-30. ..=-4.).contains(&t.integrated_lufs)
        || !t.true_peak_dbtp.is_finite()
        || !(-6. ..=-0.1).contains(&t.true_peak_dbtp)
    {
        return Err("Target inválido: LUFS -30..-4, ceiling -6..-0.1 dBTP".into());
    }
    Ok(())
}
pub fn target_preset(name: &str) -> Result<MasterTarget> {
    let (name, lufs) = match normalize(name).as_str() {
        "streaming balanced" | "balanced" | "natural" => ("Streaming Balanced", -14.),
        "dynamic" => ("Dynamic", -18.),
        "loud modern" | "loud" | "modern" => ("Loud Modern", -9.),
        "club-oriented" | "club" => ("Club-Oriented", -8.),
        "custom" => ("Custom", -14.),
        _ => return Err("Target desconhecido".into()),
    };
    Ok(MasterTarget {
        name: name.into(),
        integrated_lufs: lufs,
        true_peak_dbtp: -1.,
    })
}
pub fn action(module: &str, parameter: &str, value: f64, reason: &str) -> MasterAction {
    MasterAction {
        module: module.into(),
        parameter: parameter.into(),
        operation: "set".into(),
        value,
        reason: reason.into(),
    }
}
fn number(v: &mut f64, a: &MasterAction) -> Result<()> {
    *v = match a.operation.as_str() {
        "set" => a.value,
        "delta" => *v + a.value,
        _ => return Err("Operação master desconhecida".into()),
    };
    if !v.is_finite() {
        return Err("Número master não finito".into());
    }
    Ok(())
}
fn boolean(v: &mut bool, a: &MasterAction) -> Result<()> {
    if a.operation != "set" || ![0., 1.].contains(&a.value) {
        return Err("Booleano exige set 0 ou 1".into());
    }
    *v = a.value == 1.;
    Ok(())
}
fn band_parameter(p: &str) -> Result<(usize, &str)> {
    let (i, field) = p.split_once('.').ok_or("Parâmetro de banda inválido")?;
    if i.len() != 1 || !i.as_bytes()[0].is_ascii_digit() {
        return Err("Índice de banda inválido".into());
    }
    Ok((i.parse().map_err(|_| "Índice inválido")?, field))
}
fn apply_action(s: &mut MasterState, a: &MasterAction) -> Result<()> {
    match (a.module.as_str(), a.parameter.as_str()) {
        ("chain", "enabled") => boolean(&mut s.enabled, a),
        ("input_trim", "enabled") => boolean(&mut s.input_trim.enabled, a),
        ("input_trim", "gain") => number(&mut s.input_trim.gain, a),
        ("eq", "enabled") => boolean(&mut s.eq.enabled, a),
        ("eq", p) => {
            let (i, f) = band_parameter(p)?;
            let b = s.eq.bands.get_mut(i).ok_or("Banda EQ inexistente")?;
            match f {
                "enabled" => boolean(&mut b.enabled, a),
                "frequency" => number(&mut b.frequency, a),
                "gain" => number(&mut b.gain, a),
                "q" => number(&mut b.q, a),
                _ => Err("Parâmetro EQ desconhecido".into()),
            }
        }
        ("dynamic_eq", "enabled") => boolean(&mut s.dynamic_eq.enabled, a),
        ("dynamic_eq", p) => {
            let (i, f) = band_parameter(p)?;
            let b = s
                .dynamic_eq
                .bands
                .get_mut(i)
                .ok_or("Banda Dynamic EQ inexistente")?;
            match f {
                "enabled" => boolean(&mut b.enabled, a),
                "frequency" => number(&mut b.frequency, a),
                "q" => number(&mut b.q, a),
                "threshold" => number(&mut b.threshold, a),
                "range" => number(&mut b.range, a),
                "attack" => number(&mut b.attack, a),
                "release" => number(&mut b.release, a),
                _ => Err("Parâmetro Dynamic EQ desconhecido; somente redução downward".into()),
            }
        }
        ("compressor", p) => match p {
            "enabled" => boolean(&mut s.compressor.enabled, a),
            "threshold" => number(&mut s.compressor.threshold, a),
            "ratio" => number(&mut s.compressor.ratio, a),
            "attack" => number(&mut s.compressor.attack, a),
            "release" => number(&mut s.compressor.release, a),
            "makeup" => number(&mut s.compressor.makeup, a),
            "mix" => number(&mut s.compressor.mix, a),
            _ => Err("Parâmetro compressor desconhecido".into()),
        },
        ("imaging", p) => match p {
            "enabled" => boolean(&mut s.imaging.enabled, a),
            "low_width" => number(&mut s.imaging.low_width, a),
            "mid_width" => number(&mut s.imaging.mid_width, a),
            "high_width" => number(&mut s.imaging.high_width, a),
            "low_split_hz" => number(&mut s.imaging.low_split_hz, a),
            "high_split_hz" => number(&mut s.imaging.high_split_hz, a),
            "mono_low_enabled" => boolean(&mut s.imaging.mono_low_enabled, a),
            "mono_low_hz" => number(&mut s.imaging.mono_low_hz, a),
            _ => Err("Parâmetro imaging desconhecido".into()),
        },
        ("saturation", p) => match p {
            "enabled" => boolean(&mut s.saturation.enabled, a),
            "drive" => number(&mut s.saturation.drive, a),
            "mix" => number(&mut s.saturation.mix, a),
            "output" => number(&mut s.saturation.output, a),
            _ => Err("Parâmetro saturation desconhecido".into()),
        },
        ("clipper", p) => match p {
            "enabled" => boolean(&mut s.clipper.enabled, a),
            "threshold" => number(&mut s.clipper.threshold, a),
            "ceiling" => number(&mut s.clipper.ceiling, a),
            "softness" => number(&mut s.clipper.softness, a),
            _ => Err("Parâmetro clipper desconhecido".into()),
        },
        ("limiter", p) => match p {
            "enabled" => boolean(&mut s.limiter.enabled, a),
            "input_gain" => number(&mut s.limiter.input_gain, a),
            "ceiling" => number(&mut s.limiter.ceiling, a),
            "release" => number(&mut s.limiter.release, a),
            "lookahead" => number(&mut s.limiter.lookahead, a),
            _ => Err("Parâmetro limiter desconhecido".into()),
        },
        ("output", "enabled") => boolean(&mut s.output.enabled, a),
        ("output", "gain") => number(&mut s.output.gain, a),
        _ => Err("Módulo ou parâmetro master inexistente".into()),
    }
}
pub fn validate_plan(state: &MasterState, p: &MasterPlan, sr: u32) -> Result<MasterState> {
    validate_state(state, sr)?;
    if p.plan_id.is_empty()
        || p.plan_id.len() > 128
        || p.goal.len() > 4000
        || p.summary.len() > 6000
        || p.source.len() > 80
        || p.actions.len() > 256
        || !["High", "Medium", "Experimental"].contains(&p.confidence.as_str())
    {
        return Err("Master Plan excede limites ou contém metadados inválidos".into());
    }
    let mut next = state.clone();
    let mut seen = HashSet::new();
    for a in &p.actions {
        if !a.value.is_finite()
            || a.reason.trim().is_empty()
            || a.reason.len() > 2000
            || !seen.insert((&a.module, &a.parameter))
        {
            return Err("Master Plan possui ação inválida ou parâmetro duplicado".into());
        }
        apply_action(&mut next, a)?;
    }
    // No intermediate candidate ever reaches DSP. Validate the complete result,
    // allowing enable+frequency changes in either order. Duplicate paths are
    // forbidden, so an invalid value cannot be hidden by a later replacement.
    validate_state(&next, sr)?;
    Ok(next)
}
/// Closed paths derived from the actual MasterState. The DSP validator remains the authority.
fn snapshot(state: &MasterState) -> BTreeMap<(String, String), f64> {
    fn walk(v: &Value, path: &mut Vec<String>, out: &mut BTreeMap<(String, String), f64>) {
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    path.push(k.clone());
                    walk(v, path, out);
                    path.pop();
                }
            }
            Value::Array(a) => {
                for (i, v) in a.iter().enumerate() {
                    path.push(i.to_string());
                    walk(v, path, out);
                    path.pop();
                }
            }
            Value::Number(n) => {
                if let Some(v) = n.as_f64() {
                    insert(path, v, out)
                }
            }
            Value::Bool(b) => insert(path, if *b { 1. } else { 0. }, out),
            _ => {}
        }
    }
    fn insert(path: &[String], v: f64, out: &mut BTreeMap<(String, String), f64>) {
        if path.len() == 1 && path[0] == "enabled" {
            out.insert(("chain".into(), "enabled".into()), v);
        } else if path.len() >= 2 {
            out.insert(
                (
                    path[0].clone(),
                    path[1..]
                        .iter()
                        .filter(|s| s.as_str() != "bands")
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("."),
                ),
                v,
            );
        }
    }
    let mut out = BTreeMap::new();
    walk(
        &serde_json::to_value(state).expect("validated MasterState serialization"),
        &mut vec![],
        &mut out,
    );
    out
}
pub fn state_plan(
    current: &MasterState,
    next: &MasterState,
    goal: &str,
    reason: &str,
    sr: u32,
) -> Result<MasterPlan> {
    validate_state(next, sr)?;
    let before = snapshot(current);
    let mut p = MasterPlan::new(goal);
    for ((module, parameter), value) in snapshot(next) {
        if before.get(&(module.clone(), parameter.clone())) != Some(&value) {
            p.actions.push(action(&module, &parameter, value, reason));
        }
    }
    validate_plan(current, &p, sr)?;
    Ok(p)
}
fn normalize(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .replace(['á', 'ã', 'â'], "a")
        .replace(['é', 'ê'], "e")
        .replace(['ó', 'ô', 'õ'], "o")
        .replace('ç', "c")
        .replace('ú', "u")
}

/// Compressor-only presets; all other modules retain their settings.
pub fn compressor_preset_plan(state: &MasterState, name: &str, sr: u32) -> Result<MasterPlan> {
    let (threshold, ratio, attack, release, mix) = match normalize(name).as_str() {
        "transparent" => (-16., 1.2, 30., 150., 0.7),
        "glue" => (-18., 1.6, 20., 120., 0.75),
        "punch" => (-18., 1.4, 40., 120., 0.6),
        "gentle" => (-14., 1.3, 25., 180., 0.6),
        _ => return Err("Preset compressor desconhecido".into()),
    };
    let mut next = state.clone();
    next.enabled = true;
    next.compressor = crate::Compressor {
        enabled: true,
        threshold,
        ratio,
        attack,
        release,
        makeup: 0.,
        mix,
    };
    state_plan(state, &next, &format!("Glue Compressor · {name}"), "Preset de compressão suave sem makeup automático; o detector e o GR reais dependem do sinal.", sr)
}

pub fn preset_plan(state: &MasterState, name: &str, sr: u32) -> Result<MasterPlan> {
    if let Some(name) = name.strip_prefix("compressor:") {
        return compressor_preset_plan(state, name, sr);
    }
    let mut s = MasterState::default();
    s.enabled = true;
    s.limiter.enabled = true;
    s.limiter.ceiling = -1.;
    s.limiter.input_gain = 0.;
    match normalize(name).as_str() {
        "natural" => {}
        "warm" => {
            s.saturation.enabled = true;
            s.saturation.drive = 3.;
            s.saturation.mix = 0.12;
            s.saturation.output = -0.2;
            s.eq.enabled = true;
            s.eq.bands[2].enabled = true;
            s.eq.bands[2].gain = 0.6;
            s.eq.bands[3].enabled = true;
            s.eq.bands[3].gain = -0.4;
        }
        "punch" | "punchy" => {
            s.compressor.enabled = true;
            s.compressor.threshold = -16.;
            s.compressor.ratio = 1.5;
            s.compressor.attack = 35.;
            s.compressor.release = 120.;
            s.compressor.makeup = 0.;
            s.compressor.mix = 0.65;
        }
        "modern" => {
            s.compressor.enabled = true;
            s.compressor.threshold = -18.;
            s.compressor.ratio = 1.6;
            s.compressor.attack = 25.;
            s.compressor.mix = 0.7;
            s.limiter.input_gain = 1.5;
        }
        "dynamic" => {
            s.limiter.ceiling = -1.2;
        }
        "loud" => {
            s.compressor.enabled = true;
            s.compressor.threshold = -16.;
            s.compressor.ratio = 1.5;
            s.compressor.attack = 25.;
            s.compressor.mix = 0.6;
            s.limiter.input_gain = 3.;
        }
        "club" => {
            s.imaging.enabled = true;
            s.imaging.mono_low_enabled = true;
            s.imaging.mono_low_hz = 110.;
            s.imaging.mid_width = 1.;
            s.imaging.high_width = 1.05;
            s.compressor.enabled = true;
            s.compressor.ratio = 1.4;
            s.compressor.attack = 40.;
            s.compressor.mix = 0.6;
            s.limiter.input_gain = 2.;
        }
        _ => return Err("Preset master desconhecido".into()),
    }
    state_plan(state,&s,&format!("Preset Master · {name}"),"Preset transparente substitui a configuração da cadeia; cada alteração está listada. Não promete atingir um loudness.",sr)
}
pub fn auto_master(
    state: &MasterState,
    m: &LoudnessMetrics,
    spectral: &Metrics,
    target: &MasterTarget,
    style: &str,
) -> Result<MasterPlan> {
    validate_target(target)?;
    let lufs = m
        .integrated_lufs
        .filter(|v| v.is_finite())
        .ok_or("Áudio insuficiente para Integrated LUFS; analise uma região audível primeiro")?;
    let mut s = validate_plan(
        state,
        &preset_plan(state, style, m.sample_rate)?,
        m.sample_rate,
    )?;
    let correction = (target.integrated_lufs - lufs).clamp(-12., 6.);
    // Measures describe current audible output, so correction is relative to effective existing gain.
    let old_gain = if state.enabled && state.input_trim.enabled {
        state.input_trim.gain
    } else {
        0.
    };
    s.input_trim.enabled = true;
    s.input_trim.gain = (old_gain + correction).clamp(-24., 24.);
    s.limiter.enabled = true;
    s.limiter.ceiling = target.true_peak_dbtp;
    s.limiter.input_gain = 0.;
    if m.crest_factor_db.unwrap_or(0.) > 14.
        && !["natural", "dynamic"].contains(&normalize(style).as_str())
    {
        s.compressor.enabled = true;
        s.compressor.ratio = 1.4;
        s.compressor.attack = 35.;
        s.compressor.makeup = 0.;
        s.compressor.threshold = (m.rms_dbfs.unwrap_or(-24.) + correction + 8.).clamp(-30., -8.);
        s.compressor.mix = 0.65;
    }
    if spectral.bands[5] > 0.35 {
        s.dynamic_eq.enabled = true;
        s.dynamic_eq.bands[0].enabled = true;
        s.dynamic_eq.bands[0].frequency = 3500.;
        s.dynamic_eq.bands[0].q = 0.8;
        s.dynamic_eq.bands[0].threshold = -24.;
        s.dynamic_eq.bands[0].range = 1.2;
        s.dynamic_eq.bands[0].attack = 12.;
        s.dynamic_eq.bands[0].release = 130.;
    }
    if spectral.low_energy_ratio > 0.8 {
        s.eq.enabled = true;
        s.eq.bands[2].enabled = true;
        s.eq.bands[2].frequency = 140.;
        s.eq.bands[2].gain = -0.7;
    }
    let mut p=state_plan(state,&s,&format!("Auto Master · {} · {style}",target.name),"Ponto de partida conservador baseado em LUFS medido, picos, crest e energia por bandas; confirmar musicalmente em Preview.",m.sample_rate)?;
    p.summary=format!("Atual {lufs:.1} LUFS; direção {:.1} LUFS / {:.1} dBTP. Trim relativo limitado a {correction:+.1} dB; mudança de cadeia altera o resultado. Reanalise o Preview: target não é garantia nem regra de plataforma.",target.integrated_lufs,target.true_peak_dbtp);
    Ok(p)
}
pub fn macro_plan(state: &MasterState, name: &str, value: f64, sr: u32) -> Result<MasterPlan> {
    if !value.is_finite() || !(0. ..=1.).contains(&value) {
        return Err("Macro master exige 0..1".into());
    }
    let x = (value - 0.5) * 2.;
    let mut s = state.clone();
    s.enabled = true;
    match normalize(name).as_str() {
        "warmth" => {
            s.saturation.enabled = value > 0.;
            s.saturation.drive = value * 5.;
            s.saturation.mix = value * 0.2;
            s.saturation.output = -value * 0.4;
            s.eq.enabled = true;
            s.eq.bands[2].enabled = true;
            s.eq.bands[2].gain = x * 0.8;
            s.eq.bands[3].enabled = true;
            s.eq.bands[3].gain = -x * 0.6;
        }
        "brightness" => {
            s.eq.enabled = true;
            s.eq.bands[3].enabled = true;
            s.eq.bands[3].frequency = 8500.;
            s.eq.bands[3].gain = x * 2.;
        }
        "punch" => {
            s.compressor.enabled = true;
            s.compressor.attack = 10. + value * 40.;
            s.compressor.release = 100. + value * 50.;
            s.compressor.ratio = 1.8 - value * 0.4;
            s.compressor.threshold = -18.;
            s.compressor.mix = 0.65;
            s.compressor.makeup = 0.;
        }
        "width" => {
            s.imaging.enabled = true;
            s.imaging.mid_width = 1. + x * 0.25;
            s.imaging.high_width = 1. + x * 0.35;
            s.imaging.low_width = 1.;
        }
        "depth" => {
            s.eq.enabled = true;
            s.eq.bands[4].enabled = true;
            s.eq.bands[4].frequency = 450.;
            s.eq.bands[4].q = 0.7;
            s.eq.bands[4].gain = -x * 1.;
            s.imaging.enabled = true;
            s.imaging.mid_width = 1. + x * 0.12;
        }
        "density" | "loudness" => {
            s.limiter.enabled = true;
            s.limiter.input_gain = value * 6.;
            s.limiter.ceiling = -1.;
        }
        _ => return Err("Macro master desconhecida".into()),
    }
    state_plan(state,&s,&format!("Master macro · {name} · {value:.2}"),"Mapeamento absoluto para parâmetros reais; repetir o mesmo valor não acumula ganho. Depth altera balanço tonal/largura, não cria reverb.",sr)
}
pub fn command(state: &MasterState, m: &LoudnessMetrics, input: &str) -> Result<MasterPlan> {
    if input.trim().is_empty() || input.len() > 4000 {
        return Err("Comando master vazio ou muito longo".into());
    }
    let text = normalize(input);
    let mut s = state.clone();
    s.enabled = true;
    let mut recognized = false;
    if text.contains("punch") || text.contains("impacto") {
        recognized = true;
        s.compressor.enabled = true;
        s.compressor.threshold = -18.;
        s.compressor.ratio = 1.4;
        s.compressor.attack = 40.;
        s.compressor.release = 120.;
        s.compressor.makeup = 0.;
        s.compressor.mix = 0.6;
    }
    if text.contains("quente") || text.contains("warm") {
        recognized = true;
        s.saturation.enabled = true;
        s.saturation.drive = 3.;
        s.saturation.mix = 0.12;
        s.saturation.output = -0.2;
        s.eq.enabled = true;
        s.eq.bands[2].enabled = true;
        s.eq.bands[2].gain = 0.6;
        s.eq.bands[3].enabled = true;
        s.eq.bands[3].gain = -0.4;
    }
    if text.contains(" ar") || text.contains("brilh") || text.contains("air") {
        recognized = true;
        s.eq.enabled = true;
        s.eq.bands[3].enabled = true;
        s.eq.bands[3].frequency = 10000.;
        s.eq.bands[3].gain = 0.8;
        if text.contains("agress") {
            s.dynamic_eq.enabled = true;
            s.dynamic_eq.bands[0].enabled = true;
            s.dynamic_eq.bands[0].frequency = 3800.;
            s.dynamic_eq.bands[0].threshold = -25.;
            s.dynamic_eq.bands[0].range = 1.;
        }
    }
    if text.contains("club") {
        recognized = true;
        s.imaging.enabled = true;
        s.imaging.mono_low_enabled = true;
        s.imaging.mono_low_hz = 110.;
        s.limiter.enabled = true;
        s.limiter.ceiling = -1.;
        s.limiter.input_gain = 1.5;
    }
    if text.contains("competitiv") || text.contains("dens") {
        recognized = true;
        s.limiter.enabled = true;
        s.limiter.ceiling = -1.;
        s.limiter.input_gain = 2.;
    }
    if text.contains("dinamic") || text.contains("esmag") {
        s.compressor.ratio = s.compressor.ratio.min(1.5);
        s.compressor.attack = s.compressor.attack.max(30.);
        s.limiter.input_gain = s.limiter.input_gain.min(1.5);
    }
    if text.contains("sem deixar tao alto")
        || text.contains("sem aumentar")
        || text.contains("menos alto")
        || text.contains("sem ficar alto")
    {
        s.limiter.input_gain = 0.;
        s.compressor.makeup = 0.;
        if s.input_trim.gain > 0. {
            s.input_trim.gain = 0.;
        }
    }
    if !recognized {
        return Err("LOCAL MASTER não interpretou esse pedido. Tente: mais punch sem deixar tão alto; master mais quente; mais ar sem ficar agressiva; versão club. Para texto livre use IA online explicitamente.".into());
    }
    let mut p=state_plan(state,&s,input,"Interpretação por regras do LOCAL MASTER; não é IA online. Preserve transientes e compare o loudness medido antes de aplicar.",m.sample_rate)?;
    p.summary="Proposta local revisável. A mudança é de parâmetros; o volume percebido deve ser comparado com MATCH LOUDNESS. Não há aplicação automática.".into();
    Ok(p)
}
pub fn reference_plan(
    state: &MasterState,
    current: &LoudnessMetrics,
    current_spectral: &Metrics,
    reference: &LoudnessMetrics,
    reference_spectral: &Metrics,
    sr: u32,
) -> Result<MasterPlan> {
    let cl = current
        .integrated_lufs
        .ok_or("Master sem LUFS integrado mensurável")?;
    let rl = reference
        .integrated_lufs
        .ok_or("Referência sem LUFS integrado mensurável")?;
    let mut s = state.clone();
    s.enabled = true;
    s.eq.enabled = true;
    for (i, a, b) in [
        (
            2,
            current_spectral.bands[0] + current_spectral.bands[1],
            reference_spectral.bands[0] + reference_spectral.bands[1],
        ),
        (
            3,
            current_spectral.bands[6] + current_spectral.bands[7],
            reference_spectral.bands[6] + reference_spectral.bands[7],
        ),
    ] {
        if a > 1e-6 && b > 1e-6 {
            s.eq.bands[i].enabled = true;
            s.eq.bands[i].gain = (10. * (b / a).log10()).clamp(-1.5, 1.5);
        }
    }
    let old = if state.enabled && state.input_trim.enabled {
        state.input_trim.gain
    } else {
        0.
    };
    s.input_trim.enabled = true;
    s.input_trim.gain = (old + (rl - cl).clamp(-3., 3.)).clamp(-24., 24.);
    if let (Some(c), Some(r)) = (current.stereo_width_ratio, reference.stereo_width_ratio) {
        if c > 0.05 && r.is_finite() {
            s.imaging.enabled = true;
            s.imaging.mid_width = (r / c).clamp(0.85, 1.15);
        }
    }
    s.limiter.enabled = true;
    s.limiter.ceiling = -1.;
    s.limiter.input_gain = 0.;
    let mut p=state_plan(state,&s,"Match Direction · Reference","Aproximação suave de médias de energia/loudness/largura; arranjo e instrumentação afetam as diferenças. Não é cópia da master.",sr)?;
    p.summary="Shelves limitados a ±1.5 dB, trim a ±3 dB relativos e width moderada. A referência permanece intacta. Revise ouvindo e reanalise o Preview.".into();
    Ok(p)
}
/// Shared transport contract: provider must produce only a proposal, never executable commands.
pub fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,"properties":{"plan_id":{"type":"string"},"goal":{"type":"string"},"summary":{"type":"string"},"source":{"type":"string"},"confidence":{"type":"string","enum":["High","Medium","Experimental"]},"actions":{"type":"array","items":{"type":"object","additionalProperties":false,"properties":{"module":{"type":"string","enum":["chain","input_trim","eq","dynamic_eq","compressor","imaging","saturation","clipper","limiter","output"]},"parameter":{"type":"string"},"operation":{"type":"string","enum":["set","delta"]},"value":{"type":"number"},"reason":{"type":"string"}},"required":["module","parameter","operation","value","reason"]}}},"required":["plan_id","goal","summary","source","confidence","actions"]})
}
