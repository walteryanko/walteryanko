//! Measured times, never estimates. Parallel CPU work is reported separately from wall time.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SeparationReport {
    pub duration_seconds: f64,
    pub processing_seconds: f64,
    pub rtf: f64,
    pub verify_ms: f64,
    pub decode_ms: f64,
    /// Symphonia converts packet samples to f32 during decode; not independently timed.
    pub conversion_ms: Option<f64>,
    pub resample_ms: f64,
    pub model_load_ms: f64,
    pub input_prepare_ms: f64,
    /// Sum of per-segment elapsed inference times; can exceed wall time with workers.
    pub inference_ms: f64,
    /// Bounded scheduler, inference, ordered merge and concurrent incremental write.
    #[serde(default)]
    pub pipeline_wall_ms: f64,
    pub segmentation_ms: f64,
    pub merge_ms: f64,
    pub normalization_ms: f64,
    pub write_ms: f64,
    pub stem_write_ms: [Option<f64>; 4],
    /// Optional downstream analysis, outside separation; null until explicitly timed.
    pub analysis_ms: Option<f64>,
    pub segment_count: usize,
    pub segment_frames: usize,
    pub overlap: f64,
    pub sample_rate: u32,
    pub worker_count: usize,
    pub internal_threads: usize,
    pub model: String,
    pub backend: String,
    pub mode: String,
    pub model_warm: bool,
    pub pcm_cache_reused: bool,
    pub pcm_cache_write_ms: f64,
    pub resumed_segments: usize,
    pub segment_cache_ms: f64,
    pub silent_input: bool,
}
