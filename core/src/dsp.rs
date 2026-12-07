use crate::{audio::Audio, model::*, Result};
use std::collections::BTreeMap;
const PI: f64 = std::f64::consts::PI;
#[derive(Clone)]
pub struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
    enabled: bool,
}
impl Biquad {
    pub fn new(e: &EqBand, sr: u32) -> Self {
        let w = 2.0 * PI * e.frequency.min(sr as f64 * 0.475) / sr as f64;
        let (c, s) = (w.cos(), w.sin());
        let alpha = s / (2.0 * e.q);
        let aa = 10f64.powf(e.gain / 40.0);
        let beta = 2.0 * aa.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match e.kind.as_str() {
            "highpass" => (
                (1.0 + c) / 2.0,
                -(1.0 + c),
                (1.0 + c) / 2.0,
                1.0 + alpha,
                -2.0 * c,
                1.0 - alpha,
            ),
            "lowpass" => (
                (1.0 - c) / 2.0,
                1.0 - c,
                (1.0 - c) / 2.0,
                1.0 + alpha,
                -2.0 * c,
                1.0 - alpha,
            ),
            "lowshelf" => (
                aa * ((aa + 1.0) - (aa - 1.0) * c + beta),
                2.0 * aa * ((aa - 1.0) - (aa + 1.0) * c),
                aa * ((aa + 1.0) - (aa - 1.0) * c - beta),
                (aa + 1.0) + (aa - 1.0) * c + beta,
                -2.0 * ((aa - 1.0) + (aa + 1.0) * c),
                (aa + 1.0) + (aa - 1.0) * c - beta,
            ),
            "highshelf" => (
                aa * ((aa + 1.0) + (aa - 1.0) * c + beta),
                -2.0 * aa * ((aa - 1.0) + (aa + 1.0) * c),
                aa * ((aa + 1.0) + (aa - 1.0) * c - beta),
                (aa + 1.0) - (aa - 1.0) * c + beta,
                2.0 * ((aa - 1.0) - (aa + 1.0) * c),
                (aa + 1.0) - (aa - 1.0) * c - beta,
            ),
            _ => (
                1.0 + alpha * aa,
                -2.0 * c,
                1.0 - alpha * aa,
                1.0 + alpha / aa,
                -2.0 * c,
                1.0 - alpha / aa,
            ),
        };
        Self {
            b: [b0 / a0, b1 / a0, b2 / a0],
            a: [a1 / a0, a2 / a0],
            z: [[0.0; 2]; 2],
            enabled: e.enabled,
        }
    }
    /// Clear delay memory without allocating (seek/reset on the audio thread).
    pub fn reset(&mut self) {
        self.z = [[0.0; 2]; 2];
    }
    #[inline]
    pub fn process(&mut self, f: [f64; 2]) -> [f64; 2] {
        if !self.enabled {
            return f;
        }
        let mut out = [0.0; 2];
        for c in 0..2 {
            let y = self.b[0] * f[c] + self.z[c][0];
            self.z[c][0] = self.b[1] * f[c] - self.a[0] * y + self.z[c][1];
            self.z[c][1] = self.b[2] * f[c] - self.a[1] * y;
            out[c] = if y.abs() < 1e-25 { 0.0 } else { y };
        }
        out
    }
}
struct TrackDsp {
    p: Processing,
    eq: Vec<Biquad>,
    env: f64,
    duck: f64,
    side_index: Option<usize>,
    gain: f64,
    comp_a: f64,
    comp_r: f64,
    duck_a: f64,
    duck_r: f64,
    drive: f64,
    output: f64,
    pub reduction: f64,
}
fn coeff(ms: f64, sr: u32) -> f64 {
    (-1.0 / (ms * 0.001 * sr as f64)).exp()
}
impl TrackDsp {
    fn new(p: Processing, sr: u32, side_index: Option<usize>) -> Self {
        Self {
            eq: p.eq.iter().map(|e| Biquad::new(e, sr)).collect(),
            env: 0.0,
            duck: 0.0,
            side_index,
            gain: amp(p.gain),
            comp_a: coeff(p.compressor.attack, sr),
            comp_r: coeff(p.compressor.release, sr),
            duck_a: coeff(p.sidechain.attack, sr),
            duck_r: coeff(p.sidechain.release, sr),
            drive: amp(p.saturation.drive),
            output: amp(p.saturation.output),
            reduction: 0.0,
            p,
        }
    }
    #[inline]
    fn process(&mut self, mut f: [f64; 2], side: f64) -> [f64; 2] {
        for x in &mut f {
            *x *= self.gain;
        }
        for eq in &mut self.eq {
            f = eq.process(f)
        }
        if self.p.compressor.enabled {
            let level = f[0].abs().max(f[1].abs());
            let c = if level > self.env {
                self.comp_a
            } else {
                self.comp_r
            };
            self.env = c * self.env + (1.0 - c) * level;
            let over = db(self.env) - self.p.compressor.threshold;
            let reduction = if over < -3.0 {
                0.0
            } else if over > 3.0 {
                over * (1.0 - 1.0 / self.p.compressor.ratio)
            } else {
                (over + 3.0).powi(2) / 12.0 * (1.0 - 1.0 / self.p.compressor.ratio)
            };
            self.reduction = reduction;
            let g = amp(-reduction + self.p.compressor.makeup);
            for x in &mut f {
                *x *= 1.0 - self.p.compressor.mix + self.p.compressor.mix * g;
            }
        }
        if self.p.saturation.mix > 0.0 {
            for x in &mut f {
                let y = (*x * self.drive).tanh() / self.drive.sqrt();
                *x = (*x * (1.0 - self.p.saturation.mix) + y * self.p.saturation.mix) * self.output;
            }
        }
        if self.side_index.is_some() && self.p.sidechain.amount > 0.0 {
            let activation = ((db(side) - self.p.sidechain.threshold) / 18.0).clamp(0.0, 1.0);
            let c = if activation > self.duck {
                self.duck_a
            } else {
                self.duck_r
            };
            self.duck = c * self.duck + (1.0 - c) * activation;
            let g = amp(-self.duck * self.p.sidechain.amount);
            for x in &mut f {
                *x *= g;
            }
        }
        f
    }
}
struct Comb {
    buffer: Vec<f64>,
    i: usize,
    feedback: f64,
    filter: f64,
    damping: f64,
}
impl Comb {
    fn new(len: usize, decay: f64, sr: u32, damping: f64) -> Self {
        Self {
            buffer: vec![0.0; len],
            i: 0,
            feedback: 10f64.powf(-3.0 * len as f64 / sr as f64 / decay),
            filter: 0.0,
            damping,
        }
    }
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.buffer[self.i];
        self.filter = y * (1.0 - self.damping) + self.filter * self.damping;
        self.buffer[self.i] = x + self.filter * self.feedback;
        self.i = (self.i + 1) % self.buffer.len();
        y
    }
}
struct Allpass {
    buffer: Vec<f64>,
    i: usize,
}
impl Allpass {
    fn new(n: usize) -> Self {
        Self {
            buffer: vec![0.0; n],
            i: 0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let v = self.buffer[self.i];
        let y = v - x;
        self.buffer[self.i] = x + v * 0.5;
        self.i = (self.i + 1) % self.buffer.len();
        y
    }
}
struct Reverb {
    combs: [Vec<Comb>; 2],
    diffusers: [Vec<Allpass>; 2],
    pre: Vec<[f64; 2]>,
    i: usize,
    wet: f64,
}
impl Reverb {
    fn new(p: &ReverbSettings, sr: u32) -> Self {
        let combs = std::array::from_fn(|c| {
            [1557, 1617, 1491, 1422]
                .iter()
                .map(|n| {
                    Comb::new(
                        ((*n + c * 23) as f64 * sr as f64 / 44100.0).round() as usize,
                        p.decay,
                        sr,
                        p.damping,
                    )
                })
                .collect()
        });
        let diffusers = std::array::from_fn(|c| {
            [225, 556]
                .iter()
                .map(
                    |n| Allpass::new(((*n + c * 17) as f64 * sr as f64 / 44100.0).round() as usize),
                )
                .collect()
        });
        Self {
            combs,
            diffusers,
            pre: vec![[0.0; 2]; ((p.predelay * sr as f64 / 1000.0) as usize).max(1)],
            i: 0,
            wet: p.wet,
        }
    }
    #[inline]
    fn tick(&mut self, x: [f64; 2]) -> [f64; 2] {
        let delayed = self.pre[self.i];
        self.pre[self.i] = x;
        self.i = (self.i + 1) % self.pre.len();
        let mut out = [0.0; 2];
        for c in 0..2 {
            let input = (delayed[c] * 0.7 + delayed[1 - c] * 0.3) * 0.18;
            let mut y = 0.0;
            for comb in &mut self.combs[c] {
                y += comb.tick(input)
            }
            for a in &mut self.diffusers[c] {
                y = a.tick(y)
            }
            out[c] = y * self.wet;
        }
        out
    }
}
pub struct Renderer {
    pub position: usize,
    source_position: usize,
    primed: bool,
    mastering: crate::mastering::MasterProcessor,
    translation: crate::translation::TranslationMonitor,
    pub sr: u32,
    pub duration: usize,
    ids: Vec<String>,
    sources: Vec<Audio>,
    dsps: Vec<TrackDsp>,
    vocals: Vec<Option<crate::vocal::processor::Processor>>,
    raw: Vec<[f64; 2]>,
    pub peaks: Vec<f64>,
    /// Actual post-track DSP frames, in source BTreeMap order, before buses/master.
    pub track_frames: Vec<[f32; 2]>,
    console: Option<crate::console::Runtime>,
    bus_index: Vec<usize>,
    bus_gain: [f64; 4],
    bus_peaks: [f64; 4],
    reverb: Reverb,
    master: f64,
    any_solo: bool,
    automation: Vec<Action>,
    pub fault: bool,
}
impl Renderer {
    pub fn new(
        sources: &BTreeMap<String, Audio>,
        mix: &Mix,
        automation: &[Action],
        sr: u32,
    ) -> Result<Self> {
        let ids: Vec<String> = sources.keys().cloned().collect();
        let console = if mix.console.channels.is_empty() && mix.console.buses.is_empty() {
            crate::console::validate(&mix.console, &mix.tracks)?; None
        } else { Some(crate::console::Runtime::new(mix, &ids)?) };
        let audio: Vec<_> = ids.iter().map(|id| sources[id].clone()).collect();
        if audio.iter().any(|s| s.sr != sr) {
            return Err("Sample rates do engine incompatíveis".into());
        }
        let dsps = ids
            .iter()
            .map(|id| {
                let mut p = mix.tracks.get(id).cloned().unwrap_or_default();
                if mix.vocal.bypass && mix.vocal.tracks.contains_key(id) {
                    for band in &mut p.eq { band.enabled=false; }
                    p.compressor.enabled=false; p.saturation.mix=0.;p.send=0.;p.sidechain.amount=0.;
                }
                let side_index = p
                    .sidechain
                    .source
                    .as_ref()
                    .and_then(|s| ids.iter().position(|id| id == s));
                TrackDsp::new(p, sr, side_index)
            })
            .collect();
        let vocals = ids.iter().map(|id| {
            if mix.vocal.bypass { Ok(None) } else { mix.vocal.tracks.get(id).map(|s| crate::vocal::processor::Processor::new(s.clone(),sr)).transpose() }
        }).collect::<Result<Vec<_>>>()?;
        let duration = if mix.vocal.tracks.is_empty() { audio.iter().map(|a| a.frames()).max().unwrap_or(0) } else { crate::vocal::export::frames(sources,mix,sr) };
        let any_solo = mix.tracks.values().any(|p| p.solo);
        let bus_index = ids
            .iter()
            .map(|id| {
                let bus = mix
                    .routing
                    .get(id)
                    .map(String::as_str)
                    .unwrap_or("music_bus");
                BUS_IDS.iter().position(|known| *known == bus).unwrap_or(2)
            })
            .collect();
        let bus_gain = std::array::from_fn(|i| {
            mix.buses
                .get(BUS_IDS[i])
                .map(|b| if b.mute { 0.0 } else { amp(b.gain) })
                .unwrap_or(1.0)
        });
        Ok(Self {
            position: 0,
            source_position: 0,
            primed: false,
            mastering: crate::mastering::MasterProcessor::new(&mix.mastering, sr)?,
            translation: crate::translation::TranslationMonitor::new("bypass", sr)?,
            sr,
            duration,
            raw: vec![[0.0; 2]; ids.len()],
            peaks: vec![0.0; ids.len()],
            track_frames: vec![[0.0; 2]; ids.len()],
            console,
            bus_index,
            bus_gain,
            bus_peaks: [0.0; 4],
            ids,
            sources: audio,
            dsps,
            vocals,
            reverb: Reverb::new(&mix.reverb, sr),
            master: amp(mix.master),
            any_solo,
            automation: automation.to_vec(),
            fault: false,
        })
    }
    pub fn seek(&mut self, frame: usize) {
        self.position = frame;
        self.source_position = frame;
        self.primed = false;
        self.mastering.reset();
    }
    pub fn master_meters(&self) -> crate::mastering::MasterMeters {
        self.mastering.meters()
    }
    pub fn set_translation(&mut self, preset: &str) -> Result<()> {
        self.translation = crate::translation::TranslationMonitor::new(preset, self.sr)?;
        Ok(())
    }
    pub fn master_latency_frames(&self) -> usize {
        self.mastering.latency_frames()
    }

