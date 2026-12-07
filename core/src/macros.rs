//! Versioned, deterministic musical controls. A macro creates a reviewable parameter
//! transaction; the renderer never interprets musical language or macro labels.
use crate::{
    model::*,
    plan::{action, validate_plan},
    Result,
};
pub const VERSION: u32 = 1;
pub const MACRO_NAMES: [&str; 8] = [
    "prominence",
    "warmth",
    "punch",
    "depth",
    "width",
    "brightness",
    "aggression",
    "air",
];

fn change(
    plan: &mut MixPlan,
    offsets: &[MacroOffset],
    id: &str,
    processor: &str,
    parameter: &str,
    old: f64,
    delta: f64,
    bounds: [f64; 2],
    reason: &str,
) {
    let previous = offsets
        .iter()
        .find(|a| a.track_id == id && a.processor == processor && a.parameter == parameter)
        .map(|a| a.amount)
        .unwrap_or(0.0);
    let value = (old - previous + delta).clamp(bounds[0], bounds[1]);
    if (value - old).abs() > 1e-9 {
        plan.actions
            .push(action(id, processor, parameter, value, reason));
    }
}
fn eq(
    plan: &mut MixPlan,
    offsets: &[MacroOffset],
    id: &str,
    p: &Processing,
    band: usize,
    frequency: f64,
    gain_delta: f64,
    reason: &str,
) {
    if gain_delta.abs() < 1e-9
        && !offsets.iter().any(|a| {
            a.track_id == id
                && a.processor == "eq"
                && a.parameter == format!("{band}.gain")
                && a.amount.abs() > 1e-9
        })
    {
        return;
    }
    let b = &p.eq[band];
    plan.actions.push(action(
        id,
        "eq",
        &format!("{band}.frequency"),
        frequency,
        reason,
    ));
    plan.actions
        .push(action(id, "eq", &format!("{band}.enabled"), 1.0, reason));
    change(
        plan,
        offsets,
        id,
        "eq",
        &format!("{band}.gain"),
        b.gain,
        gain_delta,
        [-18.0, 18.0],
        reason,
    );
}

