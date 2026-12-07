use crate::{Metrics, Result};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path, sync::Arc};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
    io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};
pub const IMPORT_EXTENSIONS: &[&str] = &["wav", "wave", "flac", "mp3", "aif", "aiff", "ogg", "oga", "caf", "m4a"];

#[derive(Clone)]
pub struct Audio {
    /// Disk-backed PCM cursor. Clones share the file, never the mutable read window.
    pub disk: Option<crate::pcm_cache::DiskSource>,
    pub samples: Arc<Vec<f32>>,
    pub channels: usize,
    pub sr: u32,
}
impl Audio {
    /// Consume rendered stereo frames without allocating a second PCM buffer.
    pub fn from_stereo(frames: Vec<[f32; 2]>, sr: u32) -> Self {
        Self { disk: None, samples: Arc::new(frames.into_flattened()), channels: 2, sr }
    }
    pub fn frames(&self) -> usize {
        self.disk.as_ref().map(|d| d.frames()).unwrap_or(self.samples.len() / self.channels)
    }
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sr as f64
    }
    #[inline]
    pub fn frame(&self, i: usize) -> [f64; 2] {
        if let Some(disk) = &self.disk { return disk.frame(i); }
        let n = i * self.channels;
        if n >= self.samples.len() {
            return [0.0; 2];
        }
        let l = self.samples[n] as f64;
        [
            l,
            if self.channels == 1 {
                l
            } else {
                self.samples[n + 1] as f64
            },
        ]
    }
    pub fn pcm_bytes(&self) -> usize { self.frames().saturating_mul(self.channels).saturating_mul(4) }
    pub fn check(&self) -> Result<()> { self.disk.as_ref().map(|d| d.check()).unwrap_or(Ok(())) }
    pub fn bytes(&self) -> usize {
        self.samples.capacity() * std::mem::size_of::<f32>() + self.disk.as_ref().map(|d| d.resident_budget()).unwrap_or(0)
    }
}
pub fn hash(path: &Path) -> Result<String> {
    let mut f = File::open(path).map_err(|_| "Arquivo desaparecido ou sem permissão")?;
    let mut h = Sha256::new();
    let mut b = [0u8; 65536];
    loop {
        let n = f.read(&mut b).map_err(|_| "Falha ao ler arquivo")?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
pub fn decode(path: &Path, max_bytes: usize) -> Result<Audio> {
    let mut out = Vec::new();
    let (sr, channels, _) = decode_chunks(path, max_bytes, &mut |_, _, chunk| {
        let needed = out.len() + chunk.len();
        if needed > out.capacity() {
            let target = needed.saturating_add(1024 * 1024).min(max_bytes / 4);
            out.try_reserve_exact(target - out.len()).map_err(|_| "Memória insuficiente para carregar o áudio")?;
        }
        out.extend_from_slice(chunk);
        Ok(())
    })?;
    // Legacy API returns a compact resident allocation; projects use pcm_cache.
    out.shrink_to_fit();
    Ok(Audio { disk: None, samples: Arc::new(out), channels, sr })
}
pub fn decode_chunks(path: &Path, max_bytes: usize, consume: &mut impl FnMut(u32, usize, &[f32]) -> Result<()>) -> Result<(u32, usize, usize)> {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !IMPORT_EXTENSIONS.contains(&ext.as_str()) {
        return Err("Formato de áudio não suportado.".into());
    }
    let file = File::open(path).map_err(|_| "Não foi possível abrir o arquivo de áudio")?;
    if file.metadata().map_err(|_| "Arquivo indisponível")?.len() == 0 {
        return Err("Arquivo vazio".into());
    }
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions {
                // Respect encoder delay/padding metadata so MP3 stems start at their
                // intended sample zero. The decoder performs the packet trimming.
                enable_gapless: true,
                ..FormatOptions::default()
            },
            &MetadataOptions::default(),
        )
        .map_err(|_| "Áudio corrompido ou codec não suportado")?
        .format;
    let track = format
        .default_track()
        .ok_or("Não encontrei áudio no arquivo")?;
    if track.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_AAC {
        return Err("M4A com AAC ainda não preserva o alinhamento. Use ALAC ou WAV.".into());
    }
    let tid = track.id;
    let sr = track
        .codec_params
        .sample_rate
        .ok_or("Sample rate ausente")?;
    let mut channels = track.codec_params.channels.map(|layout| layout.count());
    if !(8000..=192000).contains(&sr) || channels.is_some_and(|n| !(1..=2).contains(&n)) {
        return Err("Use áudio mono/estéreo entre 8 e 192 kHz".into());
    }
    let frames_hint = track.codec_params.n_frames;
    // For seekable Ogg/Vorbis the final granule is the musical length. A single
    // page can decode a padded tail even with gapless mode enabled.
    let vorbis_frames = frames_hint.filter(|_| track.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_VORBIS);
    if let Some(n) = frames_hint {
        if n as u128 * channels.unwrap_or(1) as u128 * 4 > max_bytes as u128 {
            return Err(format!("Áudio excede o orçamento de memória desta operação ({} MiB PCM). Use arquivos menores ou sample rate menor.", max_bytes / (1024 * 1024)));
        }
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "Codec não suportado")?;
    let mut count = 0usize;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err("Arquivo truncado ou corrompido".into()),
        };
        if packet.track_id() != tid {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|_| {
            format!(
                "Não foi possível decodificar um quadro em {:.3} s. Pode haver dados inválidos ou incompatibilidade do decoder. Tente uma cópia WAV ou FLAC; o original permanece intacto.",
                packet.ts() as f64 / sr as f64
            )
        })?;
        // M4A can provide the channel layout only in the decoded stream.
        let ch = decoded.spec().channels.count();
        if !(1..=2).contains(&ch) || decoded.spec().rate != sr || *channels.get_or_insert(ch) != ch {
            return Err("Taxa ou canais mudaram dentro do arquivo".into());
        }
        let mut sb = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        sb.copy_interleaved_ref(decoded);
        let mut samples = sb.samples();
        if let Some(total) = vorbis_frames {
            let remaining = total.saturating_sub((count / ch) as u64);
            let available = usize::try_from(remaining).unwrap_or(usize::MAX).saturating_mul(ch);
            samples = &samples[..samples.len().min(available)];
        }
        let required = count.checked_add(samples.len()).ok_or("Tamanho de áudio inválido")?;
        if required > max_bytes / 4 { return Err("Áudio excede o orçamento de memória/PCM desta operação".into()); }
        if decoded_channels_changed(ch, samples.len()) { return Err("Canais inconsistentes".into()); }
        for &s in samples {
            if !s.is_finite() || s.abs() > 8.0 {
                return Err("Áudio contém amostras inválidas ou nível anormal".into());
            }

        }
        if !samples.is_empty() { consume(sr, ch, samples)?; }
        count = required;
    }
    if count == 0 {
        return Err("Stem sem amostras de áudio".into());
    }
    let ch = channels.ok_or("Canais ausentes")?;
    if vorbis_frames.is_some_and(|frames| frames != (count / ch) as u64) {
        return Err("Duração Vorbis incompatível com as amostras decodificadas".into());
    }
    Ok((sr, ch, count / ch))
}
fn decoded_channels_changed(ch: usize, len: usize) -> bool { len % ch != 0 }
/// Includes both raw and destination buffers while resampling. Same-rate audio
/// shares its Arc, so no second source allocation is required.
pub fn resample_with_budget(audio: &Audio, target: u32, available: usize) -> Result<Audio> {
    let needed = (audio.frames() as f64 * target as f64 / audio.sr as f64).round() as usize;
    let bytes = needed.saturating_mul(audio.channels).saturating_mul(4);
    let peak = if audio.sr == target { audio.bytes() } else { audio.bytes().saturating_add(bytes) };
    if peak > available { return Err("Sem margem de memória para áudio e resampling; use o sample rate do projeto".into()); }
    Ok(resample(audio, target))
}
/// 64-tap Hann-windowed sinc, anti-alias filtering on downsampling. Deterministic.
pub fn resample(audio: &Audio, target: u32) -> Audio {
    if audio.sr == target {
        return audio.clone();
    }
    let n = (audio.frames() as f64 * target as f64 / audio.sr as f64).round() as usize;
    let mut out = vec![0.0; n * audio.channels];
    let ratio = audio.sr as f64 / target as f64;
    let cutoff = (1.0 / ratio).min(1.0) * 0.94;
    for i in 0..n {
        let x = i as f64 * ratio;
        let center = x.floor() as i64;
        let mut sum = [0.0; 2];
        let mut norm = 0.0;
        for k in -31..=32 {
            let j = center + k;
            if j < 0 || j >= audio.frames() as i64 {
                continue;
            }
            let t = x - j as f64;
            let z = std::f64::consts::PI * t * cutoff;
            let sinc = if z.abs() < 1e-10 { 1.0 } else { z.sin() / z };
            let win = 0.5 + 0.5 * (std::f64::consts::PI * t / 32.0).cos();
            let w = sinc * win * cutoff;
            let f = audio.frame(j as usize);
            sum[0] += w * f[0];
            sum[1] += w * f[1];
            norm += w;
        }
        for c in 0..audio.channels {
            out[i * audio.channels + c] = (sum[c] / norm.max(1e-10)) as f32;
        }
    }
    Audio { disk: None, samples: Arc::new(out),
        channels: audio.channels,
        sr: target,
    }
}
pub fn write_wav24(path: &Path, samples: &[[f32; 2]], sr: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(|_| "Não foi possível criar o WAV")?;
    let mut rng = 0x1c0ffeeu32;
    let mut random = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as f64 / u32::MAX as f64
    };
    for frame in samples {
        for &s in frame {
            if !s.is_finite() || s.abs() > 1.0 {
                return Err("Clipping na exportação. Reduza o master e tente novamente.".into());
            }
            let dither = random() - random();
            let v = (s as f64 * 8388607.0 + dither)
                .round()
                .clamp(-8388608.0, 8388607.0) as i32;
            w.write_sample(v).map_err(|_| "Falha ao escrever o WAV")?;
        }
    }
    w.finalize()
        .map_err(|_| "Não foi possível finalizar o WAV".into())
}
pub fn waveform(a: &Audio) -> Vec<[f32; 2]> {
    let bins = 1200usize.min(a.frames());
    let mut result = Vec::with_capacity(bins);
    for b in 0..bins {
        let start = b * a.frames() / bins;
        let end = ((b + 1) * a.frames() / bins).max(start + 1);
        let mut v = [1.0f32, -1.0f32];
        for i in start..end {
            let f = a.frame(i);
            v[0] = v[0].min(f[0] as f32).min(f[1] as f32);
            v[1] = v[1].max(f[0] as f32).max(f[1] as f32);
        }
        result.push(v);
    }
    result
}
pub fn role(name: &str, m: &Metrics) -> String {
    let name = name.to_lowercase();
    let groups = &[
        (
            "backing_vocal",
            vec!["backing", "bgv", "backs", "back vocal", "coro", "harmony"],
        ),
        ("kick", vec!["kick", "bumbo", "bd "]),
        ("snare", vec!["snare", "caixa"]),
        ("bass", vec!["bass", "baixo"]),
        ("drums", vec!["drum", "bateria"]),
        (
            "percussion",
            vec!["perc", "hihat", "hi hat", "shaker", "tamb"],
        ),
        (
            "lead_vocal",
            vec!["vocal", "voice", "voz", "lead vox", "vox", "voces"],
        ),
        ("guitar", vec!["guitar", "guitarra", "violao", "violão"]),
        ("keys", vec!["piano", "keys", "teclado", "organ"]),
        ("synth", vec!["synth", "pad", "sintet"]),
        ("fx", vec!["fx", "riser", "effect"]),
    ];
    for (role, keys) in groups {
        if keys.iter().any(|k| name.contains(k)) {
            return role.to_string();
        }
    }
    if m.low_energy_ratio > 0.8 && m.spectral_centroid < 220.0 {
        return "bass".into();
    }
    "other".into()
}
