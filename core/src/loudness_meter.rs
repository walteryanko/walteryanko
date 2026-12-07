//! Shared offline/background BS.1770 / EBU loudness measurement.
//!
//! `ebur128` 0.1.10 provides K-weighting, gated integration, LRA and a
//! polyphase FIR true-peak scanner. This wrapper never calls RMS "LUFS".
//! No allocation/time guarantees are made for an audio callback: use a worker.
use ebur128::{EbuR128, Mode};
use serde::{Deserialize, Serialize};

pub type MeterResult<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoudnessMetrics {
    pub sample_rate: u32,
    pub channels: usize,
    pub frames: u64,
    pub duration_seconds: f64,
    pub integrated_lufs: Option<f64>,
    pub momentary_lufs: Option<f64>,
    pub short_term_lufs: Option<f64>,
    pub max_momentary_lufs: Option<f64>,
    pub max_short_term_lufs: Option<f64>,
    pub lra_lu: Option<f64>,
    /// EBU Tech 3341 requires LRA to be marked provisional during the first 60s.
    pub lra_is_stable: bool,
    pub sample_peak_dbfs: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
    pub rms_dbfs: Option<f64>,
    pub crest_factor_db: Option<f64>,
    pub correlation: Option<f64>,
    /// sqrt(side energy / (mid + side energy)); not a perceptual width percentage.
    pub stereo_width_ratio: Option<f64>,
    /// Floating-point samples strictly outside [-1, 1]; not a claim about earlier clipping.
    pub clipped_samples: u64,
    pub true_peak_oversample_factor: u32,
    pub measurement_method: String,
}

pub struct LoudnessAnalyzer {
    meter: EbuR128,
    sample_rate: u32,
    channels: usize,
    frames: u64,
    hop_frames: usize,
    until_hop: usize,
    max_momentary: Option<f64>,
    max_shortterm: Option<f64>,
    energy: f64,
    ll: f64,
    rr: f64,
    lr: f64,
    mid: f64,
    side: f64,
    peak: f64,
    clipped: u64,
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}
fn db(value: f64) -> Option<f64> {
    if value > 0.0 {
        finite(20.0 * value.log10())
    } else {
        None
    }
}
fn maximum(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), _) => Some(a),
        (_, b) => b,
    }
}

impl LoudnessAnalyzer {
    pub fn new(sample_rate: u32, channels: usize) -> MeterResult<Self> {
        if !(8_000..=192_000).contains(&sample_rate) || !(1..=2).contains(&channels) {
            return Err("Loudness requer áudio mono/estéreo entre 8 e 192 kHz.".into());
        }
        let meter = EbuR128::new(
            channels as u32,
            sample_rate,
            Mode::I | Mode::LRA | Mode::TRUE_PEAK,
        )
        .map_err(|_| "Não foi possível iniciar o medidor de loudness.")?;
        // Match the meter's 100ms block rounding; independent of caller chunk sizes.
        let hop_frames = (sample_rate as usize + 5) / 10;
        Ok(Self {
            meter,
            sample_rate,
            channels,
            frames: 0,
            hop_frames,
            until_hop: hop_frames,
            max_momentary: None,
            max_shortterm: None,
            energy: 0.0,
            ll: 0.0,
            rr: 0.0,
            lr: 0.0,
            mid: 0.0,
            side: 0.0,
            peak: 0.0,
            clipped: 0,
        })
    }

    /// Accepts complete interleaved frames. A malformed chunk is rejected before mutation.
    pub fn push_interleaved(&mut self, samples: &[f32]) -> MeterResult<()> {
        if samples.len() % self.channels != 0
            || samples.iter().any(|s| !s.is_finite() || s.abs() > 1.0e6)
        {
            return Err("Bloco de áudio inválido: canais incompletos, valores não finitos ou amplitude fora do domínio do medidor.".into());
        }
        let incoming = (samples.len() / self.channels) as u64;
        self.frames
            .checked_add(incoming)
            .ok_or("Áudio longo demais para análise.")?;
        let mut offset = 0;
        while offset < samples.len() {
            let count = self.until_hop.min((samples.len() - offset) / self.channels);
            let chunk = &samples[offset..offset + count * self.channels];
            self.meter
                .add_frames_f32(chunk)
                .map_err(|_| "Falha na análise de loudness.")?;
            for frame in chunk.chunks_exact(self.channels) {
                let l = frame[0] as f64;
                let r = if self.channels == 2 {
                    frame[1] as f64
                } else {
                    l
                };
                for &s in frame {
                    self.energy += (s as f64).powi(2);
                    self.peak = self.peak.max((s as f64).abs());
                    self.clipped += u64::from(s.abs() > 1.0);
                }
                self.ll += l * l;
                self.rr += r * r;
                self.lr += l * r;
                self.mid += ((l + r) * 0.5).powi(2);
                self.side += ((l - r) * 0.5).powi(2);
            }
            self.frames += count as u64;
            self.until_hop -= count;
            offset += count * self.channels;
            if self.until_hop == 0 {
                self.max_momentary = maximum(self.max_momentary, self.momentary());
                self.max_shortterm = maximum(self.max_shortterm, self.shortterm());
                self.until_hop = self.hop_frames;
            }
        }
        Ok(())
    }

