use super::model::*;
use crate::{
    dsp::Biquad,
    model::{amp, db},
    Result,
};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, f64::consts::PI};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MasterMeters {
    pub input_peak_dbfs: f64,
    pub trimmed_peak_dbfs: f64,
    pub output_peak_dbfs: f64,
    pub input_headroom_db: f64,
    pub output_headroom_db: f64,
    pub dynamic_eq_reduction_db: [f64; 3],
    pub compressor_reduction_db: f64,
    pub clipper_reduction_db: f64,
    pub limiter_reduction_db: f64,
    pub correlation: Option<f64>,
    pub fault: bool,
}

fn coefficient(ms: f64, sr: u32) -> f64 {
    (-1.0 / (ms * 0.001 * sr as f64)).exp()
}
fn peak(x: [f64; 2]) -> f64 {
    x[0].abs().max(x[1].abs())
}

/// Constant-peak-gain RBJ bandpass. Fixed coefficients; modulation changes only
/// the amount mixed back into the dry signal, avoiding filter-state resets.
struct Bandpass {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}
impl Bandpass {
    fn new(frequency: f64, q: f64, sr: u32) -> Self {
        let w = 2.0 * PI * frequency.min(sr as f64 * 0.475) / sr as f64;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b: [alpha / a0, 0.0, -alpha / a0],
            a: [-2.0 * w.cos() / a0, (1.0 - alpha) / a0],
            z: [[0.0; 2]; 2],
        }
    }
    fn process(&mut self, f: [f64; 2]) -> [f64; 2] {
        std::array::from_fn(|c| {
            let y = self.b[0] * f[c] + self.z[c][0];
            self.z[c][0] = self.b[1] * f[c] - self.a[0] * y + self.z[c][1];
            self.z[c][1] = self.b[2] * f[c] - self.a[1] * y;
            if y.abs() < 1e-25 {
                0.0
            } else {
                y
            }
        })
    }
}
struct DynamicBandDsp {
    p: DynamicEqBand,
    band: Bandpass,
    attack: f64,
    release: f64,
    reduction: f64,
}
impl DynamicBandDsp {
    fn new(p: &DynamicEqBand, sr: u32) -> Self {
        Self {
            p: p.clone(),
            band: Bandpass::new(p.frequency, p.q, sr),
            attack: coefficient(p.attack, sr),
            release: coefficient(p.release, sr),
            reduction: 0.0,
        }
    }
    fn process(&mut self, f: [f64; 2]) -> [f64; 2] {
        if !self.p.enabled || self.p.range == 0.0 {
            return f;
        }
        let band = self.band.process(f);
        let target = (db(peak(band)) - self.p.threshold).clamp(0.0, self.p.range);
        let k = if target > self.reduction {
            self.attack
        } else {
            self.release
        };
        self.reduction = k * self.reduction + (1.0 - k) * target;
        let amount = amp(-self.reduction) - 1.0;
        [f[0] + amount * band[0], f[1] + amount * band[1]]
    }
}

/// Complementary side-only bands: low=L1(side), mid=L2(side)-low,
/// high=side-L2(side). Unity widths are a true identity, not three independent
/// crossover filters whose phase responses accidentally alter the master.
struct ImagingDsp {
    low: f64,
    high: f64,
    mono: [f64; 2],
    low_k: f64,
    high_k: f64,
    mono_k: f64,
}
impl ImagingDsp {
    fn new(p: &MasterImaging, sr: u32) -> Self {
        let k = |hz: f64| (-2.0 * PI * hz.min(sr as f64 * 0.475) / sr as f64).exp();
        Self {
            low: 0.0,
            high: 0.0,
            mono: [0.0; 2],
            low_k: k(p.low_split_hz),
            high_k: k(p.high_split_hz),
            mono_k: k(p.mono_low_hz),
        }
    }
    fn process(&mut self, f: [f64; 2], p: &MasterImaging) -> [f64; 2] {
        if !p.enabled
            || (!p.mono_low_enabled
                && p.low_width == 1.0
                && p.mid_width == 1.0
                && p.high_width == 1.0)
        {
            return f;
        }
        let mid = (f[0] + f[1]) * 0.5;
        let side = (f[0] - f[1]) * 0.5;
        self.low = self.low_k * self.low + (1.0 - self.low_k) * side;
        self.high = self.high_k * self.high + (1.0 - self.high_k) * side;
        let mut shaped = self.low * p.low_width
            + (self.high - self.low) * p.mid_width
            + (side - self.high) * p.high_width;
        if p.mono_low_enabled {
            // Two complementary one-pole highpasses in the side channel,
            // ~12 dB/oct low-side attenuation, not a perfect brickwall mono cut.
            for lp in &mut self.mono {
                *lp = self.mono_k * (*lp) + (1.0 - self.mono_k) * shaped;
                shaped -= *lp;
            }
        }
        [mid + shaped, mid - shaped]
    }
}

