//! Conservative allocations, not a claim to measure process RSS/OS file cache.
use crate::{audio::Audio, Project};
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Serialize)]
pub struct Budget {
    pub source_pcm_bytes: usize,
    pub source_windows_bytes: usize,
    pub waveform_bytes: usize,
    pub worker_allowance_bytes: usize,
    pub estimated_managed_bytes: usize,
    pub limit_bytes: usize,
    pub disk_backed_tracks: usize,
    pub aggregate_minutes: f64,
    pub scope: &'static str,
}
pub fn budget(p: &Project, sources: &BTreeMap<String, Audio>) -> Budget {
    let source_windows_bytes = sources.values().map(Audio::bytes).sum::<usize>();
    let waveform_bytes = p.tracks.iter().map(|t| t.waveform.capacity()*8).sum::<usize>();
    // Source cursors: session, current+crossfade renderers, one analysis/export.
    let worker_allowance_bytes = source_windows_bytes.saturating_mul(4) + 64*1024*1024;
    Budget { source_pcm_bytes: sources.values().map(Audio::pcm_bytes).sum(), source_windows_bytes, waveform_bytes, worker_allowance_bytes,
        estimated_managed_bytes: source_windows_bytes + waveform_bytes + worker_allowance_bytes,
        limit_bytes: 512*1024*1024, disk_backed_tracks: sources.values().filter(|a| a.disk.is_some()).count(),
        aggregate_minutes: p.tracks.iter().map(|t| t.duration).sum::<f64>()/60.,
        scope: "Estimated PCM windows, waveforms and worker allowance; excludes UI, OS file cache and neural model" }
}

/// Reserve session, A/B render cursors and one background job before import/open.
/// A duration-independent bound; disk-backed audio is never promoted to full PCM.
pub fn ensure_track_capacity(count: usize) -> crate::Result<()> {
    let estimate = count.saturating_mul(crate::pcm_cache::WINDOW_FRAMES * 8 * 5 + 1200 * 8).saturating_add(64*1024*1024);
    if estimate > 512*1024*1024 { return Err("Quantidade de stems excede o orçamento de workers (512 MiB); duração não é o limitador.".into()); }
    Ok(())
}
