use std::{collections::BTreeMap, time::Instant};
use stempilot_core::{audio::Audio, dsp::Renderer, Mix, Processing};
fn main() {
    let sr = 48000;
    let frames = sr as usize * 2;
    let active = std::env::args().any(|a| a == "--active");
    let mut results = Vec::new();
    for count in [2, 16, 32] {
        let mut sources = BTreeMap::new();
        let mut mix = Mix::default();
        for i in 0..count {
            let id = format!("00000000-0000-4000-8000-{i:012}");
            sources.insert(
                id.clone(),
                Audio::from_stereo(
                    (0..frames)
                        .map(|n| {
                            let x = ((n as f64 * (110. + i as f64 * 13.) / sr as f64)
                                * std::f64::consts::TAU)
                                .sin() as f32
                                * 0.01;
                            [x, x]
                        })
                        .collect(),
                    sr,
                ),
            );
            mix.tracks.insert(id, Processing::default());
        }
        if active {
            use stempilot_core::console::*;
            mix.console.buses.insert(
                "bus:bench".into(),
                BusStrip {
                    gain_db: -3.,
                    ..Default::default()
                },
            );
            for id in sources.keys() {
                mix.console.channels.insert(
                    id.clone(),
                    Channel {
                        output: Some("bus:bench".into()),
                        sends: vec![Send {
                            target: "fx_bus".into(),
                            level_db: -18.,
                            pre_fader: true,
                            enabled: true,
                        }],
                        lanes: vec![Lane {
                            parameter: "fader_db".into(),
                            enabled: true,
                            points: vec![
                                Point {
                                    time: 0.,
                                    value: -12.,
                                },
                                Point {
                                    time: 2.,
                                    value: 0.,
                                },
                            ],
                        }],
                        ..Default::default()
                    },
                );
            }
        }
        let mut times = Vec::new();
        let mut construct = Vec::new();
        let mut checksum = 0.;
        for _ in 0..5 {
            let start = Instant::now();
            let mut renderer = Renderer::new(&sources, &mix, &[], sr).unwrap();
            construct.push(start.elapsed().as_secs_f64());
            let start = Instant::now();
            for _ in 0..frames {
                checksum += std::hint::black_box(renderer.next_frame())[0] as f64;
            }
            times.push(start.elapsed().as_secs_f64());
        }
        results.push(serde_json::json!({"tracks":count,"frames":frames,"construct_seconds":construct,"render_seconds":times,"checksum":checksum}));
    }
    println!(
        "{}",
        serde_json::json!({"console_active":active,"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"sample_rate":sr,"runs":results})
    );
}