// The Hann-windowed sinc 48-tap / 4-phase coefficient construction follows
// libebur128 / ebur128's interpolation method. Attribution and MIT permission:
// Copyright (c) 2011 Jan Kokemüller
// Copyright (c) 2020 Sebastian Dröge <sebastian@centricular.com>
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.
struct IntersampleDetector {
    coefficients: [[f64; 4]; 12],
    history: [[f64; 2]; 12],
    cursor: usize,
}
impl IntersampleDetector {
    fn new() -> Self {
        let coefficients = std::array::from_fn(|tap| {
            std::array::from_fn(|phase| {
                let j = (4 * tap + phase) as f64;
                let window = 0.5 * (1.0 - (2.0 * PI * j / 48.0).cos());
                let distance = (j - 24.0) * PI / 4.0;
                if distance.abs() < 1e-9 {
                    window
                } else {
                    window * distance.sin() / distance
                }
            })
        });
        Self {
            coefficients,
            history: [[0.0; 2]; 12],
            cursor: 0,
        }
    }
    fn process(&mut self, f: [f64; 2]) -> f64 {
        self.cursor = (self.cursor + 11) % 12;
        self.history[self.cursor] = f;
        let mut result = peak(f); // Never under-read the actual sample peaks.
        for phase in 0..4 {
            let mut interpolated = [0.0; 2];
            for tap in 0..12 {
                let input = self.history[(self.cursor + tap) % 12];
                for c in 0..2 {
                    interpolated[c] += self.coefficients[tap][phase] * input[c];
                }
            }
            result = result.max(peak(interpolated));
        }
        result
    }
}

struct LimiterDsp {
    detector: IntersampleDetector,
    delay: Vec<[f64; 2]>,
    cursor: usize,
    peaks: VecDeque<(u64, f64)>,
    counter: u64,
    gain: f64,
    release: f64,
    ceiling: f64,
    input_gain: f64,
}
impl LimiterDsp {
    fn new(p: &MasterLimiter, sr: u32) -> Self {
        let delay = (p.lookahead * sr as f64 / 1000.0).round() as usize + 12;
        Self {
            detector: IntersampleDetector::new(),
            delay: vec![[0.0; 2]; delay],
            cursor: 0,
            // Worst case monotonic-decreasing input holds one entry per frame.
            peaks: VecDeque::with_capacity(delay + 14),
            counter: 0,
            gain: 1.0,
            release: coefficient(p.release, sr),
            ceiling: amp(p.ceiling - 0.5),
            input_gain: amp(p.input_gain),
        }
    }
    fn process(&mut self, mut f: [f64; 2]) -> [f64; 2] {
        for x in &mut f {
            *x *= self.input_gain;
        }
        let detected = self.detector.process(f);
        // Hold the peak throughout lookahead and interpolation support. All
        // operations are fixed memory or amortized O(1), without DSP allocations.
        while self.peaks.back().is_some_and(|(_, v)| *v <= detected) {
            self.peaks.pop_back();
        }
        self.peaks.push_back((self.counter, detected));
        let window = self.delay.len() as u64 + 12;
        while self
            .peaks
            .front()
            .is_some_and(|(at, _)| at.saturating_add(window) < self.counter)
        {
            self.peaks.pop_front();
        }
        let maximum = self.peaks.front().map(|(_, v)| *v).unwrap_or(0.0);
        let target = (self.ceiling / maximum.max(1e-20)).min(1.0);
        if target < self.gain {
            self.gain = target;
        } else {
            self.gain = self.release * self.gain + (1.0 - self.release) * target;
        }
        let delayed = self.delay[self.cursor];
        self.delay[self.cursor] = f;
        self.cursor = (self.cursor + 1) % self.delay.len();
        self.counter += 1;
        [delayed[0] * self.gain, delayed[1] * self.gain]
    }
}

