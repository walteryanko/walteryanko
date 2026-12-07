//! Real import/save/reopen/seek/master/export capacity acceptance, synthetic only.
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, time::Instant};
use stempilot_core::{audio::Audio, *};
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
    let out = PathBuf::from(args.get(1).ok_or("output required")?);
    let count: usize = args.get(2).ok_or("count")?.parse().map_err(|_| "count")?;
    let seconds: usize = args
        .get(3)
        .ok_or("seconds")?
        .parse()
        .map_err(|_| "seconds")?;
    if ![(8, 720), (12, 480)].contains(&(count, seconds)) {
        return Err("Use 8 720 ou 12 480".into());
    }
    std::fs::create_dir_all(&out).map_err(|_| "output")?;
    let inputs = out.join("inputs");
    std::fs::create_dir_all(&inputs).map_err(|_| "inputs")?;
    let sr = 48000;
    let frames = seconds * sr as usize;
    let mut paths = vec![];
    let mut hashes = vec![];
    let start = Instant::now();
    for i in 0..count {
        let file = inputs.join(format!("stem-{i}.wav"));
        if !args.iter().any(|a| a == "--reuse-fixtures") {
        let mut w = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 2,
                sample_rate: sr,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .map_err(|_| "fixture writer")?;
        let table: Vec<i16> = (0..1024)
            .map(|n| (100.0 * (std::f64::consts::TAU * (n + i * 7) as f64 / 1024.0).sin()) as i16)
            .collect();
        for n in 0..frames {
            // Unique stereo stems; final samples are nonzero to detect truncation.
            let l = if n >= frames - 128 {
                80 + i as i16
            } else {
                table[n % 1024]
            };
            w.write_sample(l).map_err(|_| "write fixture")?;
            w.write_sample(l / 2).map_err(|_| "write fixture")?;
        }
        w.finalize().map_err(|_| "finalize fixture")?;
        }
        hashes.push(audio::hash(&file)?);
        paths.push(file);
    }
    let fixture_seconds = start.elapsed().as_secs_f64();
    let (root, mut p) = project::create(&out, "capacity", sr)?;
    let mut audios = BTreeMap::new();
    let start = Instant::now();
    project::import(&root, &mut p, &mut audios, &paths)?;
    let import_seconds = start.elapsed().as_secs_f64();
    assert_eq!(p.tracks.len(), count);
    assert_eq!(p.tracks.iter().map(|t| t.duration).sum::<f64>(), 5760.0);
    assert_eq!(p.duration(), seconds as f64);
    let source_pcm_bytes: usize = audios.values().map(Audio::pcm_bytes).sum();
    assert_eq!(source_pcm_bytes, count * frames * 8);
    let render_budget = master_export::render_buffer_bytes(&audios, sr);
    let export_budget = master_export::working_buffer_bytes(&audios, sr, sr);
    let near_budget = args.iter().any(|a| a == "--reserve-near-budget");
    if near_budget {
        let extra = (project::MEMORY_BUDGET
            - master_export::streaming_working_buffer_bytes()
            - audios.values().map(Audio::bytes).sum::<usize>())
            / 4;
        let first = audios.values_mut().next().unwrap();
        let mut reserved = Vec::with_capacity(first.samples.len() + extra);
        reserved.extend_from_slice(&first.samples);
        first.samples = std::sync::Arc::new(reserved);
    }
    let source_reserved_bytes: usize = audios.values().map(Audio::bytes).sum();
    let legacy_export_would_be_blocked =
        source_reserved_bytes + export_budget + 256 * 1024 * 1024 > project::MEMORY_BUDGET;
    if near_budget {
        assert!(legacy_export_would_be_blocked);
    }

    let mut original = dsp::Renderer::new(&audios, &p.mix, &p.automation, sr)?;
    original.seek(frames - 128);
    let expected = original.next_frame();
    assert!(expected.iter().all(|s| s.is_finite() && s.abs() > 0.00001));
    drop(original);
    // A real master gain change; snapshot, undo, redo use the project's history.
    let before = p.mix.clone();
    p.mix.mastering.enabled = true;
    p.mix.mastering.input_trim.enabled = true;
    p.mix.mastering.input_trim.gain = -6.0;
    p.snapshot("Capacity master", None);
    let applied = p.mix.clone();
    p.restore(p.version_index - 1)?;
    assert_eq!(p.mix, before);
    p.restore(p.version_index + 1)?;
    assert_eq!(p.mix, applied);
    let mut processed = dsp::Renderer::new(&audios, &p.mix, &p.automation, sr)?;
    processed.seek(frames - 128);
    let changed = processed.next_frame();
    let ratio = changed[0] as f64 / expected[0] as f64;
    assert!((ratio - 10f64.powf(-6.0 / 20.0)).abs() < 0.0001);
    drop(processed);
    let analysis_memory_before = memory();
    let start = Instant::now();
    let (stream_metrics, _) = master_analysis::measure(&p, &audios, "master", &mut || false)?;
    let master_analysis_seconds = start.elapsed().as_secs_f64();
    let analysis_memory_after = memory();
    assert_eq!(stream_metrics.duration_seconds, seconds as f64);
    let export_memory_before = memory();
    let start = Instant::now();
    let (wav, report, metrics) = master_export::export(
        &root,
        &p,
        &audios,
        &master_export::ExportOptions {
            name: "capacity-master".into(),
            sample_rate: sr,
            format: "pcm24".into(),
            dither: true,
            mode: "master".into(),
        },
    )?;
    let export_seconds = start.elapsed().as_secs_f64();
    let export_memory_after = memory();
    assert_eq!(metrics.metrics.duration_seconds, seconds as f64);
    assert!(
        (stream_metrics.integrated_lufs.unwrap() - metrics.metrics.integrated_lufs.unwrap()).abs()
            < 0.05
    );
    project::save(&root, &p)?;
    drop(audios); // Reopen measures one resident project, not two copies.
    let start = Instant::now();
    let (_, reopened, loaded) = project::open(&root)?;
    let reopen_seconds = start.elapsed().as_secs_f64();
    assert_eq!(reopened.mix, p.mix);
    assert_eq!(loaded.len(), count);
    for (path, hash) in paths.iter().zip(hashes) {
        assert_eq!(audio::hash(path)?, hash);
    }
    let row = json!({"status":"TESTED_OFFLINE","platform":std::env::consts::OS,"stems":count,"channels":2,"sample_rate":sr,"seconds_per_stem":seconds,"aggregate_minutes":96,"timeline_seconds":seconds,"source_pcm_bytes":source_pcm_bytes,"source_reserved_bytes":source_reserved_bytes,"export_working_allowance":master_export::streaming_working_buffer_bytes(),"legacy_export_would_be_blocked":legacy_export_would_be_blocked,"export_memory_before":export_memory_before,"export_memory_after":export_memory_after,"render_buffer_budget":render_budget,"export_buffer_budget":export_budget,"fixture_seconds":fixture_seconds,"import_seconds":import_seconds,"export_seconds":export_seconds,"master_analysis_seconds":master_analysis_seconds,"analysis_memory_before":analysis_memory_before,"analysis_memory_after":analysis_memory_after,"stream_metrics":stream_metrics,"reopen_seconds":reopen_seconds,"memory":memory(),"original_unchanged":true,"seek_end_nonzero":true,"master_gain_ratio":ratio,"history_restored":true,"export":wav,"master_report":report,"windows_native_qa":false});
    project::atomic_json(&out.join("capacity-result.json"), &row)?;
    println!("{row}");
    Ok(())
}
