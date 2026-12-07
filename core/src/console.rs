//! Selective SoundCraft adaptation: breakpoint evaluation and channel routing contracts.
//! Origin: storytold/soundcraft 3a28a657692c1b98b28c276d8f61df9471074f0f,
//! crates/model/src/automation.rs (MIT, see docs/SOUNDCRAFT-NOTICE.txt).
//! The graph compiler and YCS integration are new; no second audio engine is hosted.
use crate::{amp, Mix, Result, BUS_IDS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_BUSES: usize = 32;
const MAX_SENDS: usize = 8;
fn master() -> String {
    "master".into()
}
fn schema() -> u32 {
    1
}
fn enabled() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Console {
    pub schema: u32,
    pub channels: BTreeMap<String, Channel>,
    pub buses: BTreeMap<String, BusStrip>,
}
impl Default for Console {
    fn default() -> Self {
        Self {
            schema: schema(),
            channels: BTreeMap::new(),
            buses: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Channel {
    pub trim_db: f64,
    pub phase_invert: bool,
    pub fader_db: f64,
    pub output: Option<String>,
    pub sends: Vec<Send>,
    /// Read = true, Bypass = false. Live writing modes are deliberately unavailable.
    pub read: bool,
    pub lanes: Vec<Lane>,
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            trim_db: 0.,
            phase_invert: false,
            fader_db: 0.,
            output: None,
            sends: vec![],
            read: true,
            lanes: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BusStrip {
    pub name: String,
    pub gain_db: f64,
    pub pan: f64,
    pub mute: bool,
    pub output: String,
    pub sends: Vec<Send>,
    pub read: bool,
    pub lanes: Vec<Lane>,
}
impl Default for BusStrip {
    fn default() -> Self {
        Self {
            name: "Bus".into(),
            gain_db: 0.,
            pan: 0.,
            mute: false,
            output: master(),
            sends: vec![],
            read: true,
            lanes: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Send {
    pub target: String,
    pub level_db: f64,
    pub pre_fader: bool,
    #[serde(default = "enabled")]
    pub enabled: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub time: f64,
    pub value: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    /// fader_db, pan or send:N (zero-based send index). Values are absolute.
    pub parameter: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub points: Vec<Point>,
}
impl Lane {
    /// Adapted from SoundCraft AutomationLane::value_at. Continuous, per-sample
    /// interpolation in parameter units (dB for levels), held outside endpoints.
    pub fn value_at(&self, time: f64, fallback: f64) -> f64 {
        if !self.enabled {
            return fallback;
        }
        let Some(first) = self.points.first() else {
            return fallback;
        };
        if time <= first.time {
            return first.value;
        }
        let i = self.points.partition_point(|p| p.time <= time);
        match (self.points.get(i.wrapping_sub(1)), self.points.get(i)) {
            (Some(a), Some(b)) => {
                a.value + (b.value - a.value) * (time - a.time) / (b.time - a.time)
            }
            (Some(a), _) => a.value,
            _ => fallback,
        }
    }
}
fn range(v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err("Valor de console fora do intervalo".into())
    }
}
fn lanes_valid(lanes: &[Lane], sends: usize) -> Result<()> {
    if lanes.len() > sends + 2 {
        return Err("Lanes demais".into());
    }
    let mut seen = BTreeSet::new();
    for lane in lanes {
        if !seen.insert(&lane.parameter) || lane.points.len() > 4096 {
            return Err("Lane duplicada ou extensa demais".into());
        }
        let (lo, hi) = match lane.parameter.as_str() {
            "fader_db" => (-120., 12.),
            "pan" => (-1., 1.),
            key => {
                let n = key
                    .strip_prefix("send:")
                    .and_then(|s| s.parse::<usize>().ok())
                    .ok_or("Parâmetro de automação desconhecido")?;
                if n >= sends || key != format!("send:{n}") {
                    return Err("Send da automação inexistente".into());
                }
                (-120., 12.)
            }
        };
        let mut last = None;
        for p in &lane.points {
            range(p.time, 0., 1800.)?;
            range(p.value, lo, hi)?;
            if last.is_some_and(|t| p.time <= t) {
                return Err("Pontos devem ter tempos crescentes e únicos".into());
            }
            last = Some(p.time);
        }
    }
    Ok(())
}
fn destination(console: &Console, id: &str) -> bool {
    id == "master" || BUS_IDS.contains(&id) || console.buses.contains_key(id)
}
fn sends_valid(console: &Console, sends: &[Send]) -> Result<()> {
    if sends.len() > MAX_SENDS {
        return Err("Máximo de oito sends por canal".into());
    }
    for s in sends {
        range(s.level_db, -120., 12.)?;
        if !destination(console, &s.target) {
            return Err("Destino do send inexistente".into());
        }
    }
    Ok(())
}
pub fn validate(console: &Console, tracks: &BTreeMap<String, crate::Processing>) -> Result<()> {
    if console.schema != 1 || console.channels.len() > 128 || console.buses.len() > MAX_BUSES {
        return Err("Console incompatível ou excede o perfil de recursos".into());
    }
    let mut total_points = 0;
    for (id, c) in &console.channels {
        if !tracks.contains_key(id) {
            return Err("Canal inexistente no console".into());
        }
        range(c.trim_db, -60., 24.)?;
        range(c.fader_db, -120., 12.)?;
        if c.output.as_ref().is_some_and(|d| !destination(console, d)) {
            return Err("Saída de canal inexistente".into());
        }
        sends_valid(console, &c.sends)?;
        lanes_valid(&c.lanes, c.sends.len())?;
        total_points += c.lanes.iter().map(|l| l.points.len()).sum::<usize>();
    }
    for (id, b) in &console.buses {
        if !id.starts_with("bus:")
            || id.len() > 80
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b":_-".contains(&c))
            || b.name.is_empty()
            || b.name.len() > 120
        {
            return Err("Identidade de bus inválida".into());
        }
        range(b.gain_db, -120., 12.)?;
        range(b.pan, -1., 1.)?;
        if !destination(console, &b.output) {
            return Err("Saída de bus inexistente".into());
        }
        sends_valid(console, &b.sends)?;
        lanes_valid(&b.lanes, b.sends.len())?;
        total_points += b.lanes.iter().map(|l| l.points.len()).sum::<usize>();
    }
    if total_points > 32768 {
        return Err("Console excede 32768 pontos".into());
    }
    bus_order(console)?;
    Ok(())
}
/// A single reversible transaction, also used by the native command handler.
pub fn apply(project: &mut crate::Project, next: Console) -> Result<()> {
    validate(&next, &project.mix.tracks)?;
    project.mix.console = next;
    project.snapshot("Console · routing e automação", None);
    Ok(())
}
/// Stable Kahn ordering. Even bypassed/disabled send edges are validated so
/// re-enabling a send can never introduce feedback. No audio work happens here.
fn bus_order(console: &Console) -> Result<Vec<String>> {
    let mut degrees: BTreeMap<String, usize> =
        console.buses.keys().map(|k| (k.clone(), 0)).collect();
    for b in console.buses.values() {
        for d in std::iter::once(&b.output).chain(b.sends.iter().map(|s| &s.target)) {
            if let Some(n) = degrees.get_mut(d) {
                *n += 1;
            }
        }
    }
    let mut order = Vec::new();
    while let Some(id) = degrees
        .iter()
        .find(|(_, n)| **n == 0)
        .map(|(id, _)| id.clone())
    {
        degrees.remove(&id);
        if let Some(b) = console.buses.get(&id) {
            for d in std::iter::once(&b.output).chain(b.sends.iter().map(|s| &s.target)) {
                if let Some(n) = degrees.get_mut(d) {
                    *n -= 1;
                }
            }
        }
        order.push(id);
    }
    if degrees.is_empty() {
        Ok(order)
    } else {
        Err("Roteamento cíclico: saída/send retorna ao próprio bus".into())
    }
}
struct RuntimeSend {
    target: Option<usize>,
    gain: f64,
    pre: bool,
    enabled: bool,
    lane: Option<Lane>,
}
pub(crate) struct Strip {
    pub trim: f64,
    gain: f64,
    fader: Option<Lane>,
    pan: Option<Lane>,
    output: Option<usize>,
    sends: Vec<RuntimeSend>,
}
impl Strip {
    pub fn controls(&self, time: f64, pan: f64) -> (f64, f64) {
        (
            self.fader
                .as_ref()
                .map(|l| amp(l.value_at(time, 0.)))
                .unwrap_or(self.gain),
            self.pan
                .as_ref()
                .map(|l| l.value_at(time, pan))
                .unwrap_or(pan),
        )
    }
}
struct RuntimeBus {
    id: String,
    strip: Strip,
    pan: f64,
    mute: bool,
}
pub(crate) struct Runtime {
    pub channels: Vec<Strip>,
    buses: Vec<RuntimeBus>,
    order: Vec<usize>,
    frames: Vec<[f64; 2]>,
    peaks: Vec<f64>,
    output: [f64; 2],
}
fn balance(mut f: [f64; 2], pan: f64) -> [f64; 2] {
    if pan > 0. {
        f[0] *= (pan * std::f64::consts::FRAC_PI_2).cos();
    } else {
        f[1] *= (-pan * std::f64::consts::FRAC_PI_2).cos();
    }
    f
}
impl Runtime {
    pub fn new(mix: &Mix, tracks: &[String]) -> Result<Self> {
        validate(&mix.console, &mix.tracks)?;
        let names: Vec<_> = BUS_IDS
            .iter()
            .map(|s| s.to_string())
            .chain(mix.console.buses.keys().cloned())
            .collect();
        let resolve = |id: &str| names.iter().position(|s| s == id);
        let make =
            |gain: f64, output: &str, sends: &[Send], lanes: &[Lane], read: bool, trim: f64| {
                let lane = |key: &str| {
                    if read {
                        lanes
                            .iter()
                            .find(|l| l.enabled && !l.points.is_empty() && l.parameter == key)
                            .cloned()
                    } else {
                        None
                    }
                };
                Strip {
                    trim,
                    gain: amp(gain),
                    output: resolve(output),
                    fader: lane("fader_db"),
                    pan: lane("pan"),
                    sends: sends
                        .iter()
                        .enumerate()
                        .map(|(i, s)| RuntimeSend {
                            target: resolve(&s.target),
                            gain: amp(s.level_db),
                            pre: s.pre_fader,
                            enabled: s.enabled,
                            lane: lane(&format!("send:{i}")),
                        })
                        .collect(),
                }
            };
        let channels = tracks
            .iter()
            .map(|id| {
                let c = mix.console.channels.get(id).cloned().unwrap_or_default();
                let output = c
                    .output
                    .as_deref()
                    .or_else(|| mix.routing.get(id).map(String::as_str))
                    .unwrap_or("music_bus");
                make(
                    c.fader_db,
                    output,
                    &c.sends,
                    &c.lanes,
                    c.read,
                    amp(c.trim_db) * if c.phase_invert { -1. } else { 1. },
                )
            })
            .collect();
        let buses = names
            .iter()
            .map(|id| {
                if let Some(b) = mix.console.buses.get(id) {
                    RuntimeBus {
                        id: id.clone(),
                        strip: make(b.gain_db, &b.output, &b.sends, &b.lanes, b.read, 1.),
                        pan: b.pan,
                        mute: b.mute,
                    }
                } else {
                    let b = mix.buses.get(id).cloned().unwrap_or_default();
                    RuntimeBus {
                        id: id.clone(),
                        strip: make(b.gain, "master", &[], &[], false, 1.),
                        pan: 0.,
                        mute: b.mute,
                    }
                }
            })
            .collect();
        let mut order: Vec<_> = bus_order(&mix.console)?
            .iter()
            .filter_map(|id| resolve(id))
            .collect();
        order.extend(0..BUS_IDS.len());
        Ok(Self {
            channels,
            buses,
            order,
            frames: vec![[0.; 2]; names.len()],
            peaks: vec![0.; names.len()],
            output: [0.; 2],
        })
    }
    pub fn legacy_room_gain(&self, track: usize) -> f64 {
        match self.channels[track].output {
            Some(i) if i < BUS_IDS.len() => {
                if self.buses[i].mute {
                    0.
                } else {
                    self.buses[i].strip.gain
                }
            }
            _ => 1.,
        }
    }
    pub fn clear(&mut self) {
        self.frames.fill([0.; 2]);
        self.output = [0.; 2];
    }
    pub fn add_reverb(&mut self, f: [f64; 2]) {
        for c in 0..2 {
            self.frames[3][c] += f[c];
        }
    }
    pub fn route_track(&mut self, i: usize, pre: [f64; 2], post: [f64; 2], time: f64) {
        Self::route(
            &self.channels[i],
            pre,
            post,
            time,
            &mut self.frames,
            &mut self.output,
        );
    }
    fn route(
        strip: &Strip,
        pre: [f64; 2],
        post: [f64; 2],
        time: f64,
        frames: &mut [[f64; 2]],
        output: &mut [f64; 2],
    ) {
        let target = match strip.output {
            Some(i) => &mut frames[i],
            None => &mut *output,
        };
        for c in 0..2 {
            target[c] += post[c];
        }
        for s in &strip.sends {
            if !s.enabled {
                continue;
            }
            let gain = s
                .lane
                .as_ref()
                .map(|l| amp(l.value_at(time, 0.)))
                .unwrap_or(s.gain);
            let f = if s.pre { pre } else { post };
            let target = match s.target {
                Some(i) => &mut frames[i],
                None => &mut *output,
            };
            for c in 0..2 {
                target[c] += f[c] * gain;
            }
        }
    }
    pub fn finish(&mut self, time: f64) -> [f64; 2] {
        for &i in &self.order {
            let b = &self.buses[i];
            if b.mute {
                continue;
            }
            let pre = self.frames[i];
            let (g, p) = b.strip.controls(time, b.pan);
            let mut post = balance(pre, p);
            for v in &mut post {
                *v *= g;
            }
            self.peaks[i] = self.peaks[i].max(post[0].abs()).max(post[1].abs());
            Self::route(
                &b.strip,
                pre,
                post,
                time,
                &mut self.frames,
                &mut self.output,
            );
        }
        self.output
    }
    pub fn meters(&mut self, out: &mut BTreeMap<String, f64>) {
        for (b, peak) in self.buses.iter().zip(self.peaks.iter_mut()) {
            out.insert(b.id.clone(), crate::db(*peak));
            *peak = 0.;
        }
    }
}
