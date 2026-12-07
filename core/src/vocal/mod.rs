//! Local, non-destructive vocal processing. Parameters are validated before DSP.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub mod analysis;
mod curves;
pub mod export;
pub mod plan;
pub mod processor;
pub mod timing;
pub const ROLES: &[&str] = &[
    "lead_vocal",
    "double",
    "double_l",
    "double_r",
    "harmony",
    "backing_vocal",
    "adlib",
    "whisper",
    "vocal_other",
];
pub const MODES: &[&str] = &[
    "Chromatic",
    "Ionian",
    "Dorian",
    "Phrygian",
    "Lydian",
    "Mixolydian",
    "Aeolian",
    "Locrian",
    "Harmonic minor",
    "Melodic minor",
    "Major pentatonic",
    "Minor pentatonic",
    "Blues",
    "Custom",
];
pub fn notes(mode: usize, tonic: u8, mask: u16) -> Vec<u8> {
    let offsets: &[u8] = match mode {
        0 => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        1 => &[0, 2, 4, 5, 7, 9, 11],
        2 => &[0, 2, 3, 5, 7, 9, 10],
        3 => &[0, 1, 3, 5, 7, 8, 10],
        4 => &[0, 2, 4, 6, 7, 9, 11],
        5 => &[0, 2, 4, 5, 7, 9, 10],
        6 => &[0, 2, 3, 5, 7, 8, 10],
        7 => &[0, 1, 3, 5, 6, 8, 10],
        8 => &[0, 2, 3, 5, 7, 8, 11],
        9 => &[0, 2, 3, 5, 7, 9, 11],
        10 => &[0, 2, 4, 7, 9],
        11 => &[0, 3, 5, 7, 10],
        12 => &[0, 3, 5, 6, 7, 10],
        _ => return (0..12).filter(|n| mask & (1 << n) != 0).collect(),
    };
    offsets.iter().map(|n| (n + tonic) % 12).collect()
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Workspace {
    pub tracks: BTreeMap<String, State>,
    pub lead: Option<String>,
    pub bypass: bool,
    pub plans: Vec<plan::VocalMixPlan>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    pub enabled: bool,
    pub region: Option<[f64; 2]>,
    pub context: Option<String>,
    pub cleanup: bool,
    pub dc: bool,
    pub hum: f64,
    pub noise: f64,
    pub noise_floor: f64,
    pub breath: f64,
    pub plosive: f64,
    pub pitch: bool,
    pub amount: f64,
    pub speed: f64,
    pub vibrato: bool,
    pub transitions: bool,
    pub mode: usize,
    pub tonic: u8,
    pub notes_mask: u16,
    pub deess: bool,
    pub low: f64,
    pub high: f64,
    pub threshold: f64,
    pub reduction: f64,
    pub rider: bool,
    pub rider_amount: f64,
    pub target: f64,
    pub rider_speed: f64,
    pub boost: f64,
    pub cut: f64,
    pub in_mix: bool,
    pub offset: f64,
    pub delay: bool,
    pub delay_ms: f64,
    pub feedback: f64,
    pub wet: f64,
    #[serde(with = "curves")]
    pub curves: Vec<[f64; 5]>,
    #[serde(skip)]
    pub listen: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            enabled: true,
            region: None,
            context: None,
            cleanup: false,
            dc: true,
            hum: 0.,
            noise: 0.,
            noise_floor: -65.,
            breath: 0.,
            plosive: 0.,
            pitch: false,
            amount: 0.35,
            speed: 120.,
            vibrato: true,
            transitions: true,
            mode: 0,
            tonic: 0,
            notes_mask: 4095,
            deess: false,
            low: 4500.,
            high: 10000.,
            threshold: -28.,
            reduction: 4.,
            rider: false,
            rider_amount: 0.6,
            target: -22.,
            rider_speed: 350.,
            boost: 4.,
            cut: 6.,
            in_mix: false,
            offset: 0.,
            delay: false,
            delay_ms: 250.,
            feedback: 0.2,
            wet: 0.08,
            curves: vec![],
            listen: false,
        }
    }
}
pub fn range(v: f64, lo: f64, hi: f64) -> Result<()> {
    if !v.is_finite() || v < lo || v > hi {
        Err(format!("Valor inseguro: esperado {lo}..{hi}"))
    } else {
        Ok(())
    }
}
pub fn validate(s: &State) -> Result<()> {
    for (v, l, h) in [
        (s.hum, 0., 60.),
        (s.noise, 0., 12.),
        (s.noise_floor, -100., -20.),
        (s.breath, 0., 12.),
        (s.plosive, 0., 12.),
        (s.amount, 0., 1.),
        (s.speed, 30., 500.),
        (s.low, 2000., 12000.),
        (s.high, 3000., 18000.),
        (s.threshold, -60., -6.),
        (s.reduction, 0., 12.),
        (s.rider_amount, 0., 1.),
        (s.target, -36., -10.),
        (s.rider_speed, 100., 2000.),
        (s.boost, 0., 9.),
        (s.cut, 0., 12.),
        (s.offset, -500., 500.),
        (s.delay_ms, 50., 1500.),
        (s.feedback, 0., 0.6),
        (s.wet, 0., 0.5),
    ] {
        range(v, l, h)?
    }
    if ![0., 50., 60.].contains(&s.hum)
        || s.low >= s.high
        || s.tonic > 11
        || s.mode >= MODES.len()
        || s.notes_mask == 0
        || s.notes_mask > 4095
    {
        return Err("Configuração vocal inválida".into());
    }
    if let Some([a, b]) = s.region {
        range(a, 0., 7200.)?;
        range(b, 0., 7200.)?;
        if a >= b {
            return Err("Região inválida".into());
        }
    }
    if s.in_mix && s.context.is_none() {
        return Err("Selecione um instrumental analisado para Vocal In Mix".into());
    }
    if s.curves.len() > 360001 {
        return Err("Envelope muito longo".into());
    }
    let mut last = -1.;
    for c in &s.curves {
        range(c[0], 0., 7200.)?;
        range(c[1], -100., 100.)?;
        range(c[2], -12., 9.)?;
        range(c[3], 0., 1.)?;
        range(c[4], 0., 1.)?;
        if c[0] <= last {
            return Err("Envelope fora de ordem".into());
        }
        last = c[0]
    }
    Ok(())
}
