//! Capture uses CPAL. The callback only converts into fixed blocks and tries a
//! bounded queue; file writing/finalization run on the capture worker.
use super::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::Sample;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
pub(super) struct Capture {
    stop: mpsc::Sender<()>,
    done: mpsc::Receiver<Result<PathBuf>>,
    pub root: PathBuf,
    start: f64,
}
struct Block {
    samples: [f32; 2048],
    n: usize,
}
pub(super) fn devices() -> Result<Value> {
    let host = cpal::default_host();
    let names: Vec<_> = host
        .input_devices()
        .map_err(|e| e.to_string())?
        .filter_map(|d| d.name().ok())
        .collect();
    Ok(json!({"devices":names,"default":host.default_input_device().and_then(|d|d.name().ok())}))
}
fn input<T: cpal::SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tx: mpsc::SyncSender<Block>,
    lost: Arc<AtomicUsize>,
) -> Result<cpal::Stream>
where
    f32: cpal::FromSample<T>,
{
    let err = lost.clone();
    device
        .build_input_stream(
            config,
            move |samples: &[T], _| {
                for chunk in samples.chunks(2048) {
                    let mut b = Block {
                        samples: [0.; 2048],
                        n: chunk.len(),
                    };
                    for (a, v) in b.samples.iter_mut().zip(chunk) {
                        *a = f32::from_sample(*v);
                    }
                    if tx.try_send(b).is_err() {
                        lost.fetch_add(chunk.len(), Ordering::Relaxed);
                    }
                }
            },
            move |_| {
                err.fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| format!("Captura indisponível: {e}"))
}
pub(super) fn start(shared: &Shared, data: Value) -> Result<Value> {
    if shared.jobs.active() || shared.separation.is_busy() {
        return Err("Aguarde o processamento antes de gravar".into());
    }
    let mut rec = shared.recorder.lock().map_err(error)?;
    if rec.is_some() {
        return Err("Já está gravando".into());
    }
    let guard = shared.session.lock().map_err(error)?;
    let s = guard.as_ref().ok_or("Crie um projeto")?;
    let root = s.root.clone();
    let start = data["start"].as_f64().unwrap_or(0.);
    if !start.is_finite() || !(0.0..1800.0).contains(&start) {return Err("Posição de gravação inválida".into());}
    let sr = s.project.sample_rate;
    let cache = project::private_dir(&root, "cache")?;
    let path = cache.join(format!("recording-{}.wav", id()));
    let device_name = data["device"].as_str().unwrap_or("").to_owned();
    let (stop_tx, stop_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let capture_path = path.clone();
    std::thread::spawn(move || {
        let result = (|| {
            let host = cpal::default_host();
            let device = if device_name.is_empty() {
                host.default_input_device()
            } else {
                host.input_devices()
                    .ok()
                    .and_then(|mut ds| ds.find(|d| d.name().ok().as_deref() == Some(&device_name)))
            }
            .ok_or("Nenhum dispositivo de captura disponível")?;
            let supported = device
                .supported_input_configs()
                .map_err(|e| e.to_string())?
                .find(|c| {
                    c.channels() <= 2 && c.min_sample_rate().0 <= sr && c.max_sample_rate().0 >= sr
                })
                .map(|c| c.with_sample_rate(cpal::SampleRate(sr)))
                .or_else(|| device.default_input_config().ok())
                .ok_or("Formato de entrada ausente")?;
            if supported.channels() > 2 {
                return Err("Escolha uma entrada mono ou estéreo".into());
            }
            let config = supported.config();
            let rate = config.sample_rate.0;
            let channels = config.channels;
            let (tx, rx) = mpsc::sync_channel::<Block>(64);
            let lost = Arc::new(AtomicUsize::new(0));
            let stream = match supported.sample_format() {
                cpal::SampleFormat::F32 => input::<f32>(&device, &config, tx, lost.clone()),
                cpal::SampleFormat::I16 => input::<i16>(&device, &config, tx, lost.clone()),
                cpal::SampleFormat::U16 => input::<u16>(&device, &config, tx, lost.clone()),
                _ => Err("Formato de captura não suportado".into()),
            }?;
            let spec = hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            };
            let mut capture_file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&capture_path)
                .map_err(|e| e.to_string())?;
            let mut writer =
                hound::WavWriter::new(std::io::BufWriter::new(&mut capture_file), spec)
                    .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            let _ = ready_tx.send(Ok(
                json!({"recording":true,"sample_rate":rate,"channels":channels,"monitoring":false}),
            ));
            let mut count = 0usize;
            loop {
                if matches!(
                    stop_rx.try_recv(),
                    Ok(()) | Err(mpsc::TryRecvError::Disconnected)
                ) {
                    break;
                }
                match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(b) => {
                        for v in &b.samples[..b.n] {
                            writer
                                .write_sample((v.clamp(-1., 1.) * 8388607.).round() as i32)
                                .map_err(|e| e.to_string())?;
                        }
                        count += b.n;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
                if count > rate as usize * channels as usize * 600 {
                    return Err("Limite de 10 minutos por take; WAV parcial preservado".into());
                }
            }
            drop(stream);
            while let Ok(b) = rx.try_recv() {
                for v in &b.samples[..b.n] {
                    writer
                        .write_sample((v.clamp(-1., 1.) * 8388607.).round() as i32)
                        .map_err(|e| e.to_string())?;
                }
                count += b.n;
            }
            writer.finalize().map_err(|e| e.to_string())?;
            capture_file
                .sync_all()
                .map_err(|e| format!("Não foi possível sincronizar take: {e}"))?;
            drop(capture_file);
            if lost.load(Ordering::Relaxed) > 0 {
                return Err(format!(
                    "Captura teve {} samples perdidos; take preservado em {} para revisão",
                    lost.load(Ordering::Relaxed),
                    capture_path.display()
                ));
            }
            if count == 0 {
                return Err("Dispositivo não entregou áudio; nenhum take foi importado".into());
            }
            Ok(capture_path.clone())
        })();
        if let Err(e) = &result {
            let _ = ready_tx.send(Err(e.clone()));
        }
        let _ = done_tx.send(result);
    });
    let ready = ready_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .map_err(|_| "Dispositivo demorou para responder")??;
    *rec = Some(Capture {
        stop: stop_tx,
        done: done_rx,
        root,
        start,
    });
    Ok(ready)
}
pub(super) fn stop(shared: &Shared) -> Result<Value> {
    let capture = shared
        .recorder
        .lock()
        .map_err(error)?
        .take()
        .ok_or("Nenhuma gravação ativa")?;
    let _ = capture.stop.send(());
    let path = capture
        .done
        .recv_timeout(std::time::Duration::from_secs(15))
        .map_err(|_| "Finalização de captura pendente; take permanece na pasta cache")??;
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Projeto fechado")?;
    if s.root != capture.root {
        return Err("Projeto mudou durante a captura; take preservado".into());
    }
    stempilot_core::music::import_recording(&s.root, &mut s.project, &mut s.audios, &path, capture.start)?;
    persist(shared, s)?;
    Ok(session_json(s))
}
