//! Provider-independent separation contract. Only functional adapters are advertised.
use crate::{hardware, kernel, telemetry::SeparationReport, turbo::*, *};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
#[derive(Clone, Serialize)]
pub struct Capabilities {
    pub backends: Vec<&'static str>,
    pub models: Vec<&'static str>,
    pub modes: Vec<&'static str>,
    pub internal_threads: Vec<usize>,
    pub max_workers: usize,
    pub gpu: bool,
    pub resume: bool,
    pub local_only: bool,
}
pub trait StemSeparationEngine {
    fn prepare(&mut self, model: &Path) -> Result<()>;
    fn benchmark(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<SeparationReport>;
    fn separate(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<Vec<PathBuf>>;
    fn resume(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<Vec<PathBuf>>;
    fn cancel(&self);
    fn metrics(&self) -> Option<&SeparationReport>;
    fn capabilities(&self) -> Capabilities;
}
pub struct CpuEngine {
    pub options: Options,
    cancel: Arc<AtomicBool>,
    report: Option<SeparationReport>,
}
impl CpuEngine {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            cancel: Arc::new(AtomicBool::new(false)),
            report: None,
        }
    }
    pub fn cancellation_token(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }
}
impl StemSeparationEngine for CpuEngine {
    fn prepare(&mut self, model: &Path) -> Result<()> {
        verify_model(model)?;
        kernel::with_pool(model, self.options.kernel, 1, |_, _, _| Ok(()))
    }
    fn separate(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<Vec<PathBuf>> {
        self.cancel.store(false, Ordering::Relaxed);
        self.report = None;
        let (paths, report) = separate_with_options(input, model, output, &self.options, |e| {
            self.cancel.load(Ordering::Relaxed) || progress(e)
        })?;
        self.report = Some(report);
        Ok(paths)
    }
    fn resume(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<Vec<PathBuf>> {
        let before = self.options.resume;
        self.options.resume = true;
        let result = self.separate(input, model, output, progress);
        self.options.resume = before;
        result
    }
    fn benchmark(
        &mut self,
        input: &Path,
        model: &Path,
        output: &Path,
        progress: &mut dyn FnMut(&Event) -> bool,
    ) -> Result<SeparationReport> {
        self.separate(input, model, output, progress)?;
        Ok(self.report.clone().unwrap())
    }
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    fn metrics(&self) -> Option<&SeparationReport> {
        self.report.as_ref()
    }
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
}
pub fn capabilities() -> Capabilities {
    let h = hardware::detect();
    let mut backends = vec!["cpu_portable"];
    if h.features.avx2 && h.features.fma {
        backends.push("cpu_avx2_fma");
    }
    Capabilities {
        backends,
        models: vec![MODEL_NAME],
        modes: vec!["auto", "fast", "hq"],
        internal_threads: vec![1],
        max_workers: h.recommended_worker_count,
        gpu: false,
        resume: true,
        local_only: true,
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct CalibrationTrial {
    pub workers: usize,
    pub internal_threads: usize,
    pub processing_seconds: f64,
    pub rtf: f64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Calibration {
    #[serde(default)]
    pub profile_revision: u32,
    pub engine_revision: String,
    pub cpu: String,
    pub backend: String,
    pub duration_seconds: f64,
    pub trials: Vec<CalibrationTrial>,
    pub recommended_worker_count: usize,
    pub recommended_internal_threads: usize,
    pub recommended_mode: String,
}
/// Controlled, local full-segment neural microbenchmark. Not a real-song quality approval.
pub fn calibrate(
    model: &Path,
    root: &Path,
    mut callback: impl FnMut(usize, usize, &Event) -> bool,
) -> Result<Calibration> {
    fs::create_dir(root).map_err(|_| "Calibração precisa de pasta temporária nova")?;
    let run = (|| {
        let h = hardware::detect();
        let candidates: Vec<_> = [1, 2, 4]
            .into_iter()
            .filter(|v| *v <= h.recommended_worker_count)
            .collect();
        let input = root.join("calibration.wav");
        let frames = SEGMENT * 3;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&input, spec).map_err(|_| "Calibração sem espaço")?;
        for i in 0..frames {
            let t = i as f64 / 44100.;
            let pulse = (-18. * (t % 0.5)).exp();
            let x = (0.09 * (std::f64::consts::TAU * 83. * t).sin()
                + 0.12 * pulse * (std::f64::consts::TAU * 55. * t).sin()
                + 0.04 * (std::f64::consts::TAU * 370. * t).sin()) as f32;
            w.write_sample(x).map_err(|_| "Calibração sem espaço")?;
            w.write_sample(x * 0.91)
                .map_err(|_| "Calibração sem espaço")?;
        }
        w.finalize().map_err(|_| "Falha ao finalizar fixture")?;
        let mut trials = vec![];
        // Prewarm once so worker comparisons do not accidentally compare cold vs warm weights.
        let mut engine = CpuEngine::new(Options::default());
        engine.prepare(model)?;
        for (index, workers) in candidates.iter().enumerate() {
            // A warm workspace or another application may reduce available RAM
            // after the initial profile. Recheck before every trial and record
            // the configuration actually run, never exceed today's budget.
            let workers = (*workers).min(hardware::detect().recommended_worker_count);
            if trials
                .iter()
                .any(|t: &CalibrationTrial| t.workers == workers)
            {
                continue;
            }
            let out = root.join(format!("workers-{workers}"));
            fs::create_dir(&out).map_err(|_| "Calibração sem espaço")?;
            engine.options.workers = Some(workers);
            let r = engine.benchmark(&input, model, &out, &mut |e| {
                callback(index, candidates.len(), e)
            })?;
            trials.push(CalibrationTrial {
                workers: r.worker_count,
                internal_threads: 1,
                processing_seconds: r.processing_seconds,
                rtf: r.rtf,
            });
            let _ = fs::remove_dir_all(out);
        }
        let winner = trials
            .iter()
            .min_by(|a, b| a.processing_seconds.total_cmp(&b.processing_seconds))
            .ok_or("Sem configurações viáveis")?
            .workers;
        Ok(Calibration {
            profile_revision: hardware::PROFILE_REVISION,
            engine_revision: hardware::ENGINE_REVISION.into(),
            cpu: h.cpu,
            backend: kernel::name(kernel::resolve(kernel::KernelChoice::Auto)?).into(),
            duration_seconds: frames as f64 / 44100.,
            trials,
            recommended_worker_count: winner,
            recommended_internal_threads: 1,
            recommended_mode: "auto".into(),
        })
    })();
    let _ = fs::remove_dir_all(root);
    run
}