/// The same processor is used by live playback and offline rendering.
/// Construct/reconfigure off the audio callback. `reset` clears all history;
/// after seeking, prime this processor with `latency_frames()` input frames and
/// discard that many initial outputs. Flush an equal number at end-of-stream.
/// This compensates delay without truncating a final transient. Resetting at a
/// seek starts envelopes cold; callers wanting continuous history must preroll.
pub struct MasterProcessor {
    state: MasterState,
    eq: Vec<Biquad>,
    dynamic: Vec<DynamicBandDsp>,
    imaging: ImagingDsp,
    limiter: LimiterDsp,
    trim: f64,
    output: f64,
    drive: f64,
    saturation_output: f64,
    clip_threshold: f64,
    clip_output: f64,
    comp_attack: f64,
    comp_release: f64,
    comp_env: f64,
    comp_reduction: f64,
    input_peak: f64,
    trimmed_peak: f64,
    output_peak: f64,
    clip_reduction: f64,
    corr_k: f64,
    corr_lr: f64,
    corr_l2: f64,
    corr_r2: f64,
    fault: bool,
}
impl MasterProcessor {
    pub fn new(s: &MasterState, sr: u32) -> Result<Self> {
        validate_state(s, sr)?;
        Ok(Self {
            state: s.clone(),
            eq: s.eq.bands.iter().map(|b| Biquad::new(b, sr)).collect(),
            dynamic: s
                .dynamic_eq
                .bands
                .iter()
                .map(|b| DynamicBandDsp::new(b, sr))
                .collect(),
            imaging: ImagingDsp::new(&s.imaging, sr),
            limiter: LimiterDsp::new(&s.limiter, sr),
            trim: amp(s.input_trim.gain),
            output: amp(s.output.gain),
            drive: amp(s.saturation.drive),
            saturation_output: amp(s.saturation.output),
            clip_threshold: amp(s.clipper.threshold),
            clip_output: amp(s.clipper.ceiling - s.clipper.threshold),
            comp_attack: coefficient(s.compressor.attack, sr),
            comp_release: coefficient(s.compressor.release, sr),
            comp_env: 0.0,
            comp_reduction: 0.0,
            input_peak: 0.0,
            trimmed_peak: 0.0,
            output_peak: 0.0,
            clip_reduction: 0.0,
            corr_k: coefficient(400.0, sr),
            corr_lr: 0.0,
            corr_l2: 0.0,
            corr_r2: 0.0,
            fault: false,
        })
    }
    pub fn latency_frames(&self) -> usize {
        if self.state.enabled && self.state.limiter.enabled {
            self.limiter.delay.len()
        } else {
            0
        }
    }
    /// Clears history in place. This allocates nothing and is safe for the
    /// transport's audio-thread seek path. Parameter changes still require a
    /// newly constructed processor outside the callback.
    pub fn reset(&mut self) {
        for eq in &mut self.eq {
            eq.reset();
        }
        for band in &mut self.dynamic {
            band.band.z = [[0.0; 2]; 2];
            band.reduction = 0.0;
        }
        self.imaging.low = 0.0;
        self.imaging.high = 0.0;
        self.imaging.mono = [0.0; 2];
        self.limiter.detector.history.fill([0.0; 2]);
        self.limiter.detector.cursor = 0;
        self.limiter.delay.fill([0.0; 2]);
        self.limiter.cursor = 0;
        self.limiter.peaks.clear();
        self.limiter.counter = 0;
        self.limiter.gain = 1.0;
        self.comp_env = 0.0;
        self.comp_reduction = 0.0;
        self.input_peak = 0.0;
        self.trimmed_peak = 0.0;
        self.output_peak = 0.0;
        self.clip_reduction = 0.0;
        self.corr_lr = 0.0;
        self.corr_l2 = 0.0;
        self.corr_r2 = 0.0;
        self.fault = false;
    }