    fn momentary(&self) -> Option<f64> {
        if self.frames < (self.hop_frames * 4) as u64 {
            return None;
        }
        self.meter.loudness_momentary().ok().and_then(finite)
    }
    fn shortterm(&self) -> Option<f64> {
        if self.frames < (self.hop_frames * 30) as u64 {
            return None;
        }
        self.meter.loudness_shortterm().ok().and_then(finite)
    }
    fn true_peak(&self) -> Option<f64> {
        let peak = (0..self.channels)
            .filter_map(|c| self.meter.true_peak(c as u32).ok())
            .fold(self.peak, f64::max);
        db(peak)
    }

    /// Snapshot of the measured programme. Maxima are sampled on a fixed 100ms grid.
    /// Silence and incomplete integration windows are represented as JSON null.
    pub fn snapshot(&self) -> LoudnessMetrics {
        let integrated = if self.frames >= (self.hop_frames * 4) as u64 {
            self.meter.loudness_global().ok().and_then(finite)
        } else {
            None
        };
        let duration = self.frames as f64 / self.sample_rate as f64;
        let lra = if self.frames >= (self.hop_frames * 30) as u64 && integrated.is_some() {
            self.meter.loudness_range().ok().and_then(finite)
        } else {
            None
        };
        let rms = if self.frames > 0 {
            (self.energy / (self.frames as f64 * self.channels as f64)).sqrt()
        } else {
            0.0
        };
        let peak_db = db(self.peak);
        let rms_db = db(rms);
        let momentary = self.momentary();
        let shortterm = self.shortterm();
        LoudnessMetrics {
            sample_rate: self.sample_rate, channels: self.channels, frames: self.frames,
            duration_seconds: duration, integrated_lufs: integrated, momentary_lufs: momentary,
            short_term_lufs: shortterm, max_momentary_lufs: maximum(self.max_momentary, momentary),
            max_short_term_lufs: maximum(self.max_shortterm, shortterm), lra_lu: lra,
            lra_is_stable: duration >= 60.0 && lra.is_some(), sample_peak_dbfs: peak_db,
            true_peak_dbtp: self.true_peak(), rms_dbfs: rms_db,
            crest_factor_db: peak_db.zip(rms_db).map(|(p, r)| p - r),
            correlation: if self.ll > 0.0 && self.rr > 0.0 { finite((self.lr / (self.ll * self.rr).sqrt()).clamp(-1.0, 1.0)) } else { None },
            stereo_width_ratio: if self.mid + self.side > 0.0 { finite((self.side / (self.mid + self.side)).sqrt()) } else { None },
            clipped_samples: self.clipped,
            true_peak_oversample_factor: if self.sample_rate < 96_000 { 4 } else if self.sample_rate < 192_000 { 2 } else { 1 },
            measurement_method: "BS.1770 K-weighting + gating; EBU Tech 3341/3342; ebur128 0.1.10 polyphase FIR true peak; not independently certified".into(),
        }
    }

    /// Flush FIR history for end-of-file peaks without extending programme duration
    /// or altering integrated/momentary/short-term/LRA measurements. Consumes the meter.
    pub fn finish(mut self) -> MeterResult<LoudnessMetrics> {
        let mut metrics = self.snapshot();
        // ebur128 0.1.10 uses at most 24 input taps/phase (2x at 96k/176.4k).
        // 64 zero frames flush that history. Read ONLY the TP result afterward.
        let zeros = [0.0f32; 128];
        self.meter
            .add_frames_f32(&zeros[..64 * self.channels])
            .map_err(|_| "Falha ao finalizar a medição de true peak.")?;
        metrics.true_peak_dbtp = self.true_peak();
        Ok(metrics)
    }
}

pub fn analyze_interleaved(
    samples: &[f32],
    channels: usize,
    sample_rate: u32,
) -> MeterResult<LoudnessMetrics> {
    let mut meter = LoudnessAnalyzer::new(sample_rate, channels)?;
    meter.push_interleaved(samples)?;
    meter.finish()
}