/// Absolute slider position 0..1, neutral .5. Width maps directly onto 0..2.
/// Each control replaces its previous measured parameter contributions; repeated
/// proposals never accumulate gain or colour, even after reaching safe limits.
/// Manual parameter changes remain part of the current mix. Undo restores the
/// whole transaction, including original values at parameter safety boundaries.
pub fn macro_plan(project: &Project, track_id: &str, name: &str, value: f64) -> Result<MixPlan> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) || !MACRO_NAMES.contains(&name) {
        return Err("Macro inválida: escolha um controle conhecido e valor entre 0 e 1".into());
    }
    let track = project
        .tracks
        .iter()
        .find(|t| t.id == track_id)
        .ok_or("Track inexistente para macro")?;
    let p = project
        .mix
        .tracks
        .get(track_id)
        .ok_or("Track não carregada no mixer")?;
    crate::plan::validate_mix(&project.mix, project.sample_rate)?;
    let old = project
        .mix
        .macro_values
        .get(track_id)
        .and_then(|m| m.get(name))
        .copied()
        .unwrap_or(0.5);
    let d = (value - 0.5) * 2.0;
    let key = format!("{track_id}:{name}");
    let offsets = project
        .mix
        .macro_offsets
        .get(&key)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut plan = MixPlan::new(&format!("{} · {} {:.0}%", track.name, name, value * 100.0));
    plan.source = format!("MACRO ENGINE v{VERSION}");
    plan.confidence = "Medium".into();
    plan.summary = "Macro local determinística. Cada parâmetro abaixo pertence à mesma mix; compare ouvindo antes de aplicar. O movimento respeita os limites de cada processador.".into();
    // First capture the baseline BEFORE parameter actions are applied. This is
    // metadata only, explicitly labelled; following actions explain actual DSP.
    plan.actions.push(action(
        track_id,
        "macro",
        name,
        value,
        "Posição absoluta do controle; registro para impedir acúmulo em movimentos repetidos",
    ));
    let base = project.mix.macro_bases.get(track_id).unwrap_or(p);
    match name {
        "prominence" => {
            change(
                &mut plan,
                offsets,
                track_id,
                "gain",
                "gain",
                p.gain,
                1.5 * d,
                [-60.0, 12.0],
                "Primeiro plano: ajuste pequeno de nível, combinado com presença e espaço",
            );
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                6,
                2800.0,
                1.8 * d,
                "Presença em 2.8 kHz sem depender apenas de volume",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "reverb",
                "send",
                p.send,
                -0.12 * d,
                [0.0, 1.0],
                "Aproximar a fonte reduzindo sua proporção de ambiência",
            );
            if track.role == "lead_vocal" {
                for other in &project.tracks {
                    if ["guitar", "keys", "synth", "backing_vocal", "other"]
                        .contains(&other.role.as_str())
                    {
                        if let Some(other_p) = project.mix.tracks.get(&other.id) {
                            eq(&mut plan, offsets, &other.id, other_p, 6, 2600.0, -1.2*d, "Relação com a voz: ajuste estático suave nos instrumentos concorrentes em 2.6 kHz");
                        }
                    }
                }
            }
        }
        "warmth" => {
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                2,
                180.0,
                2.0 * d,
                "Calor: corpo em low shelf de 180 Hz",
            );
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                3,
                7000.0,
                -2.5 * d,
                "Calor: suavizar brilho por high shelf",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "drive",
                p.saturation.drive,
                6.0 * d,
                [0.0, 24.0],
                "Cor harmônica por waveshaping determinístico",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "mix",
                p.saturation.mix,
                0.22 * d,
                [0.0, 1.0],
                "Mistura paralela de saturação",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "output",
                p.saturation.output,
                -0.7 * d,
                [-24.0, 6.0],
                "Compensação conservadora do nível da saturação",
            );
        }
        "punch" => {
            if (value - old).abs() > 1e-9 {
                let enabled = if (value - 0.5).abs() < 1e-9 {
                    base.compressor.enabled
                } else {
                    true
                };
                plan.actions.push(action(track_id, "compressor", "enabled", if enabled {1.0} else {0.0}, "Punch: compressor com ataque que preserva transientes; neutro restaura o bypass inicial"));
            }
            change(
                &mut plan,
                offsets,
                track_id,
                "compressor",
                "attack",
                p.compressor.attack,
                20.0 * d,
                [0.1, 200.0],
                "Ataque mais lento preserva o início dos golpes",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "compressor",
                "release",
                p.compressor.release,
                -35.0 * d,
                [10.0, 2000.0],
                "Recuperação entre os golpes",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "compressor",
                "threshold",
                p.compressor.threshold,
                -3.0 * d,
                [-60.0, 0.0],
                "Controle da sustentação após o ataque",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "compressor",
                "ratio",
                p.compressor.ratio,
                0.8 * d,
                [1.0, 20.0],
                "Relação moderada de compressão",
            );
        }
        "depth" => {
            change(
                &mut plan,
                offsets,
                track_id,
                "reverb",
                "send",
                p.send,
                0.35 * d,
                [0.0, 1.0],
                "Profundidade: mais energia no reverb compartilhado",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "gain",
                "gain",
                p.gain,
                -1.5 * d,
                [-60.0, 12.0],
                "Profundidade: recuo discreto do som direto",
            );
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                3,
                6500.0,
                -2.0 * d,
                "Profundidade: menor brilho do som direto",
            );
            change(
                &mut plan,
                offsets,
                "master",
                "reverb",
                "damping",
                project.mix.reverb.damping,
                0.08 * d,
                [0.0, 0.95],
                "Ajuste de damping no reverb compartilhado: afeta a ambiência de todas as tracks",
            );
        }
        "width" => {
            plan.actions.push(action(
                track_id,
                "pan",
                "width",
                value * 2.0,
                if track.channels == 1 {
                    "Largura M/S: uma origem mono continua mono; use pan para posicioná-la"
                } else {
                    "Largura real por balanço mid/side; verifique compatibilidade mono"
                },
            ));
        }
        "brightness" => eq(
            &mut plan,
            offsets,
            track_id,
            p,
            3,
            6000.0,
            4.0 * d,
            "Brilho: high shelf de 6 kHz",
        ),
        "aggression" => {
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "drive",
                p.saturation.drive,
                10.0 * d,
                [0.0, 24.0],
                "Agressividade: harmônicos por saturação musical",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "mix",
                p.saturation.mix,
                0.4 * d,
                [0.0, 1.0],
                "Intensidade paralela da saturação",
            );
            change(
                &mut plan,
                offsets,
                track_id,
                "saturation",
                "output",
                p.saturation.output,
                -1.5 * d,
                [-24.0, 6.0],
                "Compensar parte do nível harmônico adicionado",
            );
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                5,
                1000.0,
                2.0 * d,
                "Médios para tradução e definição em caixas pequenas",
            );
        }
        "air" => {
            eq(
                &mut plan,
                offsets,
                track_id,
                p,
                7,
                12000.0,
                3.0 * d,
                "Ar: banda paramétrica larga em 12 kHz",
            );
            if d.abs() > 1e-9 {
                plan.actions.push(action(
                    track_id,
                    "eq",
                    "7.q",
                    0.5,
                    "Banda larga de ar; atenção a sibilância e ruído de origem",
                ));
            }
        }
        _ => unreachable!(),
    }
    validate_plan(project, &plan)?;
    Ok(plan)
}

/// Only continuous parameters owned by macro recipes may have contributions.
/// Filter tuning and bypass switches are explicit plan actions, not offsets.
pub(crate) fn numeric_value(
    mix: &Mix,
    track: &str,
    processor: &str,
    parameter: &str,
) -> Option<f64> {
    if track == "master" {
        return match (processor, parameter) {
            ("reverb", "damping") => Some(mix.reverb.damping),
            _ => None,
        };
    }
    let p = mix.tracks.get(track)?;
    match (processor, parameter) {
        ("gain", "gain") => Some(p.gain),
        ("pan", "width") => Some(p.width),
        ("reverb", "send") => Some(p.send),
        ("compressor", "attack") => Some(p.compressor.attack),
        ("compressor", "release") => Some(p.compressor.release),
        ("compressor", "threshold") => Some(p.compressor.threshold),
        ("compressor", "ratio") => Some(p.compressor.ratio),
        ("saturation", "drive") => Some(p.saturation.drive),
        ("saturation", "mix") => Some(p.saturation.mix),
        ("saturation", "output") => Some(p.saturation.output),
        ("eq", param) => {
            let (index, field) = param.split_once('.')?;
            if field != "gain" {
                return None;
            }
            p.eq.get(index.parse::<usize>().ok()?).map(|b| b.gain)
        }
        _ => None,
    }
}
