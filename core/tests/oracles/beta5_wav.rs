//! Frozen beta.5 quantization/dither oracle; never calls the production writer.
use std::path::Path;
type Result<T> = std::result::Result<T, String>;
pub fn write_wav(
    path: &Path,
    frames: &[[f32; 2]],
    sr: u32,
    format: &str,
    dither: bool,
) -> Result<()> {
    let (bits, sample_format) = match format {
        "pcm16" => (16, hound::SampleFormat::Int),
        "pcm24" => (24, hound::SampleFormat::Int),
        "float32" => (32, hound::SampleFormat::Float),
        _ => return Err("Formato WAV desconhecido".into()),
    };
    if sample_format == hound::SampleFormat::Float && dither {
        return Err("Dither não se aplica a WAV float32".into());
    }
    if frames
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() >= 1.0)
    {
        return Err("Clipping ou sample inválido: reduza o output antes de exportar".into());
    }
    let mut writer = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: bits,
            sample_format,
        },
    )
    .map_err(|_| "Falha ao criar WAV")?;
    let mut rng = 0x1c0ffeeu32;
    let mut random = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as f64 / u32::MAX as f64
    };
    for x in frames.iter().flatten() {
        if sample_format == hound::SampleFormat::Float {
            writer
                .write_sample(*x)
                .map_err(|_| "Falha ao gravar float32")?;
        } else {
            let scale = ((1u64 << (bits - 1)) - 1) as f64;
            let noise = if dither { random() - random() } else { 0.0 };
            let value = (*x as f64 * scale + noise)
                .round()
                .clamp(-scale - 1.0, scale) as i32;
            if bits == 16 {
                writer
                    .write_sample(value as i16)
                    .map_err(|_| "Falha ao gravar PCM16")?;
            } else {
                writer
                    .write_sample(value)
                    .map_err(|_| "Falha ao gravar PCM24")?;
            }
        }
    }
    writer
        .finalize()
        .map_err(|_| "Falha ao finalizar WAV".into())
}
