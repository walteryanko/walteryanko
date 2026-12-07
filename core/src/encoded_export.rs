//! Audio-only offline codecs. Render remains in the existing bounded DSP path.
//! Every output is decoded fully before publication; FLAC must match PCM24 exactly.
use crate::{audio, id, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub format: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub input_frames: u32,
    pub decoded_frames: u64,
    pub lossless_pcm_match: bool,
    pub lossy: bool,
    pub bitrate_kbps: Option<u32>,
    pub file_sha256: String,
    pub decoded_metrics: crate::loudness::LoudnessMetrics,
}

fn measure_pcm(
    path: &Path,
    frames: u64,
    sr: u32,
    cancel: &mut impl FnMut() -> bool,
) -> Result<crate::loudness::LoudnessMetrics> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut meter = crate::loudness::LoudnessAnalyzer::new(sr, 2)?;
    let mut bytes = [0u8; 12288];
    let mut samples = [0f32; 4096];
    let mut done = 0;
    while done < frames {
        if cancel() {
            return Err("Exportação cancelada; arquivo não publicado".into());
        }
        let n = (frames - done).min(2048) as usize;
        file.read_exact(&mut bytes[..n * 6])
            .map_err(|_| "PCM de verificação incompleto")?;
        for (i, b) in bytes[..n * 6].chunks_exact(3).enumerate() {
            samples[i] =
                i32::from_le_bytes([b[0], b[1], b[2], if b[2] & 0x80 != 0 { 255 } else { 0 }])
                    as f32
                    / 8388608.0;
        }
        meter.push_interleaved(&samples[..n * 2])?;
        done += n as u64;
    }
    meter.finish()
}

fn command(path: &Path) -> Command {
    let mut c = Command::new(path);
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}

fn run(mut c: Command, cancel: &mut impl FnMut() -> bool, deadline: Duration) -> Result<()> {
    if cancel() {
        return Err("Exportação cancelada; arquivo não publicado".into());
    }
    let mut child = c
        .spawn()
        .map_err(|e| format!("Codec local indisponível: {e}"))?;
    let began = Instant::now();
    loop {
        if cancel() || began.elapsed() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Exportação cancelada ou tempo limite; arquivo não publicado".into());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("Codec recusou o áudio; arquivo não publicado".into()),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    }
}

pub fn encode_wav(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    format: &str,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Receipt> {
    if !["flac", "mp3"].contains(&format) {
        return Err("Escolha FLAC ou MP3".into());
    }
    if output.exists() || input == output {
        return Err("O destino já existe; original preservado".into());
    }
    let mut reader = hound::WavReader::open(input).map_err(|_| "WAV de render ausente")?;
    let spec = reader.spec();
    if spec.channels != 2
        || spec.bits_per_sample != 24
        || spec.sample_format != hound::SampleFormat::Int
        || ![44100, 48000].contains(&spec.sample_rate)
        || reader.duration() == 0
    {
        return Err("Codec exige o render WAV PCM24 estéreo em 44.1/48 kHz".into());
    }
    let frames = reader.duration();
    let mut pcm = Sha256::new();
    for (i, sample) in reader.samples::<i32>().enumerate() {
        if i % 32768 == 0 && cancel() {
            return Err("Exportação cancelada; original preservado".into());
        }
        let sample = sample.map_err(|_| "WAV de render incompleto")?;
        pcm.update(&sample.to_le_bytes()[..3]);
    }
    let pcm_hash = format!("{:x}", pcm.finalize());
    drop(reader);
    // Short staging names keep deep Windows project paths manageable. Use
    // canonical absolute paths (including Windows' extended-length prefix).
    let input_full = input.canonicalize().map_err(|e| e.to_string())?;
    let parent = output
        .parent()
        .ok_or("Pasta de exportação ausente")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let temp = parent.join(format!("encode-{}.{format}", id()));
    let decoded = parent.join(format!("verify-{}.pcm", id()));
    let deadline = Duration::from_secs(
        (frames as u64 / spec.sample_rate as u64)
            .saturating_mul(5)
            .saturating_add(60),
    );
    let result = (|| {
        let mut c = command(ffmpeg);
        c.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-xerror",
            "-y",
            "-threads",
            "1",
            "-i",
        ])
        .arg(&input_full)
        .args(["-map_metadata", "-1", "-vn", "-ar"])
        .arg(spec.sample_rate.to_string());
        if format == "flac" {
            c.args(["-c:a", "flac", "-compression_level", "5"]);
        } else {
            c.args(["-c:a", "libmp3lame", "-b:a", "192k"]);
        }
        c.args(["-threads", "1", "-f", format]).arg(&temp);
        run(c, cancel, deadline)?;
        let mut magic = [0u8; 4];
        fs::File::open(&temp)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map_err(|_| "Áudio codificado incompleto")?;
        let valid_magic = if format == "flac" {
            magic == *b"fLaC"
        } else {
            &magic[..3] == b"ID3" || (magic[0] == 0xff && magic[1] & 0xe0 == 0xe0)
        };
        if !valid_magic {
            return Err("Container de áudio diferente do formato escolhido".into());
        }
        let mut verify = command(ffmpeg);
        verify
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-xerror",
                "-y",
                "-threads",
                "1",
                "-i",
            ])
            .arg(&temp)
            .args(["-vn", "-c:a", "pcm_s24le", "-f", "s24le"])
            .arg(&decoded);
        run(verify, cancel, deadline)?;
        let bytes = fs::metadata(&decoded)
            .map_err(|_| "Verificação de áudio ausente")?
            .len();
        if bytes == 0 || bytes % 6 != 0 {
            return Err("Áudio decodificado incompleto".into());
        }
        let decoded_frames = bytes / 6;
        let matches = audio::hash(&decoded)? == pcm_hash;
        if format == "flac" && (decoded_frames != frames as u64 || !matches) {
            return Err("FLAC não preservou os samples do WAV".into());
        }
        if format == "mp3" && decoded_frames.abs_diff(frames as u64) > 2304 {
            return Err("MP3 mudou a duração além do padding permitido".into());
        }
        let file_sha256 = audio::hash(&temp)?;
        let decoded_metrics = measure_pcm(&decoded, decoded_frames, spec.sample_rate, cancel)?;
        // A writable handle is necessary for FlushFileBuffers on Windows.
        let f = fs::OpenOptions::new()
            .write(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        if cancel() {
            return Err("Exportação cancelada; arquivo não publicado".into());
        }
        if output.exists() {
            return Err("Destino mudou durante exportação; arquivo anterior preservado".into());
        }
        fs::rename(&temp, output).map_err(|e| format!("Falha na publicação do áudio: {e}"))?;
        Ok(Receipt {
            format: format.into(),
            sample_rate: spec.sample_rate,
            channels: 2,
            input_frames: frames,
            decoded_frames,
            lossless_pcm_match: format == "flac" && matches,
            lossy: format == "mp3",
            bitrate_kbps: if format == "mp3" { Some(192) } else { None },
            file_sha256,
            decoded_metrics,
        })
    })();
    let _ = fs::remove_file(&temp);
    let _ = fs::remove_file(&decoded);
    result
}
