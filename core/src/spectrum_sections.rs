//! Existing section candidates with bounded PCM: two seconds, regardless of song length.
//! Feature summaries (one per two seconds) are retained; original detection rules are shared.
use super::{sections_from_features, EstimatedSection, SectionFeature};
use crate::{analysis, db};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;
const SIZE: usize = 2048;
pub struct SectionAnalyzer {
    sr: u32,
    channels: usize,
    frames: usize,
    pcm: Vec<[f32; 2]>,
    features: Vec<SectionFeature>,
    fft: Arc<dyn Fft<f64>>,
    fft_buffer: Vec<Complex<f64>>,
    scratch: Vec<Complex<f64>>,
    hann: Vec<f64>,
}
impl SectionAnalyzer {
    pub fn new(sr: u32, channels: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(SIZE);
        let scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        Self {
            sr,
            channels,
            frames: 0,
            pcm: Vec::with_capacity(sr as usize * 2),
            features: vec![],
            fft,
            fft_buffer: vec![Complex::default(); SIZE],
            scratch,
            hann: (0..SIZE)
                .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (SIZE - 1) as f64).cos())
                .collect(),
        }
    }
    pub fn push_frame(&mut self, frame: [f32; 2]) {
        self.pcm.push(frame);
        self.frames += 1;
        if self.pcm.len() == self.sr as usize * 2 {
            self.finish_block();
        }
    }
    fn finish_block(&mut self) {
        let (mut energy, mut mid, mut side) = (0., 0., 0.);
        for frame in &self.pcm {
            let [l, r] = frame.map(f64::from);
            energy += (l * l + r * r) * 0.5;
            mid += ((l + r) * 0.5).powi(2);
            side += ((l - r) * 0.5).powi(2);
        }
        let mut bands = [0.; 8];
        let mut total = 0.;
        for offset in [self.pcm.len() / 4, self.pcm.len() * 3 / 4] {
            for channel in 0..self.channels {
                for i in 0..SIZE {
                    let sample = self
                        .pcm
                        .get(offset + i)
                        .map(|f| f[channel] as f64)
                        .unwrap_or(0.);
                    self.fft_buffer[i] = Complex::new(sample * self.hann[i], 0.);
                }
                self.fft
                    .process_with_scratch(&mut self.fft_buffer, &mut self.scratch);
                for (i, bin) in self.fft_buffer.iter().enumerate().take(SIZE / 2).skip(1) {
                    let hz = i as f64 * self.sr as f64 / SIZE as f64;
                    let e = bin.norm_sqr();
                    total += e;
                    for j in 0..8 {
                        if hz >= analysis::BAND_EDGES[j] && hz < analysis::BAND_EDGES[j + 1] {
                            bands[j] += e;
                            break;
                        }
                    }
                }
            }
        }
        for b in &mut bands {
            *b /= total.max(1e-24);
        }
        self.features.push(SectionFeature {
            level: db((energy / self.pcm.len().max(1) as f64).sqrt()),
            bands,
            width: (side / (mid + side).max(1e-24)).sqrt(),
        });
        self.pcm.clear();
    }
    pub fn finish(mut self) -> Vec<EstimatedSection> {
        let duration = self.frames as f64 / self.sr as f64;
        if duration < 20. {
            return vec![];
        }
        if !self.pcm.is_empty() {
            self.finish_block();
        }
        sections_from_features(self.features, duration)
    }
}
