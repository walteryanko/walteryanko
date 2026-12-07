//! Private, reconstructible PCM cache. Originals and the project format are unchanged.
//! File reads happen on render/analysis workers, never on the device callback.
use crate::{audio::{self, Audio}, Result};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, fs::{self, File}, io::{BufWriter, Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::{Arc, Mutex}};

pub const WINDOW_FRAMES: usize = 32768;
pub const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024 * 1024;
#[derive(Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    source_sha256: String,
    pcm_sha256: String,
    source_rate: u32,
    rate: u32,
    channels: usize,
    frames: usize,
}
struct Window { first: usize, data: Vec<u8>, failed: bool }
pub struct DiskSource {
    file: Arc<Mutex<File>>,
    window: RefCell<Window>,
    frames: usize,
    channels: usize,
}
impl Clone for DiskSource {
    fn clone(&self) -> Self {
        Self { file: self.file.clone(), window: RefCell::new(Window { first: usize::MAX, data: vec![], failed: false }), frames: self.frames, channels: self.channels }
    }
}
impl DiskSource {
    fn open(path: &Path, frames: usize, channels: usize) -> Result<Self> {
        if frames == 0 || !(1..=2).contains(&channels) { return Err("Cache PCM inválido".into()); }
        let f = File::open(path).map_err(|_| "Cache de áudio indisponível; reabra para reconstruir")?;
        if f.metadata().map_err(|_| "Cache indisponível")?.len() != (frames as u64) * channels as u64 * 4 {
            return Err("Cache PCM incompleto".into());
        }
        Ok(Self { file: Arc::new(Mutex::new(f)), window: RefCell::new(Window { first: usize::MAX, data: vec![], failed: false }), frames, channels })
    }
    pub fn frames(&self) -> usize { self.frames }
    pub fn resident_budget(&self) -> usize { WINDOW_FRAMES * self.channels * 4 }
    pub fn check(&self) -> Result<()> {
        if self.window.borrow().failed { Err("Falha ao ler cache PCM; reabra o projeto para reconstruir".into()) } else { Ok(()) }
    }
    #[inline]
    pub fn frame(&self, i: usize) -> [f64; 2] {
        if i >= self.frames { return [0.; 2]; }
        let mut w = self.window.borrow_mut();
        if w.failed { return [f64::NAN; 2]; }
        if i < w.first || i >= w.first.saturating_add(w.data.len() / (4 * self.channels)) {
            // Retain a 64-frame overlap for sinc/FFT look-behind at window edges.
            // Random access stays bounded and a 64-tap resampler does not ping-pong
            // two disk windows for every output sample at a boundary.
            let stride = WINDOW_FRAMES - 128;
            let first = (i / stride * stride).saturating_sub(64);
            let count = WINDOW_FRAMES.min(self.frames - first) * self.channels * 4;
            w.data.resize(count, 0);
            let read = self.file.lock().ok().and_then(|mut f| {
                f.seek(SeekFrom::Start((first * self.channels * 4) as u64)).ok()?;
                f.read_exact(&mut w.data).ok()
            });
            if read.is_none() { w.failed = true; return [f64::NAN; 2]; }
            w.first = first;
        }
        let n = (i - w.first) * self.channels * 4;
        let sample = |offset| f32::from_le_bytes(w.data[offset..offset+4].try_into().unwrap()) as f64;
        let l = sample(n);
        let r = if self.channels == 1 { l } else { sample(n + 4) };
        if !l.is_finite() || !r.is_finite() || l.abs() > 8. || r.abs() > 8. { w.failed = true; return [f64::NAN; 2]; }
        [l, r]
    }
}
fn audio_file(path: &Path, m: &Manifest) -> Result<Audio> {
    Ok(Audio { samples: Arc::new(vec![]), disk: Some(DiskSource::open(path, m.frames, m.channels)?), channels: m.channels, sr: m.rate })
}
fn write_samples(w: &mut BufWriter<File>, chunk: &[f32]) -> Result<()> {
    let mut bytes = [0u8; 16384];
    for part in chunk.chunks(4096) {
        for (i, s) in part.iter().enumerate() { bytes[i*4..i*4+4].copy_from_slice(&s.to_le_bytes()); }
        w.write_all(&bytes[..part.len()*4]).map_err(|_| "Sem espaço ou permissão para gravar o cache PCM")?;
    }
    Ok(())
}
fn finish(mut w: BufWriter<File>) -> Result<()> {
    w.flush().and_then(|_| w.get_ref().sync_all()).map_err(|_| "Falha ao concluir cache PCM".into())
}
pub fn load(root: &Path, original: &Path, sha: &str, target: u32) -> Result<(Audio, u32)> {
    load_controlled(root, original, sha, target, &mut || false, &mut |_| {})
}
#[derive(Default)]
pub struct CacheTimings { pub decode_ms:f64, pub resample_ms:f64, pub write_ms:f64, pub verification_ms:f64, pub reused:bool }
pub fn load_controlled(root: &Path, original: &Path, sha: &str, target: u32, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize)) -> Result<(Audio, u32)> {
    load_timed(root,original,sha,target,cancel,progress,None,&mut CacheTimings::default())
}
/// Same cache implementation, with optional duration admission and measured stage boundaries.
pub fn load_timed(root: &Path, original: &Path, sha: &str, target: u32, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize), max_seconds:Option<f64>, timing:&mut CacheTimings) -> Result<(Audio,u32)> {
    let verified=std::time::Instant::now();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) || !(8000..=192000).contains(&target) { return Err("Identidade do cache inválida".into()); }
    let dir = crate::project::private_dir(root,"cache")?;
    fs::create_dir_all(&dir).map_err(|_| "Pasta de cache indisponível")?;
    let path = dir.join(format!("pcm-v1-{sha}-{target}.bin"));
    let meta = path.with_extension("json");
    if let Ok(bytes) = fs::read(&meta) {
        if let Ok(m) = serde_json::from_slice::<Manifest>(&bytes) {
            if m.version == 1 && m.source_sha256 == sha && m.rate == target && m.frames > 0
                && (1..=2).contains(&m.channels) && m.frames as u128 * m.channels as u128 * 4 <= MAX_CACHE_BYTES as u128
                && audio::hash(&path).ok().as_deref() == Some(m.pcm_sha256.as_str()) {
                if cancel() { return Err("Importação cancelada".into()); }
                if let Ok(a) = audio_file(&path, &m) {
                    if max_seconds.is_some_and(|max|a.duration()>max){return Err("Áudio excede a duração permitida para esta operação".into());}
                    timing.reused=true;timing.verification_ms=verified.elapsed().as_secs_f64()*1000.;return Ok((a, m.source_rate));
                }
            }
        }
    }
    // UUID temporaries cannot collide with another completed cache. A failed job
    // only removes its own files; existing originals/cache remain recoverable.
    timing.verification_ms=verified.elapsed().as_secs_f64()*1000.;
    let raw = dir.join(format!("pcm-{}.part", crate::id()));
    let converted = dir.join(format!("pcm-{}.part", crate::id()));
    let result = (|| {
        let mut writer = BufWriter::with_capacity(256 * 1024, File::create(&raw).map_err(|_| "Cache sem permissão de escrita")?);
        let mut seen = 0usize;
        let decode_start=std::time::Instant::now();let write_start=timing.write_ms;
        let (sr, ch, frames) = audio::decode_chunks(original, MAX_CACHE_BYTES, &mut |sr, ch, chunk| {
            if cancel() { return Err("Importação cancelada; originais preservados".into()); }
            if max_seconds.is_some_and(|max| (seen/4+chunk.len()) as f64 / ch as f64 / sr as f64 > max){return Err("Áudio excede a duração permitida para esta operação".into());}
            let t=std::time::Instant::now();write_samples(&mut writer, chunk)?;timing.write_ms+=t.elapsed().as_secs_f64()*1000.;
            seen += chunk.len() * 4;
            progress(seen);
            Ok(())
        })?;
        finish(writer)?;timing.decode_ms=(decode_start.elapsed().as_secs_f64()*1000.-(timing.write_ms-write_start)).max(0.);
        let mut m = Manifest { version: 1, source_sha256: sha.into(), pcm_sha256: String::new(), source_rate: sr, rate: sr, channels: ch, frames };
        let resample_start=std::time::Instant::now();let write_start=timing.write_ms;
        let ready: PathBuf = if sr == target { raw.clone() } else {
            let source = audio_file(&raw, &m)?;
            let mut converter = crate::export_stream::Resampler::new(frames, sr, target)?;
            if converter.frames() as u128 * ch as u128 * 4 > MAX_CACHE_BYTES as u128 { return Err("Cache resampled excede 64 GiB".into()); }
            let mut writer = BufWriter::with_capacity(256 * 1024, File::create(&converted).map_err(|_| "Não foi possível criar cache resampled")?);
            let mut consume = |out: &[[f32; 2]]| {
                let mut interleaved = [0f32; 4096];
                for (i, f) in out.iter().enumerate() { interleaved[i*ch..i*ch+ch].copy_from_slice(&f[..ch]); }
                let t=std::time::Instant::now();let result=write_samples(&mut writer, &interleaved[..out.len()*ch]);timing.write_ms+=t.elapsed().as_secs_f64()*1000.;result
            };
            let mut block = [[0f32; 2]; 2048];
            for start in (0..frames).step_by(2048) {
                if cancel() { return Err("Importação cancelada".into()); }
                let count = 2048.min(frames-start);
                for (i, f) in block[..count].iter_mut().enumerate() { *f = source.frame(start+i).map(|v| v as f32); }
                source.check()?;
                converter.push(&block[..count], &mut consume)?;
            }
            m.frames = converter.frames();
            converter.finish(&mut consume)?;
            finish(writer)?;
            converted.clone()
        };
        if sr!=target{timing.resample_ms=(resample_start.elapsed().as_secs_f64()*1000.-(timing.write_ms-write_start)).max(0.);}
        let verified=std::time::Instant::now();m.rate = target;
        m.pcm_sha256 = audio::hash(&ready)?;timing.verification_ms+=verified.elapsed().as_secs_f64()*1000.;
        if cancel() { return Err("Importação cancelada".into()); }
        fs::rename(&ready, &path).map_err(|_| "Não foi possível publicar cache PCM")?;
        crate::project::atomic_json(&meta, &m)?;
        Ok((audio_file(&path, &m)?, sr))
    })();
    let _ = fs::remove_file(raw);
    let _ = fs::remove_file(converted);
    result
}

