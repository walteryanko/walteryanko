//! Bounded WAV output, 64-tap resampling and verification of the written samples.
//! Quantization and the deterministic dither seed are shared with the legacy writer.
use crate::{
    loudness::{LoudnessAnalyzer, LoudnessMetrics},
    Result,
};
use std::{collections::VecDeque, fs::File, io::BufWriter, path::Path};

pub(crate) fn wav_spec(sr: u32, format: &str, dither: bool) -> Result<hound::WavSpec> {
    let (bits_per_sample, sample_format) = match format {
        "pcm16" => (16, hound::SampleFormat::Int),
        "pcm24" => (24, hound::SampleFormat::Int),
        "float32" => (32, hound::SampleFormat::Float),
        _ => return Err("Formato WAV desconhecido".into()),
    };
    if sample_format == hound::SampleFormat::Float && dither {
        return Err("Dither não se aplica a WAV float32".into());
    }
    Ok(hound::WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample,
        sample_format,
    })
}

pub(crate) struct WavOutput {
    writer: hound::WavWriter<BufWriter<File>>,
    sync_file: File,
    spec: hound::WavSpec,
    dither: bool,
    rng: u32,
}
impl WavOutput {
    pub(crate) fn new(path: &Path, sr: u32, format: &str, dither: bool) -> Result<Self> {
        let spec = wav_spec(sr, format, dither)?;
        let file = File::create(path).map_err(|_| "Falha ao criar WAV")?;
        let sync_file = file.try_clone().map_err(|_| "Falha ao preparar gravação WAV")?;
        let writer = hound::WavWriter::new(BufWriter::new(file), spec)
            .map_err(|_| "Falha ao criar cabeçalho WAV")?;
        Ok(Self {
            writer,
            sync_file,
            spec,
            dither,
            rng: 0x1c0ffee,
        })
    }
    fn random(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f64 / u32::MAX as f64
    }
    pub(crate) fn push(&mut self, frames: &[[f32; 2]]) -> Result<()> {
        for &sample in frames.iter().flatten() {
            if !sample.is_finite() || sample.abs() >= 1.0 {
                return Err(
                    "Clipping ou sample inválido: reduza o output antes de exportar".into(),
                );
            }
            if self.spec.sample_format == hound::SampleFormat::Float {
                self.writer
                    .write_sample(sample)
                    .map_err(|_| "Falha ao gravar float32")?;
            } else {
                let scale = ((1u64 << (self.spec.bits_per_sample - 1)) - 1) as f64;
                let noise = if self.dither {
                    self.random() - self.random()
                } else {
                    0.0
                };
                let value = (sample as f64 * scale + noise)
                    .round()
                    .clamp(-scale - 1.0, scale) as i32;
                if self.spec.bits_per_sample == 16 {
                    self.writer
                        .write_sample(value as i16)
                        .map_err(|_| "Falha ao gravar PCM16")?;
                } else {
                    self.writer
                        .write_sample(value)
                        .map_err(|_| "Falha ao gravar PCM24")?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn finish(self) -> Result<()> {
        // Commit buffered samples and the RIFF header before a caller renames
        // the file. The extra handle is never used in the realtime callback.
        self.writer.finalize().map_err(|_| "Falha ao finalizar WAV")?;
        self.sync_file.sync_all().map_err(|_| "Falha ao sincronizar WAV".into())
    }
}

/// Same global sample positions, Hann/sinc weights, endpoint normalization and
/// accumulation order as audio::resample. Only 64 history frames + an input block
/// are retained. Output blocks never grow beyond 2048 frames.
pub(crate) struct Resampler {
    input_frames: usize,
    seen: usize,
    first: usize,
    history: VecDeque<[f32; 2]>,
    output_frames: usize,
    emitted: usize,
    ratio: f64,
    cutoff: f64,
}
impl Resampler {
    pub(crate) fn new(input_frames: usize, sr: u32, target: u32) -> Result<Self> {
        if sr == 0 || target == 0 {
            return Err("Sample rate inválido".into());
        }
        let ratio = sr as f64 / target as f64;
        Ok(Self {
            input_frames,
            seen: 0,
            first: 0,
            history: VecDeque::with_capacity(4096),
            output_frames: (input_frames as f64 * target as f64 / sr as f64).round() as usize,
            emitted: 0,
            ratio,
            cutoff: (1.0 / ratio).min(1.0) * 0.94,
        })
    }
    pub(crate) fn frames(&self) -> usize {
        self.output_frames
    }
    pub(crate) fn push(
        &mut self,
        frames: &[[f32; 2]],
        consume: &mut impl FnMut(&[[f32; 2]]) -> Result<()>,
    ) -> Result<()> {
        // Bound even callers which supply a larger block.
        for chunk in frames.chunks(2048) {
            self.seen = self
                .seen
                .checked_add(chunk.len())
                .ok_or("Duração inválida")?;
            if self.seen > self.input_frames {
                return Err("Render excedeu a duração esperada".into());
            }
            self.history.extend(chunk);
            self.drain(false, consume)?;
        }
        Ok(())
    }
    pub(crate) fn finish(
        mut self,
        consume: &mut impl FnMut(&[[f32; 2]]) -> Result<()>,
    ) -> Result<()> {
        if self.seen != self.input_frames {
            return Err("Render incompleto; WAV não publicado".into());
        }
        self.drain(true, consume)?;
        if self.emitted != self.output_frames {
            return Err("Resampling incompleto".into());
        }
        Ok(())
    }
    fn drain(
        &mut self,
        final_block: bool,
        consume: &mut impl FnMut(&[[f32; 2]]) -> Result<()>,
    ) -> Result<()> {
        let mut out = [[0f32; 2]; 2048];
        let mut count = 0;
        while self.emitted < self.output_frames {
            let x = self.emitted as f64 * self.ratio;
            let center = x.floor() as i64;
            if !final_block && center + 32 >= self.seen as i64 {
                break;
            }
            let mut sum = [0f64; 2];
            let mut norm = 0.0;
            for k in -31..=32 {
                let j = center + k;
                if j < 0 || j >= self.input_frames as i64 {
                    continue;
                }
                let t = x - j as f64;
                let z = std::f64::consts::PI * t * self.cutoff;
                let sinc = if z.abs() < 1e-10 { 1.0 } else { z.sin() / z };
                let win = 0.5 + 0.5 * (std::f64::consts::PI * t / 32.0).cos();
                let w = sinc * win * self.cutoff;
                let offset = (j as usize)
                    .checked_sub(self.first)
                    .ok_or("Histórico de resampling inválido")?;
                let f = self
                    .history
                    .get(offset)
                    .ok_or("Histórico de resampling incompleto")?;
                sum[0] += w * f[0] as f64;
                sum[1] += w * f[1] as f64;
                norm += w;
            }
            out[count] = [
                (sum[0] / norm.max(1e-10)) as f32,
                (sum[1] / norm.max(1e-10)) as f32,
            ];
            count += 1;
            self.emitted += 1;
            if count == out.len() {
                consume(&out)?;
                count = 0;
            }
        }
        if count > 0 {
            consume(&out[..count])?;
        }
        let retain_from = ((self.emitted as f64 * self.ratio).floor() as i64 - 31).max(0) as usize;
        let discard = retain_from
            .saturating_sub(self.first)
            .min(self.history.len());
        self.history.drain(..discard);
        self.first += discard;
        Ok(())
    }
}

/// Measures the final quantized/dithered WAV, rather than the pre-write floats.
/// No programme-length decode is retained. Header, count and decode errors are fatal.
pub(crate) fn measure_written(
    path: &Path,
    expected_frames: usize,
    spec: hound::WavSpec,
) -> Result<LoudnessMetrics> {
    measure_written_controlled(path, expected_frames, spec, &mut || false, &mut |_| {})
}
pub(crate) fn measure_written_controlled(path: &Path, expected_frames: usize, spec: hound::WavSpec, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize)) -> Result<LoudnessMetrics> {
    let mut reader = hound::WavReader::open(path).map_err(|_| "Falha ao conferir WAV final")?;
    if reader.spec() != spec || reader.len() as u64 != expected_frames as u64 * 2 {
        return Err("Cabeçalho ou duração do WAV diverge do render".into());
    }
    let mut meter = LoudnessAnalyzer::new(spec.sample_rate, 2)?;
    let mut block = [0f32; 4096];
    let mut count = 0;
    let mut total = 0usize;
    let mut push = |sample: Result<f32>| -> Result<()> {
        let value = sample?;
        if !value.is_finite() {
            return Err("Sample inválido no WAV final".into());
        }
        block[count] = value;
        count += 1;
        total += 1;
        if count == block.len() {
            if cancel() { return Err("Exportação cancelada durante verificação; WAV não publicado".into()); }
            progress(total / 2);
            meter.push_interleaved(&block)?;
            count = 0;
        }
        Ok(())
    };
    if spec.sample_format == hound::SampleFormat::Float {
        for s in reader.samples::<f32>() {
            push(s.map_err(|_| "WAV truncado ou corrompido".into()))?;
        }
    } else {
        let scale = (1u64 << (spec.bits_per_sample - 1)) as f64;
        for s in reader.samples::<i32>() {
            push(
                s.map(|x| (x as f64 / scale) as f32)
                    .map_err(|_| "WAV truncado ou corrompido".into()),
            )?;
        }
    }
    if total != expected_frames * 2 {
        return Err("WAV incompleto; arquivo não publicado".into());
    }
    if count > 0 {
        meter.push_interleaved(&block[..count])?;
    }
    meter.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verification_rejects_truncated_or_mismatched_wav() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("output.wav");
        let spec = wav_spec(48000, "pcm24", true).unwrap();
        let mut w = WavOutput::new(&p, 48000, "pcm24", true).unwrap();
        w.push(&vec![[0.1, -0.1]; 10000]).unwrap();
        w.finish().unwrap();
        assert!(measure_written(&p, 9999, spec).is_err());
        assert!(measure_written(&p, 10000, wav_spec(44100, "pcm24", true).unwrap()).is_err());
        let data = std::fs::read(&p).unwrap();
        std::fs::write(&p, &data[..data.len() - 7]).unwrap();
        assert!(measure_written(&p, 10000, spec).is_err());
    }
    #[test]
    fn sinc_history_stays_bounded_and_incomplete_input_is_rejected() {
        let mut s = Resampler::new(480000, 48000, 44100).unwrap();
        let mut count = 0;
        for _ in 0..200 {
            s.push(&[[0.1, -0.1]; 2048], &mut |out| {
                count += out.len();
                Ok(())
            })
            .unwrap();
            assert!(s.history.len() <= 65);
            assert!(s.history.capacity() <= 4096);
        }
        assert!(count > 0);
        assert!(s.finish(&mut |_| Ok(())).is_err());
    }
}
