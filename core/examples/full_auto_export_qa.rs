//! Explicit QA review/apply/export, separate from production Full Auto.
use serde_json::json;
use std::{path::PathBuf, time::Instant};
use stempilot_core::{full_auto as fa, master_analysis, master_export, project, Result};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let input = PathBuf::from(args.get(1).ok_or("synthetic reviewed project")?);
    let out = PathBuf::from(args.get(2).ok_or("report folder")?);
    let (root, mut p, a) = project::open(&input)?;
    if p.tracks.len() != 12 || p.duration() != 480. {
        return Err("Use authorized synthetic 12x8 fixture only".into());
    }
    assert_eq!(p.full_auto.as_ref().unwrap().phase, "ready_for_review");
    let before = master_analysis::measure(&p, &a, "master", &mut || false)?.0;
    let candidate = fa::candidate(&p, true)?;
    let expected = master_analysis::measure(&candidate, &a, "master", &mut || false)?.0;
    // Explicit QA decisions. Not part of run_remaining / product automation.
    fa::apply(&mut p, "mix")?;
    fa::apply(&mut p, "master")?;
    assert_eq!(p.mix, candidate.mix);
    let start = Instant::now();
    let (wav, report, r) = master_export::export(
        &root,
        &p,
        &a,
        &master_export::ExportOptions {
            name: "beta5-full-auto-reviewed".into(),
            sample_rate: 48000,
            format: "pcm24".into(),
            dither: true,
            mode: "master".into(),
        },
    )?;
    assert!((r.metrics.integrated_lufs.unwrap() - expected.integrated_lufs.unwrap()).abs() < 0.05);
    assert!((r.metrics.true_peak_dbtp.unwrap() - expected.true_peak_dbtp.unwrap()).abs() < 0.25);
    assert!((r.metrics.integrated_lufs.unwrap() - before.integrated_lufs.unwrap()).abs() > 0.25);
    project::save(&root, &p)?;
    let (_, reopened, _) = project::open(&root)?;
    assert_eq!(reopened.mix, p.mix);
    let spec = hound::WavReader::open(&wav)
        .map_err(|_| "independent WAV read")?
        .spec();
    assert_eq!(
        (spec.channels, spec.sample_rate, spec.bits_per_sample),
        (2, 48000, 24)
    );
    std::fs::create_dir_all(&out).map_err(|_| "report folder")?;
    let summary = json!({"status":"TESTED_OFFLINE","platform":std::env::consts::OS,"version":"2.0.0-beta.5","stems":12,"aggregate_minutes":96,"export_seconds":start.elapsed().as_secs_f64(),"wav":wav.file_name().unwrap().to_string_lossy(),"report":report.file_name().unwrap().to_string_lossy(),"original_mix_lufs":before.integrated_lufs,"proposal_lufs":expected.integrated_lufs,"written_lufs":r.metrics.integrated_lufs,"proposal_true_peak":expected.true_peak_dbtp,"written_true_peak":r.metrics.true_peak_dbtp,"frames":r.metrics.frames,"duration":r.metrics.duration_seconds,"file_sha256":r.file_sha256,"reopened_mix_matches":true,"qa_apply_was_explicit":true,"production_full_auto_still_review_only":true,"windows_native_qa":false});
    project::atomic_json(&out.join("reviewed-export-result.json"), &summary)?;
    println!("{summary}");
    Ok(())
}