/// Disposable, disk-backed render for legacy random-access analyzers. No whole
/// programme Vec; temporary is removed on success, cancellation or any error.
pub fn with_rendered_audio<T>(root: &Path, sr: u32, frames: usize, cancel: &mut impl FnMut() -> bool, progress: &mut impl FnMut(usize), next: &mut impl FnMut() -> [f32; 2], inspect: impl FnOnce(&Audio) -> Result<T>) -> Result<T> {
    if frames == 0 || frames as u128 * 8 > MAX_CACHE_BYTES as u128 { return Err("Duração de render inválida".into()); }
    crate::project::private_dir(root,"cache")?;
    let path = root.join("cache").join(format!("analysis-{}.part", crate::id()));
    let result = (|| {
        let mut writer = BufWriter::with_capacity(256*1024, File::create(&path).map_err(|_| "Cache sem permissão")?);
        let mut block = [0f32; 4096];
        for start in (0..frames).step_by(2048) {
            if cancel() { return Err("Análise cancelada".into()); }
            let n = (frames-start).min(2048);
            for i in 0..n { let f = next(); if f.iter().any(|v| !v.is_finite()) { return Err("DSP inválido".into()); } block[i*2..i*2+2].copy_from_slice(&f); }
            write_samples(&mut writer, &block[..n*2])?;
            progress(start+n);
        }
        finish(writer)?;
        let m=Manifest{version:1,source_sha256:String::new(),pcm_sha256:String::new(),source_rate:sr,rate:sr,channels:2,frames};
        let audio=audio_file(&path,&m)?;
        let value=inspect(&audio)?;
        audio.check()?;
        Ok(value)
    })();
    let _=fs::remove_file(path);
    result
}
