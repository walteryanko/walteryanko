//! Engine 2: bounded segment queue, isolated kernels, deterministic ordered merge.
use crate::{
    hardware,
    kernel::{self, KernelChoice},
    scheduler::Merge,
    telemetry::SeparationReport,
    *,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufWriter, Write},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    Fast,
    Hq,
}
impl Mode {
    pub fn overlap(self) -> usize {
        if self == Self::Fast {
            10
        } else {
            25
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Fast => "fast",
            Self::Hq => "hq",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub mode: Mode,
    pub workers: Option<usize>,
    pub kernel: KernelChoice,
    pub resume: bool,
    pub keep_segments: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            workers: None,
            kernel: KernelChoice::Auto,
            resume: false,
            keep_segments: false,
        }
    }
}
impl Options {
    pub fn refresh_resources(&mut self, current:&Options) { self.workers=current.workers; }
}
/// ETA covers only the segment pipeline. Cached segments do not count as neural
/// throughput. Hide estimates before a full batch of real inference has finished.
pub fn remaining_estimate(elapsed:f64, done:usize, total:usize, reused:usize, workers:usize) -> Option<f64> {
    let inferred=done.saturating_sub(reused);
    if !elapsed.is_finite() || elapsed<2. || inferred<workers.max(2) || done>=total { return None; }
    Some(elapsed / inferred as f64 * total.saturating_sub(done) as f64)
}
#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub phase: &'static str,
    pub fraction: Option<f32>,
    pub completed_segments: usize,
    pub total_segments: usize,
    pub workers: usize,
    pub resumed_segments: usize,
    pub remaining_seconds: Option<f64>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Manifest {
    version: u32,
    engine_revision: String,
    input_sha256: String,
    model_sha256: String,
    frames: usize,
    stride: usize,
    backend: KernelChoice,
}
#[derive(Serialize, Deserialize)]
struct SegmentMeta {
    frames: usize,
    sha256: String,
}
struct Task {
    index: usize,
    n: usize,
    input: Vec<f32>,
}
struct Done {
    index: usize,
    n: usize,
    samples: Vec<f32>,
    inference_ms: f64,
    reused: bool,
}
struct CacheCleanup {
    path: PathBuf,
    retain: bool,
}
impl Drop for CacheCleanup {
    fn drop(&mut self) {
        if !self.retain {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn elapsed(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn event(
    callback: &mut dyn FnMut(&Event) -> bool,
    phase: &'static str,
    fraction: Option<f32>,
    done: usize,
    total: usize,
    workers: usize,
) -> Result<()> {
    if callback(&Event {
        phase,
        fraction,
        completed_segments: done,
        total_segments: total,
        workers,
        resumed_segments: 0,
        remaining_seconds: None,
    }) {
        Err("Separação cancelada; segmentos concluídos preservados para retomada".into())
    } else {
        Ok(())
    }
}
fn cached(dir: &Path, index: usize, n: usize) -> Option<Vec<f32>> {
    let path = dir.join(format!("segment-{index}.bin"));
    let meta: SegmentMeta =
        serde_json::from_slice(&fs::read(path.with_extension("json")).ok()?).ok()?;
    if meta.frames != n
        || fs::symlink_metadata(&path).ok()?.file_type().is_symlink()
        || fs::metadata(&path).ok()?.len() != n as u64 * 32
        || audio::hash(&path).ok()? != meta.sha256
    {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let values: Vec<_> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    values.iter().all(|v| v.is_finite()).then_some(values)
}
fn publish_segment(dir: &Path, d: &Done) -> Result<()> {
    let path = dir.join(format!("segment-{}.bin", d.index));
    let part = dir.join(format!("segment-{}.{}.part", d.index, stempilot_core::id()));
    let result: Result<()> = (|| {
        let mut w = BufWriter::with_capacity(
            256 * 1024,
            fs::File::create(&part).map_err(|_| "Cache de segmentos indisponível")?,
        );
        let mut bytes = [0u8; 16384];
        for chunk in d.samples.chunks(4096) {
            for (i, v) in chunk.iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            w.write_all(&bytes[..chunk.len() * 4])
                .map_err(|_| "Sem espaço para o cache de segmentos")?;
        }
        w.flush()
            .and_then(|_| w.get_ref().sync_all())
            .map_err(|_| "Falha ao concluir cache de segmento")?;
        drop(w);
        let sha = audio::hash(&part)?;
        if path.exists() {
            fs::remove_file(&path).map_err(|_| "Cache ocupado")?;
        }
        fs::rename(&part, &path).map_err(|_| "Falha ao publicar segmento")?;
        stempilot_core::project::atomic_json(
            &path.with_extension("json"),
            &SegmentMeta {
                frames: d.n,
                sha256: sha,
            },
        )
    })();
    let _ = fs::remove_file(part);
    result
}
pub fn separate_with_options(
    input: &Path,
    model: &Path,
    output: &Path,
    options: &Options,
    mut callback: impl FnMut(&Event) -> bool,
) -> Result<(Vec<PathBuf>, SeparationReport)> {
    let start = Instant::now();
    let h = hardware::detect();
    let cap = h.recommended_worker_count;
    if h.memory_available_mb.is_some_and(|m| m < 1536) {
        return Err(
            "Separação pausada: libere pelo menos 1,5 GB de RAM antes de iniciar o modelo local"
                .into(),
        );
    }
    let workers = options.workers.unwrap_or(cap);
    if workers == 0 || workers > cap {
        return Err(format!(
            "Escolha de 1 a {cap} workers para o orçamento atual de CPU/RAM"
        ));
    }
    let choice = kernel::resolve(options.kernel)?;
    if !output.is_dir()
        || fs::symlink_metadata(output)
            .map_err(|_| "Destino indisponível")?
            .file_type()
            .is_symlink()
    {
        return Err("Pasta de saída inválida".into());
    }
    let cache = output.join(".engine-v2");
    let own_output = |p: &Path| {
        SOURCES.iter().any(|name| {
            p == output.join(format!("{name}.wav")) || p == output.join(format!("{name}.wav.part"))
        })
    };
    for entry in fs::read_dir(output).map_err(|_| "Destino indisponível")? {
        let entry = entry.map_err(|_| "Destino indisponível")?;
        if !options.resume
            || (entry.path() != cache
                && !(cache.join("session.json").is_file() && own_output(&entry.path())))
        {
            return Err("Use uma pasta nova e vazia, ou retome a sessão correspondente".into());
        }
    }
    if cache.exists()
        && fs::symlink_metadata(&cache)
            .map_err(|_| "Cache indisponível")?
            .file_type()
            .is_symlink()
    {
        return Err("Cache não pode ser um link".into());
    }
    event(&mut callback, "analyzing_input", None, 0, 0, workers)?;
    let mut report = SeparationReport {
        worker_count: workers,
        internal_threads: 1,
        segment_frames: SEGMENT,
        overlap: options.mode.overlap() as f64 / 100.,
        sample_rate: 44100,
        mode: options.mode.label().into(),
        backend: kernel::name(choice).into(),
        model: MODEL_NAME.into(),
        ..Default::default()
    };
    let t = Instant::now();
    verify_model(model)?;
    let hash = audio::hash(input)?;
    report.verify_ms = elapsed(t);
    fs::create_dir_all(&cache).map_err(|_| "Cache sem permissão")?;
    // The legacy non-resumable API leaves no temporary files on error. Resumable
    // desktop jobs deliberately keep only their private, hash-verified cache.
    let _cleanup = CacheCleanup {
        path: cache.clone(),
        retain: options.resume || options.keep_segments,
    };
    // Shared incremental decoder/sinc converter. No whole-song PCM allocation.
    let mut timing = stempilot_core::pcm_cache::CacheTimings::default();
    let mut stopped = false;
    let (a, _) = stempilot_core::pcm_cache::load_timed(
        &cache,
        input,
        &hash,
        44100,
        &mut || {
            if stopped {
                return true;
            }
            stopped = callback(&Event {
                phase: "analyzing_input",
                fraction: None,
                completed_segments: 0,
                total_segments: 0,
                workers,
                resumed_segments: 0,
                remaining_seconds: None,
            });
            stopped
        },
        &mut |_| {},
        Some(MAX_SECONDS),
        &mut timing,
    )
    .map_err(|e| {
        if e.contains("duração permitida") {
            "Separe músicas de até 10 minutos".into()
        } else {
            e
        }
    })?;
    report.decode_ms = timing.decode_ms;
    report.resample_ms = timing.resample_ms;
    report.pcm_cache_write_ms = timing.write_ms;
    report.verify_ms += timing.verification_ms;
    report.pcm_cache_reused = timing.reused;
    if a.frames() < 2 || a.frames() > 44100 * MAX_SECONDS as usize {
        return Err("Separe músicas de até 10 minutos, com pelo menos duas amostras".into());
    }
    report.duration_seconds = a.duration();
    let stride = SEGMENT * (100 - options.mode.overlap()) / 100;
    let total = a.frames().div_ceil(stride);
    report.segment_count = total;
    let workers = workers.min(total);
    report.worker_count = workers;
    let manifest = Manifest {
        version: 2,
        engine_revision: hardware::ENGINE_REVISION.into(),
        input_sha256: hash,
        model_sha256: MODEL_SHA256.into(),
        frames: a.frames(),
        stride,
        backend: choice,
    };
    let manifest_path = cache.join("session.json");
    if manifest_path.exists() {
        let old: Manifest =
            serde_json::from_slice(&fs::read(&manifest_path).map_err(|_| "Journal indisponível")?)
                .map_err(|_| "Journal de separação corrompido")?;
        if old != manifest {
            return Err("A música, o modo ou o backend mudou. Inicie uma nova separação".into());
        }
    } else {
        stempilot_core::project::atomic_json(&manifest_path, &manifest)?;
    }
    if options.resume {
        for name in SOURCES {
            for suffix in ["wav", "wav.part"] {
                let path = output.join(format!("{name}.{suffix}"));
                if path.exists() {
                    fs::remove_file(path)
                        .map_err(|_| "Saída interrompida indisponível para recuperação")?;
                }
            }
        }
    }
    let t = Instant::now();
    let (mean, scale) = normalization(&a);
    a.check()?;
    let has_signal = (0..a.frames()).any(|i| a.frame(i).iter().any(|v| v.abs() > 1e-10));
    report.normalization_ms = elapsed(t);
    report.silent_input = !has_signal;
    event(&mut callback, "loading_model", None, 0, total, workers)?;
    let paths: Vec<_> = SOURCES
        .iter()
        .map(|s| output.join(format!("{s}.wav")))
        .collect();
    let parts: Vec<_> = SOURCES
        .iter()
        .map(|s| output.join(format!("{s}.wav.part")))
        .collect();
    let result: Result<()> = (|| {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writers = parts
            .iter()
            .map(|p| {
                hound::WavWriter::create(p, spec).map_err(|_| "Sem espaço para as stems".into())
            })
            .collect::<Result<Vec<_>>>()?;
        let t = Instant::now();
        let mut merge = Merge::new(stride)?;
        report.segmentation_ms = elapsed(t);
        kernel::with_pool(model, choice, workers, |pool, warm, load_ms| {
            report.model_warm = warm;
            report.model_load_ms = load_ms;
            let neural_start = Instant::now();
            let cancel = AtomicBool::new(false);
            let done_count = AtomicUsize::new(0);
            let reused_count = AtomicUsize::new(0);
            let progress: Vec<_> = (0..workers).map(|_| AtomicU32::new(0)).collect();
            let (tasks, receiver) = mpsc::sync_channel::<Task>(workers);
            let receiver = Arc::new(Mutex::new(receiver));
            let (results, result_rx) = mpsc::channel::<Result<Done>>();
            let result = std::thread::scope(|scope| -> Result<()> {
                for (id, engine) in pool.engines.iter_mut().enumerate() {
                    let receiver = receiver.clone();
                    let results = results.clone();
                    let cancel = &cancel;
                    let counter = &done_count;
                    let reused_counter = &reused_count;
                    let progress = &progress[id];
                    let cache = &cache;
                    scope.spawn(move || {
                        while !cancel.load(Ordering::Relaxed) {
                            let task = match receiver.lock().unwrap().recv() {
                                Ok(t) => t,
                                Err(_) => break,
                            };
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            progress.store(0, Ordering::Relaxed);
                            let t = Instant::now();
                            let reused = cached(cache, task.index, task.n);
                            let was_reused = reused.is_some();
                            let mut target = reused.unwrap_or_else(|| vec![0.; task.n * 8]);
                            let result = if was_reused || !has_signal {
                                Ok(())
                            } else {
                                engine.infer(&task.input, &mut target, cancel, progress)
                            };
                            let ms = if was_reused || !has_signal {
                                0.
                            } else {
                                elapsed(t)
                            };
                            progress.store(0, Ordering::Relaxed);
                            if was_reused { reused_counter.fetch_add(1,Ordering::Relaxed); }
                            counter.fetch_add(1, Ordering::Relaxed);
                            if results
                                .send(result.map(|_| Done {
                                    index: task.index,
                                    n: task.n,
                                    samples: target,
                                    inference_ms: ms,
                                    reused: was_reused,
                                }))
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                }
                drop(results);
                let operation = (|| {
                    let mut sent = 0;
                    let mut next = 0;
                    let mut ordered = BTreeMap::new();
                    let mut high_water = 0f32;
                    let mut submit = |index: usize| -> Result<()> {
                        let t = Instant::now();
                        let offset = index * stride;
                        let n = SEGMENT.min(a.frames() - offset);
                        let mut normalized = Vec::with_capacity(n * 2);
                        for i in 0..n {
                            for v in a.frame(offset + i) {
                                normalized.push(((v - mean) / scale) as f32);
                            }
                        }
                        a.check()?;
                        report.input_prepare_ms += elapsed(t);
                        tasks
                            .send(Task {
                                index,
                                n,
                                input: normalized,
                            })
                            .map_err(|_| "Worker indisponível".into())
                    };
                    while sent < workers.min(total) {
                        submit(sent)?;
                        sent += 1;
                    }
                    while next < total {
                        let active: f32 = progress
                            .iter()
                            .map(|v| f32::from_bits(v.load(Ordering::Relaxed)))
                            .sum();
                        high_water = high_water.max(
                            ((done_count.load(Ordering::Relaxed) as f32 + active) / total as f32)
                                .min(1.),
                        );
                        let completed=done_count.load(Ordering::Relaxed);
                        let resumed=reused_count.load(Ordering::Relaxed).min(completed);
                        if callback(&Event {phase:"separating",fraction:Some(high_water),completed_segments:completed,total_segments:total,workers,resumed_segments:resumed,
                            remaining_seconds:remaining_estimate(neural_start.elapsed().as_secs_f64(),completed,total,resumed,workers)}) {
                            return Err("Separação cancelada; segmentos concluídos preservados para retomada".into());
                        }
                        match result_rx.recv_timeout(Duration::from_millis(60)) {
                            Ok(result) => {
                                let d = result?;
                                ordered.insert(d.index, d);
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(_) => return Err("Workers encerraram antes de concluir".into()),
                        }
                        while let Some(d) = ordered.remove(&next) {
                            report.inference_ms += d.inference_ms;
                            if d.reused {
                                report.resumed_segments += 1;
                            } else {
                                let t = Instant::now();
                                publish_segment(&cache, &d)?;
                                report.segment_cache_ms += elapsed(t);
                            }
                            let t = Instant::now();
                            merge.add(&d.samples, d.n, mean, scale)?;
                            report.merge_ms += elapsed(t);
                            let t = Instant::now();
                            let mut source = 0;
                            let mut source_start = Instant::now();
                            merge.emit(a.frames() - next * stride, |s, v| {
                                if s != source {
                                    report.stem_write_ms[source] = Some(
                                        report.stem_write_ms[source].unwrap_or(0.)
                                            + elapsed(source_start),
                                    );
                                    source = s;
                                    source_start = Instant::now();
                                }
                                writers[s].write_sample(v).map_err(|_| {
                                    "Falha ao gravar stems; verifique espaço livre".into()
                                })
                            })?;
                            report.stem_write_ms[source] = Some(
                                report.stem_write_ms[source].unwrap_or(0.) + elapsed(source_start),
                            );
                            report.write_ms += elapsed(t);
                            next += 1;
                            if sent < total {
                                submit(sent)?;
                                sent += 1;
                            }
                        }
                    }
                    Ok(())
                })();
                cancel.store(operation.is_err(), Ordering::Relaxed);
                drop(tasks);
                operation
            });
            report.pipeline_wall_ms = elapsed(neural_start);
            result
        })?;
        event(
            &mut callback,
            "writing_stems",
            Some(1.),
            total,
            total,
            workers,
        )?;
        let t = Instant::now();
        for w in writers {
            w.finalize().map_err(|_| "Falha ao finalizar as stems")?;
        }
        for (part, path) in parts.iter().zip(&paths) {
            fs::rename(part, path).map_err(|_| "Falha ao publicar stems")?;
        }
        report.write_ms += elapsed(t);
        report.processing_seconds = start.elapsed().as_secs_f64();
        report.rtf = report.processing_seconds / report.duration_seconds;
        event(&mut callback, "ready", Some(1.), total, total, workers)?;
        Ok(())
    })();
    if result.is_err() {
        for p in parts.iter().chain(paths.iter()) {
            let _ = fs::remove_file(p);
        }
    }
    result?;
    if !options.keep_segments {
        let _ = fs::remove_dir_all(&cache);
    }
    Ok((paths, report))
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    #[test]
    fn resume_refreshes_resources_without_changing_audio_identity() {
        let mut saved=Options{mode:Mode::Hq,workers:Some(1),kernel:KernelChoice::Portable,resume:true,keep_segments:true};
        let current=Options{mode:Mode::Fast,workers:Some(2),kernel:KernelChoice::Auto,..Default::default()};
        saved.refresh_resources(&current);
        assert_eq!(saved.workers,Some(2));assert_eq!(saved.mode,Mode::Hq);assert_eq!(saved.kernel,KernelChoice::Portable);assert!(saved.resume&&saved.keep_segments);
    }
    #[test]
    fn eta_requires_real_inference_and_excludes_cached_segments() {
        assert_eq!(remaining_estimate(100.,50,67,50,1),None);
        assert_eq!(remaining_estimate(0.5,4,67,0,4),None);
        assert_eq!(remaining_estimate(20.,1,67,0,1),None);
        assert_eq!(remaining_estimate(40.,4,12,0,2),Some(80.));
        assert_eq!(remaining_estimate(40.,8,12,4,2),Some(40.));
        assert_eq!(remaining_estimate(f64::NAN,4,12,0,2),None);
        assert_eq!(remaining_estimate(100.,67,67,0,2),None);
    }
}
