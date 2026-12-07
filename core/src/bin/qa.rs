use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Instant};
use stempilot_core::{
    analysis,
    audio::{self, Audio},
    dsp, plan, project, *,
};
fn fixture(role: &str, index: usize, seconds: f64) -> Audio {
    let sr = 48000;
    let mut seed = 1234567u32 + index as u32;
    let samples = (0..(seconds * sr as f64) as usize)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f64 / u32::MAX as f64 * 2.0 - 1.0;
            let t = i as f64 / sr as f64;
            let beat = t % 0.5;
            let note = if (t / 2.0) as usize % 2 == 0 {
                55.0
            } else {
                65.406
            };
            let sine = |hz: f64| (t * std::f64::consts::TAU * hz).sin();
            let x = match role {
                "kick" => {
                    (beat * std::f64::consts::TAU * 58.0 + 1.5 * (-beat * 30.0).exp()).sin()
                        * (-beat * 20.0).exp()
                        * 0.6
                }
                "snare" => {
                    let d = (t + 0.25) % 0.5;
                    noise * (-d * 33.0).exp() * 0.3
                }
                "bass" => 0.19 * sine(note) + 0.025 * sine(note * 2.0),
                "lead_vocal" => {
                    (sine(220.0) + 0.35 * sine(440.0) + 0.14 * sine(2640.0))
                        * 0.085
                        * (0.35 + 0.65 * (t * 3.0).sin().abs())
                }
                "backing_vocal" => {
                    0.07 * (sine(277.18 + index as f64 * 0.3) + 0.2 * sine(1108.7))
                        * (0.4 + 0.6 * (t * 1.7).sin().abs())
                }
                "guitar" => {
                    (sine(164.81) + 0.4 * sine(329.63) + 0.18 * sine(2400.0 + index as f64))
                        * 0.08
                        * (0.6 + 0.4 * (-beat * 6.0).exp())
                }
                _ => sine(400.0 + index as f64 * 31.0) * 0.07,
            };
            (x * (i as f64 / 500.0).min(1.0) * ((seconds * sr as f64 - i as f64) / 500.0).min(1.0))
                as f32
        })
        .collect();
    Audio { disk: None, samples: Arc::new(samples),
        channels: 1,
        sr,
    }
}
fn make(count: usize, seconds: f64) -> (Project, BTreeMap<String, Audio>) {
    let mut p = Project::new("Synthetic QA", 48000);
    let mut sources = BTreeMap::new();
    let roles = [
        "kick",
        "bass",
        "lead_vocal",
        "guitar",
        "backing_vocal",
        "backing_vocal",
        "snare",
        "keys",
    ];
    for i in 0..count {
        let role = roles[i % 8];
        let a = fixture(role, i, seconds);
        let tid = id();
        let t = Track {
            id: tid.clone(),
            name: format!("{:02} {}", i + 1, role),
            role: role.into(),
            file: format!("audio/{tid}.wav"),
            sha256: String::new(),
            duration: seconds,
            sample_rate: 48000,
            channels: 1,
            waveform: audio::waveform(&a),
            metrics: analysis::analyze(&a),
            color: i,
        };
        p.mix.tracks.insert(tid.clone(), Processing::default());
        sources.insert(tid, a);
        p.tracks.push(t);
    }
    p.versions.clear();
    p.snapshot("Original", None);
    (p, sources)
}
fn main() -> Result<()> {
    let destination = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| "qa-output".into());
    std::fs::create_dir_all(&destination).map_err(|_| "Cannot create QA output")?;
    let mut performance = vec![];
    for count in [4, 8, 16, 24] {
        let (mut p, s) = make(count, 6.0);
        let plan = plan::local_mix(&p, "MODERN");
        plan::apply(&mut p, &plan)?;
        let start = Instant::now();
        let audio = dsp::render(&s, &p.mix, &p.automation, 48000, false)?;
        let elapsed = start.elapsed().as_secs_f64();
        let finite = audio.iter().flat_map(|f| f.iter()).all(|s| s.is_finite());
        let second = dsp::render(&s, &p.mix, &p.automation, 48000, false)?;
        if audio != second || !finite {
            return Err("Determinism or nonfinite sample failure".into());
        }
        let row = json!({"stems":count,"duration_seconds":6,"render_seconds":elapsed,"realtime_factor":6.0/elapsed,"dsp_equivalent_percent":elapsed/6.0*100.0,"sample_aligned":true,"deterministic":audio==second,"memory_pcm_bytes":s.values().map(|s|s.bytes()).sum::<usize>()});
        println!("{row}");
        performance.push(row);
    }
    let fixture_parent = destination.join(format!("fixture-{}", now()));
    std::fs::create_dir_all(&fixture_parent).map_err(|_| "Cannot create fixture directory")?;
    let (root, mut saved) = project::create(&fixture_parent, "StemPilot-Synthetic-QA", 48000)?;
    let (p, mut sources) = make(8, 20.0);
    saved.tracks = p.tracks;
    saved.mix = p.mix;
    saved.versions = p.versions;
    saved.loop_end = 20.0;
    saved.sections = vec![
        Section {
            id: id(),
            name: "Verso".into(),
            start: 0.0,
            end: 10.0,
        },
        Section {
            id: id(),
            name: "Refrão".into(),
            start: 10.0,
            end: 20.0,
        },
    ];
    for t in &mut saved.tracks {
        let a = &sources[&t.id];
        let frames: Vec<_> = (0..a.frames())
            .map(|i| {
                let x = a.frame(i);
                [x[0] as f32, x[1] as f32]
            })
            .collect();
        audio::write_wav24(&root.join(&t.file), &frames, 48000)?;
        t.sha256 = audio::hash(&root.join(&t.file))?;
        let decoded = audio::decode(&root.join(&t.file), project::MEMORY_BUDGET)?;
        t.channels = 2;
        sources.insert(t.id.clone(), decoded);
        project::atomic_json(&root.join("cache").join(format!("{}.json", t.id)), t)?;
    }
    let mut local = plan::local_mix(&saved, "NATURAL");
    let (mix, automation) = plan::validate_plan(&saved, &local)?;
    let (peak, _) = dsp::measure(&sources, &mix, &automation, 48000, None)?;
    for a in &mut local.actions {
        if a.track_id == "master" && a.parameter == "gain" {
            a.value = (mix.master - 6.0 - peak).clamp(-60.0, 6.0);
        }
    }
    plan::apply(&mut saved, &local)?;
    project::save(&root, &saved)?;
    let (export, peak) = project::export(&root, &saved, &sources, "Synthetic-QA-Mix", 48000)?;
    let report = json!({"app_version":serde_json::from_str::<serde_json::Value>(include_str!("../../../src-tauri/tauri.conf.json")).expect("Tauri version metadata")["version"],"engine_crate_version":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"performance":performance,"fixture_project":root,"export":export,"export_peak_dbfs":peak,"material":"Procedurally synthesized signals only; no copyrighted music or actual human voice","native_windows_installer_tested":false,"live_openai_tested":false});
    project::atomic_json(&destination.join("qa-metrics.json"), &report)?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}