    pub fn process(&mut self, f: [f32; 2]) -> [f32; 2] {
        let y = self.process_f64([f[0] as f64, f[1] as f64]);
        if y.iter().any(|x| !(*x as f32).is_finite()) {
            self.fault = true;
            [0.0; 2]
        } else {
            [y[0] as f32, y[1] as f32]
        }
    }
    pub fn process_f64(&mut self, mut f: [f64; 2]) -> [f64; 2] {
        if f.iter().any(|x| !x.is_finite()) {
            self.fault = true;
            return [0.0; 2];
        }
        self.input_peak = self.input_peak.max(peak(f));
        if self.state.enabled {
            if self.state.input_trim.enabled {
                for x in &mut f {
                    *x *= self.trim;
                }
            }
            self.trimmed_peak = self.trimmed_peak.max(peak(f));
            if self.state.eq.enabled {
                for eq in &mut self.eq {
                    f = eq.process(f);
                }
            }
            if self.state.dynamic_eq.enabled {
                for band in &mut self.dynamic {
                    f = band.process(f);
                }
            }
            if self.state.compressor.enabled {
                let level = peak(f);
                let k = if level > self.comp_env {
                    self.comp_attack
                } else {
                    self.comp_release
                };
                self.comp_env = k * self.comp_env + (1.0 - k) * level;
                let over = db(self.comp_env) - self.state.compressor.threshold;
                let knee = 3.0;
                let slope = 1.0 - 1.0 / self.state.compressor.ratio;
                self.comp_reduction = if over <= -knee {
                    0.0
                } else if over >= knee {
                    slope * over
                } else {
                    slope * (over + knee).powi(2) / (4.0 * knee)
                };
                let g = amp(-self.comp_reduction + self.state.compressor.makeup);
                let gain = 1.0 + self.state.compressor.mix * (g - 1.0);
                for x in &mut f {
                    *x *= gain;
                }
            }
            f = self.imaging.process(f, &self.state.imaging);
            if self.state.saturation.enabled {
                for x in &mut f {
                    let wet = (*x * self.drive).tanh() / self.drive;
                    *x = (*x + (wet - *x) * self.state.saturation.mix) * self.saturation_output;
                }
            }
            if self.state.clipper.enabled {
                let before = peak(f);
                let width = self.state.clipper.softness * self.clip_threshold;
                for x in &mut f {
                    let a = x.abs();
                    let shaped = if width <= 1e-12 {
                        a.min(self.clip_threshold)
                    } else if a <= self.clip_threshold - width {
                        a
                    } else if a >= self.clip_threshold + width {
                        self.clip_threshold
                    } else {
                        a - (a - self.clip_threshold + width).powi(2) / (4.0 * width)
                    };
                    *x = x.signum() * shaped;
                }
                self.clip_reduction = if before > 1e-12 {
                    (db(before) - db(peak(f))).max(0.0)
                } else {
                    0.0
                };
                for x in &mut f {
                    *x *= self.clip_output;
                }
            }
            // This gain MUST precede the limiter; no unbounded trim follows it.
            if self.state.output.enabled {
                for x in &mut f {
                    *x *= self.output;
                }
            }
            if self.state.limiter.enabled {
                f = self.limiter.process(f);
            }
        } else {
            self.trimmed_peak = self.trimmed_peak.max(peak(f));
        }
        if f.iter().any(|x| !x.is_finite()) {
            self.fault = true;
            return [0.0; 2];
        }
        self.output_peak = self.output_peak.max(peak(f));
        let k = self.corr_k;
        self.corr_lr = k * self.corr_lr + (1.0 - k) * f[0] * f[1];
        self.corr_l2 = k * self.corr_l2 + (1.0 - k) * f[0] * f[0];
        self.corr_r2 = k * self.corr_r2 + (1.0 - k) * f[1] * f[1];
        f
    }
    pub fn meters(&self) -> MasterMeters {
        let denominator = (self.corr_l2 * self.corr_r2).sqrt();
        MasterMeters {
            input_peak_dbfs: db(self.input_peak),
            trimmed_peak_dbfs: db(self.trimmed_peak),
            output_peak_dbfs: db(self.output_peak),
            input_headroom_db: -db(self.trimmed_peak),
            output_headroom_db: -db(self.output_peak),
            dynamic_eq_reduction_db: std::array::from_fn(|i| self.dynamic[i].reduction),
            compressor_reduction_db: self.comp_reduction,
            clipper_reduction_db: self.clip_reduction,
            limiter_reduction_db: if self.state.enabled && self.state.limiter.enabled {
                -db(self.limiter.gain)
            } else {
                0.0
            },
            correlation: if denominator > 1e-16 {
                Some((self.corr_lr / denominator).clamp(-1.0, 1.0))
            } else {
                None
            },
            fault: self.fault,
        }
    }
}
