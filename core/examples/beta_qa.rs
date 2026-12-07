//! Deterministic synthetic QA. No hardware or listening certification.
use serde_json::json;
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};
use stempilot_core::{audio::Audio, *};
fn make(count: usize, seconds: usize) -> (Project, BTreeMap<String, Audio>, f64) {
    let mut p = Project::new("Session 2 synthetic QA", 48000);
    let mut a = BTreeMap::new();
    let mut analysis_seconds = 0.;
    for i in 0..count {
        let tid = id();
        let role = ["kick", "bass", "lead_vocal", "guitar"][i % 4];
        let mut rng = 0x1234567u32 + i as u32;
        let samples = (0..seconds * 48000)
            .map(|n| {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let t = n as f64 / 48000.;
                let frequency = [62., 83., 330., 660.][i % 4] + i as f64 * 0.13;
                let envelope = 0.25 + 0.75 * (-(t % 0.5) * 12.).exp();
                (0.025 * (std::f64::consts::TAU * frequency * t).sin() * envelope
                    + (rng as f64 / u32::MAX as f64 - 0.5) * 0.0005) as f32
            })
            .collect();
        let audio = Audio { disk: None, samples: Arc::new(samples),
            channels: 1,
            sr: 48000,
        };
        let start = Instant::now();
        let metrics = analysis::analyze(&audio);
        analysis_seconds += start.elapsed().as_secs_f64();
        p.tracks.push(Track {
            id: tid.clone(),
            name: format!("{role} {i}"),
            role: role.into(),
            file: format!("audio/{tid}.wav"),
            sha256: String::new(),
            duration: seconds as f64,
            sample_rate: 48000,
            channels: 1,
            waveform: vec![],
            metrics,
            color: i,
        });
        p.mix.tracks.insert(tid.clone(), Processing::default());
        a.insert(tid, audio);
    }
    project::sync_routing(&mut p);
    p.snapshot("Synthetic original", None);
    (p, a, analysis_seconds)
}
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
    let out = Path::new(args.get(1).ok_or("output required")?);
    std::fs::create_dir_all(out).map_err(|_| "output unavailable")?;
    if args.get(2).is_some_and(|s| s == "exports") {
        let (mut p, a, _) = make(4, 6);
        p.mix.master = -6.;
        p.mix.mastering.enabled = true;
        p.mix.mastering.input_trim.enabled = true;
        p.mix.mastering.input_trim.gain = -6.;
        let mut results = vec![];
        for sr in [44100, 48000] {
            for format in ["pcm16", "pcm24", "float32"] {
                for mode in ["master", "pre_master", "instrumental"] {
                    let options = master_export::ExportOptions {
                        name: format!("{sr}-{format}-{mode}"),
                        sample_rate: sr,
                        format: format.into(),
                        dither: format != "float32",
                        mode: mode.into(),
                    };
                    let (file, report, metrics) = master_export::export(out, &p, &a, &options)?;
                    results.push(json!({"file":file.file_name().unwrap().to_string_lossy(),"report":report.file_name().unwrap().to_string_lossy(),"metrics":metrics}));
                }
            }
        }
        project::atomic_json(&out.join("exports-matrix.json"), &results)?;
    } else {
        let count: usize = args.get(2).ok_or("count")?.parse().map_err(|_| "count")?;
        let seconds: usize = args
            .get(3)
            .ok_or("seconds")?
            .parse()
            .map_err(|_| "seconds")?;
        if ![4, 8, 16, 24].contains(&count) || ![180, 360, 600].contains(&seconds) {
            return Err("unsupported benchmark".into());
        }
        let start = Instant::now();
        let (mut p, a, analysis_seconds) = make(count, seconds);
        let setup_seconds = start.elapsed().as_secs_f64();
        let plan = plan::local_mix(&p, "NATURAL");
        plan::apply(&mut p, &plan)?;
        let mp = master_plan::preset_plan(&p.mix.mastering, "Warm", 48000)?;
        p.mix.mastering = master_plan::validate_plan(&p.mix.mastering, &mp, 48000)?;
        let pcm = a.values().map(Audio::bytes).sum::<usize>();
        let required = pcm + master_export::working_buffer_bytes(&a, 48000, 48000);
        let mut row = json!({"platform":std::env::consts::OS,"stems":count,"channels_per_stem":1,"duration_seconds":seconds,"sample_rate":48000,"source_pcm_bytes":pcm,"budget_bytes":project::MEMORY_BUDGET,"working_bytes":required,"analysis_seconds":analysis_seconds,"setup_seconds":setup_seconds,"windows_audio_device_tested":false});
        if required > project::MEMORY_BUDGET {
            row["status"] = json!("BLOCKED_BY_DOCUMENTED_MEMORY_BUDGET");
        } else {
            let start = Instant::now();
            let frames = master_export::render_mix(&p, &a, "master")?;
            row["render_seconds"] = json!(start.elapsed().as_secs_f64());
            let start = Instant::now();
            let metrics = loudness::analyze_stereo(&frames, 48000)?;
            row["meter_seconds"] = json!(start.elapsed().as_secs_f64());
            row["output_frames"] = json!(frames.len());
            row["finite"] = json!(frames.iter().flatten().all(|s| s.is_finite()));
            row["true_peak_dbtp"] = json!(metrics.true_peak_dbtp);
            let temp = out.join(format!("benchmark-{count}-{seconds}.wav"));
            let start = Instant::now();
            master_export::write_wav(&temp, &frames, 48000, "pcm24", true)?;
            row["wav_write_seconds"] = json!(start.elapsed().as_secs_f64());
            std::fs::remove_file(temp).map_err(|_| "remove temp")?;
            row["status"] = json!("TESTED_OFFLINE");
        }
        row["memory"] = memory();
        project::atomic_json(&out.join(format!("benchmark-{count}-{seconds}.json")), &row)?;
        println!("{row}");
    }
    Ok(())
}
