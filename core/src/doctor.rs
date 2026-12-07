//! Measurement facts and explicitly uncertain candidates. Never applies a correction.
use crate::{
    analysis,
    audio::Audio,
    loudness::LoudnessMetrics,
    master_plan::{self, MasterPlan},
    mastering::MasterState,
    Metrics, MixPlan, Project, Result,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DoctorIssue {
    pub id: String,
    pub category: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub confidence: String,
    pub frequency_hz: Option<[f64; 2]>,
    pub track_ids: Vec<String>,
    pub master_plan: Option<MasterPlan>,
    pub mix_plan: Option<MixPlan>,
}
fn issue(
    category: &str,
    title: &str,
    detail: String,
    frequency: Option<[f64; 2]>,
    fact: bool,
) -> DoctorIssue {
    DoctorIssue {
        id: crate::id(),
        category: category.into(),
        severity: "warning".into(),
        title: title.into(),
        detail,
        confidence: if fact { "High" } else { "Experimental" }.into(),
        frequency_hz: frequency,
        track_ids: vec![],
        master_plan: None,
        mix_plan: None,
    }
}
pub fn diagnose(p: &Project, m: &LoudnessMetrics, s: &Metrics) -> Vec<DoctorIssue> {
    let mut out = vec![];
    if let Some(peak) = m.true_peak_dbtp {
        let mut i=issue("HEADROOM",if peak<=-1.{"Headroom medido disponível"}else{"Verifique margem de pico"},format!("Pico reconstruído {peak:.2} dBTP; margem até 0 dBTP {:.2} dB. É uma medição, não um julgamento de qualidade.",-peak),None,true);
        if peak <= -1. {
            i.severity = "info".into();
        }
        out.push(i);
    }
    if m.clipped_samples > 0 || m.sample_peak_dbfs.unwrap_or(-120.) >= 0. {
        out.push(issue("CLIPPING","Samples no limite ou acima de 0 dBFS",format!("{} samples estritamente fora da faixa [-1, 1]. Reduzir ganho não reconstrói distorção já impressa nos arquivos.",m.clipped_samples),None,true));
    }
    for mask in analysis::masking(&p.tracks) {
        let mut i = issue(
            "MASKING",
            "Possible masking candidate",
            format!("{} e {}: energia relativa sobreposta em {:.0}–{:.0} Hz ({}, índice espectral {:.3}). {}", p.tracks.iter().find(|t|t.id==mask.a).map(|t|t.name.as_str()).unwrap_or("Track A"),p.tracks.iter().find(|t|t.id==mask.b).map(|t|t.name.as_str()).unwrap_or("Track B"),mask.region[0],mask.region[1],mask.severity,mask.score,mask.note),
            Some(mask.region),
            false,
        );
        i.track_ids = vec![mask.a.clone(), mask.b.clone()];
        let low = mask.region[1] <= 160.;
        i.mix_plan = crate::plan::command(
            p,
            if low {
                "o kick sumiu atrás do baixo"
            } else {
                "traz o vocal mais pra frente"
            },
        )
        .ok();
        out.push(i);
    }
    if s.low_energy_ratio > 0.72 {
        out.push(issue("LOW-END","Low-end balance candidate",format!("{:.1}% da energia espectral amostrada está em 20–160 Hz. Pode ser intencional no gênero; confira em volume baixo e Mono.",s.low_energy_ratio*100.),Some([20.,160.]),false));
    }
    if s.bands[5] > 0.3 {
        out.push(issue("HARSHNESS","Harshness candidate",format!("{:.1}% da energia espectral amostrada está em 2.5–5 kHz. Energia não prova agressividade perceptiva; compare com uma referência.",s.bands[5]*100.),Some([2500.,5000.]),false));
    }
    if s.bands[6] > 0.25 {
        out.push(issue("SIBILANCE","High-frequency / sibilance candidate",format!("{:.1}% da energia espectral amostrada está em 5–10 kHz. Pratos e synths também produzem essa energia; não identifica sibilância vocal isoladamente.",s.bands[6]*100.),Some([5000.,10000.]),false));
    }
    if let Some(crest) = m.crest_factor_db {
        if crest < 6. {
            out.push(issue("DYNAMICS","Low crest factor — worth checking",format!("Crest factor medido {crest:.1} dB. Pode representar um sinal sustentado ou dinâmica reduzida; confirme antes de alterar compressão."),None,false));
        }
    }
    if let Some(correlation) = m.correlation {
        if correlation < 0.15 {
            out.push(issue("PHASE / CORRELATION","Possível perda na soma mono",format!("Correlação média {correlation:.3}. Confira o preview Mono; o indicador não determina sozinho a audibilidade do cancelamento."),None,false));
        }
    }
    if let Some(width) = m.stereo_width_ratio {
        if width > 0.85 {
            out.push(issue("STEREO","Energia lateral elevada",format!("Razão estéreo medida {width:.3}. Revise a soma mono e a posição dos elementos centrais. Não é medição exclusiva dos graves."),None,false));
        }
    }
    if s.bands[6] + s.bands[7] < 0.015 && m.integrated_lufs.is_some() {
        out.push(issue("TONAL BALANCE","Pouca energia aguda — candidate", "Pouca energia média acima de 5 kHz; pode ser escolha de timbre/arranjo. Não significa que seja necessário acrescentar brilho.".into(),Some([5000.,20000.]),false));
    }
    out
}
/// Attach a conservative reviewed fix against the *current* state only. No implicit application.
pub fn with_master_fixes(
    mut issues: Vec<DoctorIssue>,
    state: &MasterState,
    sr: u32,
) -> Vec<DoctorIssue> {
    for i in &mut issues {
        let mut next = state.clone();
        next.enabled = true;
        let supported = match i.category.as_str() {
            "CLIPPING" => {
                next.input_trim.enabled = true;
                next.input_trim.gain = (if state.enabled && state.input_trim.enabled {
                    state.input_trim.gain
                } else {
                    0.
                } - 2.)
                    .max(-24.);
                next.limiter.enabled = true;
                next.limiter.input_gain = 0.;
                next.limiter.ceiling = -1.;
                true
            }
            "LOW-END" => {
                next.eq.enabled = true;
                next.eq.bands[2].enabled = true;
                next.eq.bands[2].frequency = 140.;
                next.eq.bands[2].gain = -0.8;
                true
            }
            "HARSHNESS" | "SIBILANCE" => {
                next.dynamic_eq.enabled = true;
                next.dynamic_eq.bands[0].enabled = true;
                next.dynamic_eq.bands[0].frequency = if i.category == "SIBILANCE" {
                    7000.
                } else {
                    3500.
                };
                next.dynamic_eq.bands[0].q = 0.8;
                next.dynamic_eq.bands[0].threshold = -26.;
                next.dynamic_eq.bands[0].range = 1.5;
                true
            }
            "PHASE / CORRELATION" | "STEREO" => {
                next.imaging.enabled = true;
                next.imaging.mid_width = 0.9;
                next.imaging.high_width = 0.9;
                true
            }
            _ => false,
        };
        if supported {
            i.master_plan=master_plan::state_plan(state,&next,&format!("Mix Doctor · {}",i.title),"Correção candidata, não automática. Compare ouvindo: a análise não prova que este ajuste é necessário.",sr).ok();
        }
    }
    issues
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SectionCandidate {
    pub id: String,
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub confidence: String,
    pub reason: String,
}
pub fn suggest_sections(a: &Audio) -> Result<Vec<SectionCandidate>> {
    if a.frames() == 0 || a.sr == 0 {
        return Err("Carregue áudio antes de sugerir regiões".into());
    }
    Ok(crate::spectrum::analyze_music(a)
        .sections
        .into_iter()
        .map(|s| SectionCandidate {
            id: crate::id(),
            name: s.name,
            start: s.start,
            end: s.end,
            confidence: "Experimental".into(),
            reason: s.reason,
        })
        .collect())
}
fn norm(s: &str) -> String {
    s.to_lowercase()
        .replace(['ã', 'á', 'â'], "a")
        .replace(['é', 'ê'], "e")
        .replace(['ó', 'ô', 'õ'], "o")
        .replace('ç', "c")
}
/// Route explicitly regional requests without silently falling back to a global mix edit.
pub fn has_section_intent(input: &str) -> bool {
    let text = norm(input);
    ["refrao", "chorus", "drop", "verso", "verse"]
        .iter()
        .any(|word| text.contains(word))
}

/// Uses the original MixPlan automation engine, known roles and existing user-confirmed timestamps.
pub fn section_command(p: &Project, input: &str) -> Result<MixPlan> {
    let text = norm(input);
    let contrast = text.contains("contraste") || text.contains("contrast");
    let regions_mentioned = [
        text.contains("refrao") || text.contains("chorus"),
        text.contains("drop"),
        text.contains("verso") || text.contains("verse"),
    ]
    .into_iter()
    .filter(|v| *v)
    .count();
    if regions_mentioned > 1 && !contrast {
        return Err("LOCAL MIX: peça uma região por vez; use IA online para instruções combinadas. Nenhuma automação foi criada.".into());
    }
    let names: &[&str] = if text.contains("refrao") || text.contains("chorus") {
        &["refr", "chorus"]
    } else if text.contains("drop") {
        &["drop"]
    } else if text.contains("verso") || text.contains("verse") {
        &["verso", "verse"]
    } else {
        return Err("Indique uma região existente: verso, refrão ou drop".into());
    };
    let sections: Vec<_> = p
        .sections
        .iter()
        .filter(|s| names.iter().any(|name| norm(&s.name).contains(name)))
        .collect();
    if sections.is_empty() {
        return Err("Não existe essa região. Aceite ou marque seus limites antes de automatizar; timestamps não serão inventados.".into());
    }
    let less_reverb = text.contains("reverb") && (text.contains("menos") || text.contains("reduz"));
    let more_vocal = (text.contains("vocal") || text.contains("voz"))
        && (text.contains("mais") || text.contains("aument") || text.contains("frente"))
        && !text.contains("menos");
    let only_backs = text.contains("backs") || text.contains("backing");
    let width = text.contains("abre")
        || text.contains("estereo")
        || text.contains("maior")
        || text.contains("bigger")
        || text.contains("wider")
        || contrast;
    if !less_reverb && !more_vocal && !width {
        return Err("Comando regional local não interpretado".into());
    }
    let mut plan = MixPlan::new(input);
    plan.summary="Automação em regiões já existentes, usando o mesmo Mix State. Preview primeiro; nenhuma região nova será inventada.".into();
    for section in sections {
        for track in &p.tracks {
            let state = p.mix.tracks.get(&track.id).ok_or("Track sem Mix State")?;
            let mut actions = vec![];
            if (less_reverb || more_vocal) && track.role == "lead_vocal" {
                if less_reverb {
                    actions.push(crate::plan::action(
                        &track.id,
                        "reverb",
                        "send",
                        state.send * 0.65,
                        "Reduzir ambiência apenas nesta região",
                    ));
                } else {
                    actions.push(crate::plan::delta(
                        &track.id,
                        "gain",
                        "gain",
                        0.8,
                        "Presença vocal moderada apenas nesta região",
                    ));
                }
            }
            if width
                && (!only_backs || track.role == "backing_vocal")
                && track.channels == 2
                && ["backing_vocal", "guitar", "keys", "synth", "other"]
                    .contains(&track.role.as_str())
            {
                actions.push(crate::plan::action(
                    &track.id,
                    "pan",
                    "width",
                    (state.width + 0.2).min(1.5),
                    "Abertura moderada apenas nesta região; graves preservados",
                ));
            }
            for mut a in actions {
                a.start = Some(section.start);
                a.end = Some(section.end);
                plan.actions.push(a);
            }
        }
    }
    if plan.actions.is_empty() {
        return Err("Nenhuma track adequada para essa automação; confira roles e canais".into());
    }
    crate::plan::validate_plan(p, &plan)?;
    Ok(plan)
}
