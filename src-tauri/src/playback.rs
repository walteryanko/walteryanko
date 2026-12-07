use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{mpsc, Arc, Mutex},
    time::Instant,
};
use stempilot_core::{db, dsp::Renderer};
#[derive(Clone, Serialize)]
pub struct Status {
    pub playing: bool,
    pub position: f64,
    pub peak: f64,
    pub rms: f64,
    pub headroom: f64,
    pub clipping: bool,
    pub dsp_load: f64,
    pub tracks: BTreeMap<String, f64>,
    pub reduction: BTreeMap<String, f64>,
    pub error: Option<String>,
    pub device: String,
    pub sample_rate: u32,
    pub loop_enabled: bool,
    pub correlation: f64,
    pub buffer_frames: u32,
    pub callback_frames: u32,
    pub underrun_frames: u64,
    pub master_meters: Option<stempilot_core::mastering::MasterMeters>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            playing: false,
            position: 0.0,
            peak: -120.0,
            rms: -120.0,
            headroom: 120.0,
            clipping: false,
            dsp_load: 0.0,
            tracks: BTreeMap::new(),
            reduction: BTreeMap::new(),
            error: None,
            device: "Sem dispositivo aberto".into(),
            sample_rate: 48000,
            loop_enabled: false,
            correlation: 1.0,
            buffer_frames: 0,
            callback_frames: 0,
            underrun_frames: 0,
            master_meters: None,
        }
    }
}
pub enum Control {
    Configure(String, u32),
    Unload,
    Load(Box<Renderer>, bool, f64),
    Play,
    Pause,
    Stop,
    Seek(f64),
    Loop(bool, f64, f64),
}
pub struct Player {
    tx: mpsc::Sender<Control>,
    pub status: Arc<Mutex<Status>>,
}
impl Player {
    pub fn new(output_device: String, buffer_frames: u32) -> Self {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let out = status.clone();
        std::thread::spawn(move || {
            let mut stream: Option<cpal::Stream> = None;
            let mut relay: Option<mpsc::Sender<Control>> = None;
            let mut sr = 0;
            let mut selected_device = output_device;
            let mut selected_buffer = buffer_frames;
            while let Ok(c) = rx.recv() {
                if let Control::Configure(name, buffer) = c {
                    selected_device = name;
                    selected_buffer = buffer;
                    stream.take();
                    relay = None;
                    sr = 0;
                    if let Ok(mut s) = out.lock() {
                        s.playing = false;
                    }
                    continue;
                }
                if matches!(c, Control::Unload) {
                    stream.take();
                    relay = None;
                    sr = 0;
                    if let Ok(mut s) = out.lock() {
                        *s = Status::default();
                    }
                    continue;
                }
                if let Control::Load(ref renderer, _, _) = c {
                    if sr != renderer.sr || stream.is_none() {
                        let (sender, receiver) = mpsc::channel();
                        match create_stream(
                            renderer.sr,
                            receiver,
                            out.clone(),
                            &selected_device,
                            selected_buffer,
                        ) {
                            Ok(s) => {
                                stream = Some(s);
                                relay = Some(sender);
                                sr = renderer.sr;
                            }
                            Err(e) => {
                                if let Ok(mut status) = out.lock() {
                                    status.error = Some(e);
                                    status.playing = false;
                                }
                                continue;
                            }
                        }
                    }
                }
                if let Some(tx) = &relay {
                    let _ = tx.send(c);
                }
            }
        });
        Self { tx, status }
    }
    pub fn send(&self, c: Control) {
        let _ = self.tx.send(c);
    }
}
pub fn output_devices() -> Result<Vec<String>, String> {
    let devices = cpal::default_host()
        .output_devices()
        .map_err(|_| "Não foi possível consultar as saídas de áudio")?;
    let mut names: Vec<String> = devices.filter_map(|d| d.name().ok()).collect();
    names.sort();
    names.dedup();
    Ok(names)
}
fn create_stream(
    sr: u32,
    rx: mpsc::Receiver<Control>,
    status: Arc<Mutex<Status>>,
    selected_device: &str,
    buffer_frames: u32,
) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = if selected_device.is_empty() {
        host.default_output_device()
    } else {
        host.output_devices()
            .map_err(|_| "Saídas indisponíveis")?
            .find(|d| d.name().ok().as_deref() == Some(selected_device))
    }
    .ok_or("Nenhum dispositivo de áudio encontrado. Conecte uma saída e reabra o projeto.")?;
    let name = device.name().unwrap_or("Saída padrão".into());
    let configs = device
        .supported_output_configs()
        .map_err(|_| "Não foi possível consultar a saída de áudio")?;
    let supported=configs.filter(|c|c.channels()==2&&c.min_sample_rate().0<=sr&&c.max_sample_rate().0>=sr).max_by_key(|c|if c.sample_format()==cpal::SampleFormat::F32{1}else{0}).ok_or("A saída padrão não oferece estéreo neste sample rate. Selecione 48 kHz no Windows ou crie um projeto compatível.")?.with_sample_rate(cpal::SampleRate(sr));
    let format = supported.sample_format();
    let mut config: cpal::StreamConfig = supported.into();
    config.buffer_size = if buffer_frames == 0 {
        cpal::BufferSize::Default
    } else {
        cpal::BufferSize::Fixed(buffer_frames)
    };
    if let Ok(mut s) = status.lock() {
        s.device = name;
        s.sample_rate = sr;
        s.error = None;
        s.buffer_frames = buffer_frames;
    }
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, rx, status),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, rx, status),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, rx, status),
        _ => Err("Formato de saída não suportado".into()),
    }?;
    stream
        .play()
        .map_err(|_| "Não foi possível iniciar a saída WASAPI")?;
    Ok(stream)
}
const BLOCK: usize = 512;
const QUEUE_BLOCKS: usize = 8;
struct Block {
    samples: [[f32; 2]; BLOCK],
    positions: [usize; BLOCK],
    epoch: u64,
    playing: bool,
}
fn build<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    controls: mpsc::Receiver<Control>,
    status: Arc<Mutex<Status>>,
) -> Result<cpal::Stream, String> {
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    let sr = config.sample_rate.0;
    let (tx, rx) = mpsc::sync_channel::<Block>(QUEUE_BLOCKS);
    let epoch = Arc::new(AtomicU64::new(0));
    let consumed = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicBool::new(false));
    let worker_active = active.clone();
    let (worker_epoch, worker_position, worker_failed, worker_status) = (epoch.clone(), consumed.clone(), failed.clone(), status.clone());
    std::thread::spawn(move || {
        let mut current: Option<Box<Renderer>> = None;
        let mut old: Option<Box<Renderer>> = None;
        let (mut playing, mut looping) = (false, false);
        let (mut loop_start, mut loop_end) = (0usize, usize::MAX);
        let (mut norm, mut old_norm) = (1., 1.);
        let fade_length = (sr as usize / 50).max(1);
        let mut fade = 0usize;
        let mut pending: Option<Block> = None;
        let mut generation = 0u64;
        let mut load = 0.;
        loop {
            loop {
                let cmd = match controls.try_recv() {
                    Ok(c) => c,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                };
                let at = worker_position.load(Ordering::Acquire);
                // A running A/B/seek changes future audio at the producer's
                // boundary. Keep already queued frames: invalidating them before
                // the replacement is ready creates a device-buffer-sized gap.
                // Only an explicit stop/pause/reset discards scheduled audio.
                let discard = matches!(&cmd, Control::Unload | Control::Pause | Control::Stop | Control::Load(_, true, _))
                    || (!playing && matches!(&cmd, Control::Seek(_)));
                if discard {
                    worker_active.store(false, Ordering::Release);
                    generation += 1;
                    worker_epoch.store(generation, Ordering::Release);
                    pending = None;
                }
                match cmd {
                    Control::Configure(_, _) => {},
                    Control::Unload => { current = None; old = None; playing = false; },
                    Control::Load(mut r, reset, n) => {
                        if reset { playing = false; old = None; looping = false; worker_position.store(0, Ordering::Release); }
                        else {
                            // current.position includes the pending block, so the
                            // two renderers remain aligned after the queue drains.
                            let next = if playing { current.as_ref().map(|c| c.position).unwrap_or(at) } else { at };
                            r.seek(next); old = current.take(); old_norm = norm; fade = fade_length;
                        }
                        current = Some(r); norm = n;
                    },
                    Control::Play => { if let Some(r) = &mut current { if r.position >= r.duration + sr as usize * 7 { r.seek(0); worker_position.store(0, Ordering::Release); } } playing = current.is_some() && !worker_failed.load(Ordering::Acquire); },
                    Control::Pause => { playing = false; old = None; if let Some(r) = &mut current { r.seek(at); } },
                    Control::Stop => { playing = false; old = None; if let Some(r) = &mut current { r.seek(0); } worker_position.store(0, Ordering::Release); },
                    Control::Seek(t) => { let at = (t * sr as f64).round().max(0.) as usize; if let Some(r) = &mut current { r.seek(at); } old = None; if !playing { worker_position.store(at, Ordering::Release); } },
                    Control::Loop(on, start, end) => { looping = on; loop_start = (start * sr as f64) as usize; loop_end = (end * sr as f64) as usize; },
                }
                worker_active.store(playing, Ordering::Release);
                if let Ok(mut s) = worker_status.lock() { s.playing = playing; s.position = worker_position.load(Ordering::Acquire) as f64 / sr as f64; s.loop_enabled = looping; }
            }
            if worker_failed.load(Ordering::Acquire) { playing = false; }
            if !playing { std::thread::sleep(std::time::Duration::from_millis(2)); continue; }
            if pending.is_none() {
                let began = Instant::now();
                let mut block = Block { samples: [[0.; 2]; BLOCK], positions: [0; BLOCK], epoch: generation, playing: true };
                if let Some(r) = &mut current {
                    for (index, f) in block.samples.iter_mut().enumerate() {
                        if looping && r.position >= loop_end && loop_end > loop_start { r.seek(loop_start); old = None; }
                        if r.position >= r.duration + sr as usize * 7 { playing = false; block.positions[index..].fill(r.position); break; }
                        *f = r.next_frame().map(|v| v * norm as f32);
                        block.positions[index] = r.position;
                        if fade > 0 {
                            if let Some(o) = &mut old {
                                let a = o.next_frame(); let blend = 1. - fade as f32 / fade_length as f32;
                                for ch in 0..2 { f[ch] = a[ch] * old_norm as f32 * (1.-blend) + f[ch] * blend; }
                                fade -= 1;
                            } else { fade = 0; }
                        } else { old = None; }
                    }
                    load = 0.9 * load + 0.1 * began.elapsed().as_secs_f64() / (BLOCK as f64 / sr as f64) * 100.;
                    let fault = r.fault || r.master_meters().fault || block.samples.iter().flatten().any(|s| !s.is_finite());
                    if let Ok(mut s) = worker_status.try_lock() {
                        s.playing = playing; s.dsp_load = load; s.tracks = r.meters(); s.reduction = r.reductions(); s.master_meters = Some(r.master_meters());
                        if fault { s.error = Some("Falha no DSP/cache: reprodução interrompida. Reabra o projeto para recuperar o cache.".into()); s.playing = false; }
                    }
                    if fault { block.samples.fill([0.; 2]); block.playing = false; playing = false; }
                }
                worker_active.store(playing, Ordering::Release);
                pending = Some(block);
            }
            match tx.try_send(pending.take().unwrap()) {
                Ok(()) => {},
                Err(mpsc::TrySendError::Full(block)) => { pending = Some(block); std::thread::sleep(std::time::Duration::from_millis(1)); },
                Err(mpsc::TrySendError::Disconnected(_)) => return,
            }
        }
    });
    let errors = status.clone();
    let error_flag = failed.clone();
    let mut block: Option<Block> = None;
    let mut offset = BLOCK;
    let mut underrun_frames = 0u64;
    let (mut count, mut energy, mut peak, mut clipped) = (0usize, 0f64, 0f64, false);
    let (mut ll, mut rr, mut lr) = (0f64, 0f64, 0f64);
    device.build_output_stream(config, move |output: &mut [T], _| {
        let generation = epoch.load(Ordering::Acquire);
        for frame in output.chunks_mut(2) {
            if block.as_ref().is_some_and(|b| b.epoch != generation) { block = None; offset = BLOCK; }
            if offset == BLOCK {
                block = None;
                while let Ok(next) = rx.try_recv() { if next.epoch == generation { block = Some(next); offset = 0; break; } }
            }
            if block.is_none() && active.load(Ordering::Relaxed) && !failed.load(Ordering::Relaxed) { underrun_frames = underrun_frames.saturating_add(1); }
            let mut f = [0f32; 2];
            if !failed.load(Ordering::Relaxed) {
                if let Some(b) = &block {
                    f = b.samples[offset]; offset += 1;
                    if b.playing { consumed.store(b.positions[offset - 1], Ordering::Release); }
                }
            }
            for x in &mut f { if !x.is_finite() { *x = 0.; failed.store(true, Ordering::Release); } }
            ll += (f[0] as f64).powi(2); rr += (f[1] as f64).powi(2); lr += f[0] as f64 * f[1] as f64;
            for ch in 0..frame.len() { let x = f[ch]; peak = peak.max(x.abs() as f64); energy += (x as f64).powi(2); clipped |= x.abs() >= 1.; frame[ch] = T::from_sample(x.clamp(-1., 1.)); }
            count += 1;
        }
        if count >= sr as usize / 12 {
            if let Ok(mut s) = status.try_lock() {
                s.underrun_frames = underrun_frames;
                s.callback_frames = (output.len() / 2) as u32;
                s.position = consumed.load(Ordering::Acquire) as f64 / sr as f64;
                s.peak = db(peak); s.rms = db((energy/(count*2) as f64).sqrt()); s.headroom = -s.peak; s.clipping = clipped;
                s.correlation = if ll*rr > 1e-20 { (lr/(ll*rr).sqrt()).clamp(-1.,1.) } else { 1. };
            }
            count = 0; energy = 0.; peak = 0.; clipped = false; ll = 0.; rr = 0.; lr = 0.;
        }
    }, move |_| {
        error_flag.store(true, Ordering::Release);
        if let Ok(mut s) = errors.try_lock() { s.playing = false; s.error = Some("Dispositivo desconectado: reprodução parada. Selecione a saída novamente em Settings.".into()); }
    }, None).map_err(|_| "Não foi possível abrir o dispositivo de áudio".into())
}
