//! Repeatable synthetic audio QA and long-file profiling. Not a product entry point.
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Instant};
use stempilot_core::{
    audio::Audio,
    dsp::Renderer,
    model::*,
    vocal::{self as v, analysis as va},
};
fn main() -> Result<(), String> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or("qa-output/vocal-audio".into()),
    );
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let sr = 48000u32;
    let seconds = 30usize;
    let id = "00000000-0000-4000-8000-000000000001".to_string();
    let a = Audio {
        disk: None,
        channels: 1,
        sr,
        samples: Arc::new(
            (0..sr as usize * seconds)
                .map(|i| {
                    let t = i as f64 / sr as f64;
                    let env = if t % 4. < 0.5 {
                        0.0
                    } else {
                        if (t / 4.) as usize % 2 == 0 {
                            0.035
                        } else {
                            0.12
                        }
                    };
                    let x = env
                        * ((std::f64::consts::TAU * 225. * t).sin()
                            + 0.2 * (std::f64::consts::TAU * 450. * t).sin())
                        + if t % 3. < 0.12 {
                            0.08 * (std::f64::consts::TAU * 6200. * t).sin()
                        } else {
                            0.
                        }
                        + 0.008;
                    x as f32
                })
                .collect(),
        ),
    };
    let before = va::analyze(&a, &mut || false, &mut |_, _| {})?;
    let mut state = v::State::default();
    state.cleanup = true;
    state.dc = true;
    state.noise = 2.;
    state.deess = true;
    state.threshold = -35.;
    state.reduction = 5.;
    state.pitch = true;
    state.amount = 0.35;
    state.rider = true;
    state.boost = 4.;
    state.cut = 6.;
    state.target = -24.;
    va::prepare(&mut state, &before, None)?;
    let sources = BTreeMap::from([(id.clone(), a.clone())]);
    let mut mix = Mix::default();
    mix.tracks.insert(id.clone(), Processing::default());
    mix.routing.insert(id.clone(), "vocal_bus".into());
    mix.vocal.tracks.insert(id.clone(), state);
    let clock = Instant::now();
    let mut r = Renderer::new(&sources, &mix, &[], sr)?;
    let processed: Vec<_> = (0..a.frames()).map(|_| r.next_frame()).collect();
    let render_ms = clock.elapsed().as_millis();
    if r.fault {
        return Err("DSP fault".into());
    }
    let processed_audio = Audio::from_stereo(processed.clone(), sr);
    let after = va::analyze(&processed_audio, &mut || false, &mut |_, _| {})?;
    let export = v::export::write(
        &out.join("processed-vocal.wav"),
        &sources,
        &mix,
        &[],
        sr,
        sr,
        "pcm24",
        &mut || false,
        &mut |_, _| {},
    )?;
    let mut raw = mix.clone();
    raw.vocal.tracks.clear();
    v::export::write(
        &out.join("original-vocal.wav"),
        &sources,
        &raw,
        &[],
        sr,
        sr,
        "pcm24",
        &mut || false,
        &mut |_, _| {},
    )?;
    let long = Audio {
        disk: None,
        channels: 1,
        sr,
        samples: Arc::new(
            (0..sr as usize * 120)
                .map(|i| a.samples[i % a.samples.len()])
                .collect(),
        ),
    };
    let long_analysis = va::analyze(&long, &mut || false, &mut |_, _| {})?;
    let pitch = |a: &va::Analysis| {
        let x: Vec<_> = a
            .frames
            .iter()
            .filter(|f| f.voiced && f.confidence > 0.9)
            .filter_map(|f| f.hz)
            .filter(|f| *f > 200. && *f < 250.)
            .collect();
        x.iter().sum::<f64>() / x.len().max(1) as f64
    };
    let result = serde_json::json!({"synthetic_only":true,"subjective_listening":"NOT PERFORMED","sample_rate":sr,"duration_seconds":seconds,"analysis_ms":before.elapsed_ms,"render_ms":render_ms,"pitch_before_hz":pitch(&before),"pitch_after_hz":pitch(&after),"before_loudness":before.loudness,"after_loudness":after.loudness,"rider_min_db":mix.vocal.tracks[&id].curves.iter().map(|c|c[2]).fold(0.,f64::min),"rider_max_db":mix.vocal.tracks[&id].curves.iter().map(|c|c[2]).fold(0.,f64::max),"long_file":{"duration_seconds":120,"analysis_ms":long_analysis.elapsed_ms,"frames":long_analysis.frames.len()},"export":export});
    std::fs::write(
        out.join("audio-qa.json"),
        serde_json::to_vec_pretty(&result).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    Ok(())
}
