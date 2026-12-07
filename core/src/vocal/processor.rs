use super::*;
use crate::{
    audio::Audio,
    dsp::Biquad,
    model::{amp, db, EqBand},
};
pub struct Processor {
    pub state: State,
    sr: u32,
    phase: f64,
    dc: Biquad,
    hum: Biquad,
    low: Biquad,
    high: Biquad,
    plosive: Biquad,
    env: f64,
    gr: f64,
    gate: f64,
    delay: Vec<[f64; 2]>,
    cursor: usize,
    previous: Option<usize>,
}
fn filter(kind: &str, f: f64, g: f64, q: f64, sr: u32) -> Biquad {
    Biquad::new(
        &EqBand {
            kind: kind.into(),
            frequency: f,
            gain: g,
            q,
            enabled: true,
        },
        sr,
    )
}
impl Processor {
    pub fn new(s: State, sr: u32) -> Result<Self> {
        validate(&s)?;
        if !(8000..=192000).contains(&sr) {
            return Err("Sample rate inválido".into());
        }
        Ok(Self {
            dc: filter("highpass", 8., 0., 0.707, sr),
            hum: filter("peaking", s.hum.max(50.), -12., 10., sr),
            low: filter("highpass", s.low, 0., 0.707, sr),
            high: filter("lowpass", s.high, 0., 0.707, sr),
            plosive: filter("lowpass", 160., 0., 0.707, sr),
            delay: vec![[0.; 2]; (s.delay_ms * 0.001 * sr as f64).round().max(1.) as usize],
            state: s,
            sr,
            phase: 0.,
            env: 0.,
            gr: 1.,
            gate: 1.,
            cursor: 0,
            previous: None,
        })
    }
    pub fn reset(&mut self) {
        self.dc.reset();
        self.hum.reset();
        self.low.reset();
        self.high.reset();
        self.plosive.reset();
        self.env = 0.;
        self.gr = 1.;
        self.gate = 1.;
        self.phase = self.sr as f64 * 0.025;
        self.delay.fill([0.; 2]);
        self.cursor = 0;
        self.previous = None;
    }
    fn read(a: &Audio, t: f64) -> [f64; 2] {
        if t < 0. {
            return [0.; 2];
        }
        let i = t.floor() as usize;
        let f = t - i as f64;
        let x = a.frame(i);
        let y = a.frame(i + 1);
        std::array::from_fn(|c| x[c] + (y[c] - x[c]) * f)
    }
    pub fn frame(&mut self, a: &Audio, i: usize) -> [f64; 2] {
        let raw = a.frame(i);
        if !self.state.enabled {
            return raw;
        }
        if self.previous.is_none_or(|p| p + 1 != i) {
            self.reset()
        }
        self.previous = Some(i);
        let t = i as f64 / self.sr as f64;
        let wet = if let Some([start, end]) = self.state.region {
            ((t - start) / 0.015)
                .clamp(0., 1.)
                .min(((end - t) / 0.015).clamp(0., 1.))
        } else {
            1.
        };
        if wet == 0. {
            return raw;
        }
        let n = self.state.curves.partition_point(|c| c[0] <= t);
        let c = if self.state.curves.is_empty() {
            [t, 0., 0., 0., 0.]
        } else {
            let a = self.state.curves[n.saturating_sub(1)];
            let b = self.state.curves[n.min(self.state.curves.len() - 1)];
            let f = if b[0] > a[0] {
                ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.)
            } else {
                0.
            };
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
        };
        let pos = i as f64 - self.state.offset * self.sr as f64 / 1000.;
        let mut x = Self::read(a, pos);
        if self.state.pitch && c[1].abs() > 0.01 {
            let w = self.sr as f64 * 0.05;
            self.phase = (self.phase + 2f64.powf(c[1] / 1200.) - 1.).rem_euclid(w);
            let phase2 = (self.phase + w / 2.).rem_euclid(w);
            let weight = 0.5 - 0.5 * (std::f64::consts::TAU * self.phase / w).cos();
            let l = Self::read(a, pos + self.phase - w / 2.);
            let r = Self::read(a, pos + phase2 - w / 2.);
            x = std::array::from_fn(|k| weight * l[k] + (1. - weight) * r[k]);
        }
        if self.state.cleanup {
            if self.state.dc {
                x = self.dc.process(x)
            }
            if self.state.hum > 0. {
                x = self.hum.process(x)
            }
            let level = db(x[0].abs().max(x[1].abs()));
            let gate = amp(
                -self.state.noise * ((self.state.noise_floor + 8. - level) / 12.).clamp(0., 1.)
            );
            self.gate += (gate - self.gate) * (1. - (-1. / (0.06 * self.sr as f64)).exp());
            let low = self.plosive.process(x);
            let plosive = 1. - amp(-c[4] * self.state.plosive);
            let breath = amp(-c[3] * self.state.breath);
            x = std::array::from_fn(|k| (x[k] - low[k] * plosive) * breath * self.gate);
        }
        let band = self.high.process(self.low.process(x));
        let peak = band[0].abs().max(band[1].abs());
        let coeff = if peak > self.env { 0.002 } else { 0.06 };
        self.env += (peak - self.env) * (1. - (-1. / (coeff * self.sr as f64)).exp());
        let goal = if self.state.deess {
            amp(-((db(self.env) - self.state.threshold) * 0.65).clamp(0., self.state.reduction))
        } else {
            1.
        };
        self.gr += (goal - self.gr) * (1. - (-1. / (0.004 * self.sr as f64)).exp());
        let removed = band.map(|v| v * (1. - self.gr));
        if self.state.listen {
            return removed.map(|v| v * wet);
        }
        for k in 0..2 {
            x[k] -= removed[k];
            if self.state.rider {
                x[k] *= amp(c[2])
            }
        }
        if self.state.delay {
            let delayed = self.delay[self.cursor];
            self.delay[self.cursor] =
                std::array::from_fn(|k| x[k] + delayed[k] * self.state.feedback);
            self.cursor = (self.cursor + 1) % self.delay.len();
            for k in 0..2 {
                x[k] += delayed[k] * self.state.wet
            }
        }
        std::array::from_fn(|k| raw[k] + (x[k] - raw[k]) * wet)
    }
}
