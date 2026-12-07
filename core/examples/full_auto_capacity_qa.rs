//! Offline recovery/Full Auto acceptance on an existing synthetic 96-minute fixture.
//! Sources stay unchanged; reserved capacity can reproduce the old memory gate.
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Instant};
use stempilot_core::{
    audio::{self, Audio},
    full_auto as fa,
    mastering::MasterState,
    project, Result,
};
fn memory() -> serde_json::Value {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        s.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .map(|v| v * 1024)
    };
    json!({"rss_bytes":field("VmRSS:"),"peak_rss_bytes":field("VmHWM:")})
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let input = PathBuf::from(args.get(1).ok_or("synthetic project path")?);
    let out = PathBuf::from(args.get(2).ok_or("report directory")?);
    let near_budget = args.iter().any(|a| a == "--reserve-near-budget");
    std::fs::create_dir_all(&out).map_err(|_| "report folder")?;
    let (root, mut p, mut audios) = project::open(&input)?;
    if ![(8, 720.), (12, 480.)].contains(&(p.tracks.len(), p.duration())) {
        return Err("Use synthetic 8x12 or 12x8 fixture".into());
    }
    assert_eq!(p.tracks.iter().map(|t| t.duration).sum::<f64>(), 5760.);
    let original_hashes: BTreeMap<_, _> = p
        .tracks
        .iter()
        .map(|t| Ok((t.file.clone(), audio::hash(&root.join(&t.file))?)))
        .collect::<Result<_>>()?;
    let resident_pcm_bytes: usize = audios.values().map(Audio::bytes).sum();
    if near_budget {
        let extra = project::MEMORY_BUDGET
            .saturating_sub(16 * 1024 * 1024)
            .saturating_sub(resident_pcm_bytes)
            / 4;
        let first = audios.values_mut().next().unwrap();
        let mut reserved = Vec::with_capacity(first.samples.len() + extra);
        reserved.extend_from_slice(&first.samples);
        first.samples = Arc::new(reserved);
        assert!(fa::render_cancel(&p, &audios, &mut || false)
            .unwrap_err()
            .contains("Sem margem"));
    }
    // Fresh review session, keeping the existing synth fixture histories intact.
    p.mix.mastering = MasterState::default();
    p.snapshot("Synthetic Full Auto QA starting point", None);
    let mut session = fa::FullAutoSession::new("NATURAL")?;
    session.complete("preparing");
    session.complete("separating");
    session.expected_fingerprint = fa::fingerprint(&p)?;
    p.full_auto = Some(session);
    let before = p.mix.clone();
    let versions = p.versions.len();
    let mut stages = vec![];
    let mut begun = Instant::now();
    let mut last_phase = String::new();
    let overall = Instant::now();
    let memory_before = memory();
    fa::run_remaining(
        &mut p,
        &audios,
        &mut |p| {
            let f = p.full_auto.as_ref().unwrap();
            if f.phase != last_phase {
                if !last_phase.is_empty() {
                    stages.push(json!({"stage":last_phase,"seconds":begun.elapsed().as_secs_f64(),"memory":memory()}));
                }
                last_phase = f.phase.clone();
                begun = Instant::now();
                println!("stage: {} · completed: {}", f.phase, f.completed.len());
            }
            project::save(&root, p)
        },
        &mut || false,
    )?;
    let f = p.full_auto.as_ref().unwrap();
    fa::validate(f, p.sample_rate)?;
    assert_eq!(f.phase, "ready_for_review");
    assert_eq!(f.translations.len(), 5);
    assert!(f.mix_plan.is_some() && f.master_plan.is_some());
    assert_eq!(p.mix, before);
    assert_eq!(p.versions.len(), versions);
    for (file, hash) in original_hashes {
        assert_eq!(audio::hash(&root.join(file))?, hash);
    }
    let result = json!({"version":"2.0.0-beta.5","status":"TESTED_OFFLINE","platform":std::env::consts::OS,"stems":p.tracks.len(),"duration_per_stem":p.duration(),"aggregate_minutes":96,"sample_rate":p.sample_rate,"channels":2,"source_pcm_bytes":resident_pcm_bytes,"reserved_pcm_bytes":audios.values().map(Audio::bytes).sum::<usize>(),"legacy_render_gate_reproduced":near_budget,"seconds":overall.elapsed().as_secs_f64(),"memory_before":memory_before,"memory_after":memory(),"stages":stages,"completed":f.completed,"ready_for_review":true,"no_automatic_apply":true,"mix_unchanged":true,"versions_unchanged":true,"original_hashes_unchanged":true,"windows_native_qa":false,"human_listened":false});
    project::atomic_json(&out.join("full-auto-result.json"), &result)?;
    println!("{result}");
    Ok(())
}
