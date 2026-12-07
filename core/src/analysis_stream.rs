//! Full-program temporal statistics and the same 600 distributed FFT windows as
//! beta.3. PCM history is a 2048-frame ring, independent of programme duration.
use super::BAND_EDGES;
use crate::{db, Metrics};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;
const SIZE: usize = 2048;
pub struct StreamAnalysis {
    sr: u32,
    channels: usize,
    expected: usize,
    frames: usize,
    peak: f64,
    sum: f64,
    ll: f64,
    rr: f64,
    lr: f64,
    mid: f64,
    side: f64,
    windows: Vec<f64>,
    win: f64,
    hop: usize,
    ring: Vec<[f64; 2]>,
    fft: Arc<dyn Fft<f64>>,
    buffer: Vec<Complex<f64>>,
    scratch: Vec<Complex<f64>>,
    hann: Vec<f64>,
    fft_count: usize,
    next_fft: usize,
    bands: [f64; 8],
    mean_power: Vec<f64>,
    centroid_num: f64,
    total: f64,
}
impl StreamAnalysis {
    pub fn new(sr: u32, channels: usize, frames: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(SIZE);
        let scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        Self {
            sr,
            channels,
            expected: frames,
            frames: 0,
            peak: 0.,
            sum: 0.,
            ll: 0.,
            rr: 0.,
            lr: 0.,
            mid: 0.,
            side: 0.,
            windows: Vec::new(),
            win: 0.,
            hop: ((sr / 10) as usize).max(1),
            ring: vec![[0.; 2]; SIZE],
            fft,
            buffer: vec![Complex::default(); SIZE],
            scratch,
            hann: (0..SIZE)
                .map(|k| 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / (SIZE - 1) as f64).cos())
                .collect(),
            fft_count: 600.min((frames / SIZE).max(1)),
            next_fft: 0,
            bands: [0.; 8],
            mean_power: vec![0.; SIZE / 2],
            centroid_num: 0.,
            total: 0.,
        }
    }
    fn offset(&self) -> usize {
        if self.fft_count > 1 {
            self.next_fft * self.expected.saturating_sub(SIZE) / (self.fft_count - 1)
        } else {
            0
        }
    }
    pub fn push_frame(&mut self, frame: [f64; 2]) {
        let [l, r] = frame;
        self.peak = self.peak.max(l.abs()).max(r.abs());
        let e = (l * l + r * r) * 0.5;
        self.sum += e;
        self.win += e;
        self.ll += l * l;
        self.rr += r * r;
        self.lr += l * r;
        self.mid += ((l + r) * 0.5).powi(2);
        self.side += ((l - r) * 0.5).powi(2);
        self.ring[self.frames % SIZE] = frame;
        self.frames += 1;
        if self.frames % self.hop == 0 {
            self.windows.push((self.win / self.hop as f64).sqrt());
            self.win = 0.;
        }
        if self.next_fft < self.fft_count && self.frames == self.offset() + SIZE {
            self.capture_fft();
        }
    }
    fn capture_fft(&mut self) {
        let offset = self.offset();
        for channel in 0..self.channels {
            for k in 0..SIZE {
                // Last short window is zero padded without affecting time statistics.
                let sample = if offset + k < self.frames {
                    self.ring[(offset + k) % SIZE][channel]
                } else {
                    0.
                };
                self.buffer[k] = Complex::new(sample * self.hann[k], 0.);
            }
            self.fft
                .process_with_scratch(&mut self.buffer, &mut self.scratch);
            for k in 1..SIZE / 2 {
                let hz = k as f64 * self.sr as f64 / SIZE as f64;
                let e = self.buffer[k].norm_sqr();
                self.mean_power[k] += e;
                self.total += e;
                self.centroid_num += hz * e;
                for b in 0..8 {
                    if hz >= BAND_EDGES[b] && hz < BAND_EDGES[b + 1] {
                        self.bands[b] += e;
                        break;
                    }
                }
            }
        }
        self.next_fft += 1;
    }
    pub fn finish(mut self) -> Metrics {
        if self.next_fft < self.fft_count {
            self.capture_fft();
        }
        let rms = (self.sum / self.frames.max(1) as f64).sqrt();
        let mut active: Vec<_> = self
            .windows
            .iter()
            .copied()
            .filter(|x| *x > rms * 0.1 && *x > 0.00001)
            .collect();
        let active_rms = if active.is_empty() {
            rms
        } else {
            (active.iter().map(|x| x * x).sum::<f64>() / active.len() as f64).sqrt()
        };
        let duration = self.frames as f64 / self.sr as f64;
        let transients = self
            .windows
            .windows(2)
            .filter(|w| w[1] > w[0] * 1.7 && w[1] > rms * 0.3)
            .count() as f64
            / duration.max(0.001);
        active.sort_by(f64::total_cmp);
        let dynamic = if active.len() > 2 {
            db(active[active.len() * 95 / 100]) - db(active[active.len() * 10 / 100])
        } else {
            0.
        };
        for b in &mut self.bands {
            *b /= self.total.max(1e-20);
        }
        let flatness = if self.total > 1e-18 {
            let bins = &self.mean_power[1..];
            let arithmetic = bins.iter().sum::<f64>() / bins.len() as f64;
            let geometric =
                (bins.iter().map(|v| v.max(1e-30).ln()).sum::<f64>() / bins.len() as f64).exp();
            (geometric / arithmetic.max(1e-30)).clamp(0., 1.)
        } else {
            0.
        };
        Metrics {
            peak_dbfs: db(self.peak),
            rms_dbfs: db(rms),
            active_rms_dbfs: db(active_rms),
            approx_loudness: db(rms) - 0.691,
            crest_factor: db(self.peak) - db(rms),
            dynamic_range: dynamic,
            spectral_centroid: self.centroid_num / self.total.max(1e-20),
            spectral_flatness: flatness,
            low_energy_ratio: self.bands[0] + self.bands[1],
            bands: self.bands,
            stereo_width: (self.side / (self.mid + self.side).max(1e-20)).sqrt(),
            correlation: if self.ll * self.rr > 1e-20 {
                self.lr / (self.ll * self.rr).sqrt()
            } else {
                1.
            },
            transient_activity: transients,
            sibilance_proxy: self.bands[6],
        }
    }
}