    pub fn reductions(&self) -> BTreeMap<String, f64> {
        self.ids
            .iter()
            .cloned()
            .zip(self.dsps.iter().map(|d| d.reduction))
            .collect()
    }
    pub fn meters(&mut self) -> BTreeMap<String, f64> {
        let mut m: BTreeMap<String, f64> = self
            .ids
            .iter()
            .cloned()
            .zip(self.peaks.iter().map(|v| db(*v)))
            .collect();
        self.peaks.fill(0.0);
        for (i, bus) in BUS_IDS.iter().enumerate() {
            m.insert((*bus).into(), db(self.bus_peaks[i]));
        }
        self.bus_peaks.fill(0.0);
        if let Some(console) = &mut self.console { console.meters(&mut m); }
        m
    }
    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        // Prime exactly the lookahead delay once so all states return source-aligned
        // audio. The same path is used for realtime, offline and loudness analysis.
        if !self.primed {
            for _ in 0..self.mastering.latency_frames() {
                let f = self.next_mix_frame();
                self.mastering.process(f);
            }
            self.primed = true;
        }
        let f = self.next_mix_frame();
        let mut out = self.mastering.process(f);
        out = self.translation.process(out);
        for sample in &mut out {
            if !sample.is_finite() {
                *sample = 0.0;
                self.fault = true;
            }
        }
        self.position += 1;
        out
    }
    #[inline]
    fn next_mix_frame(&mut self) -> [f32; 2] {
        let time = self.source_position as f64 / self.sr as f64;
        if let Some(console) = &mut self.console { console.clear(); }
        let mut output = [0.0; 2];
        let mut buses = [[0.0; 2]; 4];
        self.track_frames.fill([0.0; 2]);
        let mut sends = [0.0; 2];
        for i in 0..self.sources.len() {
            self.raw[i] = if let Some(v)=&mut self.vocals[i] { v.frame(&self.sources[i], self.source_position) } else { self.sources[i].frame(self.source_position) };
        }
        for i in 0..self.sources.len() {
            let dsp = &mut self.dsps[i];
            let side = dsp
                .side_index
                .map(|s| self.raw[s][0].abs().max(self.raw[s][1].abs()))
                .unwrap_or(0.0);
            let trim = self.console.as_ref().map(|c| c.channels[i].trim).unwrap_or(1.);
            let input = [self.raw[i][0] * trim, self.raw[i][1] * trim];
            let mut f = dsp.process(input, side);
            if dsp.p.mute || (self.any_solo && !dsp.p.solo) {
                continue;
            }
            let (mut g, mut pan, mut width, mut send) = (1.0, dsp.p.pan, dsp.p.width, dsp.p.send);
            for a in &self.automation {
                if a.track_id != self.ids[i] {
                    continue;
                }
                if let (Some(start), Some(end)) = (a.start, a.end) {
                    if time >= start && time < end {
                        let blend = ((time - start) / 0.05)
                            .min((end - time) / 0.05)
                            .clamp(0.0, 1.0);
                        match a.parameter.as_str() {
                            "gain" => {
                                g *= amp(if a.operation == "delta" {
                                    a.value * blend
                                } else {
                                    (a.value - dsp.p.gain) * blend
                                })
                            }
                            "pan" => {
                                pan += if a.operation == "delta" {
                                    a.value * blend
                                } else {
                                    (a.value - pan) * blend
                                }
                            }
                            "width" => {
                                width += if a.operation == "delta" {
                                    a.value * blend
                                } else {
                                    (a.value - width) * blend
                                }
                            }
                            "send" => {
                                send += if a.operation == "delta" {
                                    a.value * blend
                                } else {
                                    (a.value - send) * blend
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            let mut console_fader = 1.;
            if let Some(console) = &self.console {
                let (fader, automated_pan) = console.channels[i].controls(time, pan);
                console_fader = fader; pan = automated_pan;
            }
            let mid = (f[0] + f[1]) * 0.5;
            let side = (f[0] - f[1]) * 0.5 * width;
            f = [mid + side, mid - side];
            let pre_fader = [f[0] * g, f[1] * g];
            let pan = pan.clamp(-1.0, 1.0);
            if self.sources[i].channels == 1 {
                f[0] *= ((pan + 1.0) * PI / 4.0).cos();
                f[1] *= ((pan + 1.0) * PI / 4.0).sin();
            } else if pan > 0.0 {
                f[0] *= (pan * PI / 2.0).cos();
            } else {
                f[1] *= (-pan * PI / 2.0).cos();
            }
            for c in 0..2 {
                f[c] *= g * console_fader;
                self.track_frames[i][c] = f[c] as f32;
                let bus = self.bus_index[i];
                buses[bus][c] += f[c];
                let room_bus_gain = self.console.as_ref().map(|r| r.legacy_room_gain(i)).unwrap_or(self.bus_gain[bus]);
                sends[c] += f[c] * send.clamp(0.0, 1.0) * room_bus_gain;
            }
            if let Some(console) = &mut self.console { console.route_track(i, pre_fader, f, time); }
            self.peaks[i] = self.peaks[i].max(f[0].abs()).max(f[1].abs());
        }
        let reverb = self.reverb.tick(sends);
        // All track sums pass through their actual bus. Shared reverb returns to FX BUS.
        for c in 0..2 {
            buses[3][c] += reverb[c];
        }
        for (i, bus) in buses.iter().enumerate() {
            for c in 0..2 {
                let sample = bus[c] * self.bus_gain[i];
                output[c] += sample;
                self.bus_peaks[i] = self.bus_peaks[i].max(sample.abs());
            }
        }
        if let Some(console) = &mut self.console { console.add_reverb(reverb); output = console.finish(time); }
        for c in 0..2 {
            output[c] *= self.master;
            if !output[c].is_finite() {
                output[c] = 0.0;
                self.fault = true;
            }
        }
        self.source_position += 1;
        [output[0] as f32, output[1] as f32]
    }
}
pub fn render(
    sources: &BTreeMap<String, Audio>,
    mix: &Mix,
    automation: &[Action],
    sr: u32,
    tail: bool,
) -> Result<Vec<[f32; 2]>> {
    let mut r = Renderer::new(sources, mix, automation, sr)?;
    let tail_frames = if tail && mix.tracks.values().any(|p| p.send > 0.0) {
        ((mix.reverb.decay + mix.reverb.predelay / 1000.0) * sr as f64) as usize
    } else {
        0
    };
    let n = r.duration + tail_frames;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(r.next_frame());
    }
    if r.fault || r.master_meters().fault {
        return Err("O motor detectou um resultado DSP inválido e silenciou a saída".into());
    }
    Ok(out)
}
pub fn measure(
    sources: &BTreeMap<String, Audio>,
    mix: &Mix,
    automation: &[Action],
    sr: u32,
    seconds: Option<f64>,
) -> Result<(f64, f64)> {
    let mut r = Renderer::new(sources, mix, automation, sr)?;
    let n = seconds
        .map(|s| (s * sr as f64) as usize)
        .unwrap_or(r.duration)
        .min(r.duration);
    let (mut peak, mut sum) = (0.0f64, 0.0);
    for _ in 0..n {
        let f = r.next_frame();
        for x in f {
            peak = peak.max(x.abs() as f64);
            sum += (x as f64).powi(2)
        }
    }
    if r.fault || r.master_meters().fault {
        return Err("DSP inválido durante medição".into());
    }
    Ok((db(peak), db((sum / (n.max(1) * 2) as f64).sqrt())))
}
