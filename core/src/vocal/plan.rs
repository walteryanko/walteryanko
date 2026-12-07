//! Closed vocabulary shared by local and optional remote planners.
use super::*;
use crate::model::{EqBand, Mix};
use serde_json::Value;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub processor: String,
    pub parameters: BTreeMap<String, Value>,
    pub target: String,
    pub reason: String,
    pub confidence: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VocalMixPlan {
    pub analysis_summary: String,
    pub problems: Vec<String>,
    pub intent: String,
    pub operations: Vec<Operation>,
    pub confidence: f64,
    pub warnings: Vec<String>,
}
pub fn op(processor: &str, target: &str, parameters: Value, reason: &str) -> Operation {
    Operation {
        processor: processor.into(),
        target: target.into(),
        parameters: serde_json::from_value(parameters).unwrap_or_default(),
        reason: reason.into(),
        confidence: 0.8,
    }
}
fn n(v: &Value, l: f64, h: f64) -> Result<f64> {
    let n = v.as_f64().ok_or("Esperado número")?;
    range(n, l, h)?;
    Ok(n)
}
fn b(v: &Value) -> Result<bool> {
    v.as_bool().ok_or("Esperado boolean".into())
}
pub fn apply(plan: &VocalMixPlan, mix: &Mix, sr: u32) -> Result<Mix> {
    crate::plan::validate_mix(mix, sr)?;
    range(plan.confidence, 0., 1.)?;
    if plan.operations.is_empty()
        || plan.operations.len() > 64
        || plan.intent.len() > 4000
        || plan.analysis_summary.len() > 8000
        || plan.warnings.len() > 32
        || plan.problems.len() > 32
    {
        return Err("Plano vocal inválido".into());
    }
    let mut next = mix.clone();
    for o in &plan.operations {
        range(o.confidence, 0., 1.)?;
        if o.reason.len() > 2000 || o.parameters.is_empty() || o.parameters.len() > 24 {
            return Err("Operação inválida".into());
        }
        if !next.tracks.contains_key(&o.target) {
            return Err("Alvo vocal inexistente".into());
        }
        let p = next.tracks.get_mut(&o.target).unwrap();
        let s = next.vocal.tracks.entry(o.target.clone()).or_default();
        if o.processor == "vocal_state" {
            if o.parameters.len() != 1 {
                return Err("Estado vocal inválido".into());
            }
            let mut state: State =
                serde_json::from_value(o.parameters.get("state").ok_or("Estado ausente")?.clone())
                    .map_err(|_| "Estado inválido")?;
            state.curves.clear();
            validate(&state)?;
            *s = state;
            continue;
        }
        if o.processor == "track_chain" {
            if o.parameters.len() != 1 {
                return Err("Cadeia inválida".into());
            }
            *p = serde_json::from_value(o.parameters.get("state").ok_or("Cadeia ausente")?.clone())
                .map_err(|_| "Cadeia inválida")?;
            continue;
        }
        for (k, v) in &o.parameters {
            match (o.processor.as_str(), k.as_str()) {
                ("gain", "db") => p.gain = n(v, -18., 9.)?,
                ("pan", "position") => p.pan = n(v, -1., 1.)?,
                ("width", "amount") => p.width = n(v, 0., 1.5)?,
                ("cleanup", "enabled") => s.cleanup = b(v)?,
                ("cleanup", "dc") => s.dc = b(v)?,
                ("cleanup", "hum") => s.hum = n(v, 0., 60.)?,
                ("cleanup", "noise") => s.noise = n(v, 0., 12.)?,
                ("cleanup", "breath") => s.breath = n(v, 0., 12.)?,
                ("cleanup", "plosive") => s.plosive = n(v, 0., 12.)?,
                ("pitch", "enabled") => s.pitch = b(v)?,
                ("pitch", "amount") => s.amount = n(v, 0., 0.65)?,
                ("pitch", "speed") => s.speed = n(v, 30., 500.)?,
                ("pitch", "vibrato") => s.vibrato = b(v)?,
                ("pitch", "transitions") => s.transitions = b(v)?,
                ("pitch", "mode") => {
                    let x = n(v, 0., 13.)?;
                    if x.fract() != 0. {
                        return Err("Modo inválido".into());
                    }
                    s.mode = x as usize
                }
                ("pitch", "tonic") => {
                    let x = n(v, 0., 11.)?;
                    if x.fract() != 0. {
                        return Err("Tônica inválida".into());
                    }
                    s.tonic = x as u8
                }
                ("deess", "enabled") => s.deess = b(v)?,
                ("deess", "low") => s.low = n(v, 2000., 12000.)?,
                ("deess", "high") => s.high = n(v, 3000., 18000.)?,
                ("deess", "threshold") => s.threshold = n(v, -60., -6.)?,
                ("deess", "reduction") => s.reduction = n(v, 0., 12.)?,
                ("rider", "enabled") => s.rider = b(v)?,
                ("rider", "amount") => s.rider_amount = n(v, 0., 1.)?,
                ("rider", "target") => s.target = n(v, -36., -10.)?,
                ("rider", "speed") => s.rider_speed = n(v, 100., 2000.)?,
                ("rider", "boost") => s.boost = n(v, 0., 9.)?,
                ("rider", "cut") => s.cut = n(v, 0., 12.)?,
                ("timing", "offset") => s.offset = n(v, -500., 500.)?,
                ("compressor", "enabled") => p.compressor.enabled = b(v)?,
                ("compressor", "threshold") => p.compressor.threshold = n(v, -40., -6.)?,
                ("compressor", "ratio") => p.compressor.ratio = n(v, 1., 4.)?,
                ("compressor", "attack") => p.compressor.attack = n(v, 5., 80.)?,
                ("compressor", "release") => p.compressor.release = n(v, 40., 400.)?,
                ("compressor", "makeup") => p.compressor.makeup = n(v, 0., 6.)?,
                ("saturation", "drive") => p.saturation.drive = n(v, 0., 6.)?,
                ("saturation", "mix") => p.saturation.mix = n(v, 0., 0.25)?,
                ("reverb", "send") => p.send = n(v, 0., 0.5)?,
                ("delay", "enabled") => s.delay = b(v)?,
                ("delay", "ms") => s.delay_ms = n(v, 50., 1500.)?,
                ("delay", "feedback") => s.feedback = n(v, 0., 0.6)?,
                ("delay", "wet") => s.wet = n(v, 0., 0.5)?,
                ("eq", "frequency" | "gain" | "q") => {}
                _ => {
                    return Err(format!(
                        "Processor/parâmetro não permitido: {}/{}",
                        o.processor, k
                    ))
                }
            }
        }
        if o.processor == "eq" {
            if o.parameters
                .keys()
                .any(|k| !["frequency", "gain", "q"].contains(&k.as_str()))
            {
                return Err("EQ inválido".into());
            }
            let f = n(
                o.parameters.get("frequency").ok_or("Frequência ausente")?,
                80.,
                12000.,
            )?;
            let gain = n(o.parameters.get("gain").ok_or("Ganho ausente")?, -6., 6.)?;
            let q = if let Some(v) = o.parameters.get("q") {
                n(v, 0.3, 4.)?
            } else {
                0.707
            };
            let index = if f < 700. {
                4
            } else if f < 2000. {
                5
            } else if f < 4500. {
                6
            } else {
                7
            };
            p.eq[index] = EqBand {
                kind: "peaking".into(),
                frequency: f,
                gain,
                q,
                enabled: true,
            };
        }
        validate(s)?;
    }
    crate::plan::validate_mix(&next, sr)?;
    Ok(next)
}
pub fn local(id: &str, intent: &str, a: &analysis::Analysis, mix: &Mix) -> VocalMixPlan {
    let q = intent.to_lowercase();
    let mut operations = vec![];
    let current = mix.tracks.get(id).cloned().unwrap_or_default();
    let mut add = |p: &str, v: Value, r: &str| operations.push(op(p, id, v, r));
    if q.contains("sibil") || q.contains("deess") {
        add(
            "deess",
            serde_json::json!({"enabled":true,"low":(a.sibilance_hz-2000.).clamp(3000.,7000.),"high":(a.sibilance_hz+2500.).clamp(8000.,14000.),"reduction":4.}),
            "Energia aguda detectada; confirme com Listen Sibilance.",
        )
    } else if q.contains("ásper") || q.contains("asper") || q.contains("harsh") {
        add("eq",serde_json::json!({"frequency":2800.,"gain":-2.,"q":1.2}),"Corte moderado de presença para testar a intenção de reduzir aspereza; não é diagnóstico definitivo.")
    } else if q.contains("larg") || q.contains("wide") {
        add(
            "width",
            serde_json::json!({"amount":1.15}),
            "Aumenta apenas componente side existente; mono continua mono.",
        )
    } else if q.contains("íntim") || q.contains("intim") {
        add(
            "reverb",
            serde_json::json!({"send":0.025}),
            "Menos envio ao reverb aproxima a voz.",
        );
        add(
            "compressor",
            serde_json::json!({"enabled":true,"ratio":2.,"threshold":-22.,"attack":20.,"release":160.}),
            "Compressão suave conserva ataques.",
        )
    } else if q == "dc" {
        add(
            "cleanup",
            serde_json::json!({"enabled":true,"dc":true}),
            "Filtro DC de 8 Hz; não remove o corpo da voz.",
        )
    } else if q == "hum" {
        add(
            "cleanup",
            serde_json::json!({"enabled":true,"hum":a.hum.unwrap_or(50.)}),
            "Notch de hum deve ser confirmado por audição.",
        )
    } else if q == "plosive" {
        add(
            "cleanup",
            serde_json::json!({"enabled":true,"plosive":4.}),
            "Redução localizada de graves nos candidatos, com envelope suave.",
        )
    } else if q.contains("noise") || q.contains("ruído") {
        add(
            "cleanup",
            serde_json::json!({"enabled":true,"noise":3.}),
            "Expansão conservadora de pausas; sem remoção neural de ruído.",
        )
    } else if q == "rider" || q.contains("dinâm") {
        add(
            "rider",
            serde_json::json!({"enabled":true,"amount":0.6,"boost":4.,"cut":6.}),
            "Automação suave de nível, limitada a +4/−6 dB.",
        )
    } else if q == "mud" {
        add(
            "eq",
            serde_json::json!({"frequency":280.,"gain":-2.}),
            "Teste de redução de acúmulo nos médios-graves.",
        )
    } else if q == "level" {
        add(
            "gain",
            serde_json::json!({"db":(current.gain-3.).max(-18.)}),
            "Cria headroom; não restaura clipping da gravação.",
        )
    } else {
        add(
            "gain",
            serde_json::json!({"db":(current.gain+1.).clamp(-18.,6.)}),
            "Pequeno aumento de nível como parte da intenção de presença.",
        );
        add(
            "eq",
            serde_json::json!({"frequency":2500.,"gain":1.5,"q":0.707}),
            "Presença moderada; overlap espectral não prova mascaramento.",
        );
        add(
            "compressor",
            serde_json::json!({"enabled":true,"ratio":2.,"threshold":-22.,"attack":20.,"release":140.}),
            "Estabiliza a presença sem limitar agressivamente.",
        );
        if a.dynamics > 8. {
            add(
                "rider",
                serde_json::json!({"enabled":true}),
                "Níveis entre frases sugerem testar Rider.",
            )
        }
    }
    VocalMixPlan {
        analysis_summary: format!(
            "{:.1}s; dinâmica estimada {:.1} dB; {:.0}% voiced; pitch confidence {:.0}%",
            a.duration,
            a.dynamics,
            a.voiced_fraction * 100.,
            a.mean_confidence * 100.
        ),
        problems: a.issues.iter().map(|i| i.title.clone()).collect(),
        intent: intent.into(),
        operations,
        confidence: 0.75,
        warnings: vec![
            "Heurísticas locais; confirme musicalmente em Preview e A/B.".into(),
            "Pitch: foundation granular, sem preservação de formantes.".into(),
        ],
    }
}
