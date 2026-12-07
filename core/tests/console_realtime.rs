//! Counts allocator calls only on this test's render thread, after preparation.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    collections::BTreeMap,
};
use stempilot_core::{audio::Audio, console::*, dsp::Renderer, Mix, Processing};
thread_local! {static COUNT: Cell<Option<usize>> = const { Cell::new(None) };}
struct Allocator;
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        System.dealloc(p, layout)
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, n: usize) -> *mut u8 {
        COUNT.with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
        System.realloc(p, layout, n)
    }
}
#[global_allocator]
static ALLOC: Allocator = Allocator;
#[test]
fn prepared_console_render_is_allocation_free_with_deep_graph_and_curves() {
    let tid = "00000000-0000-4000-8000-000000000001".to_owned();
    let mut m = Mix::default();
    m.tracks.insert(tid.clone(), Processing::default());
    for i in 0..32 {
        m.console.buses.insert(
            format!("bus:{i}"),
            BusStrip {
                output: if i == 31 {
                    "master".into()
                } else {
                    format!("bus:{}", i + 1)
                },
                gain_db: -0.1,
                ..Default::default()
            },
        );
    }
    m.console.channels.insert(
        tid.clone(),
        Channel {
            output: Some("bus:0".into()),
            lanes: vec![Lane {
                parameter: "pan".into(),
                enabled: true,
                points: vec![
                    Point {
                        time: 0.,
                        value: -1.,
                    },
                    Point {
                        time: 1.,
                        value: 1.,
                    },
                ],
            }],
            ..Default::default()
        },
    );
    let sources = BTreeMap::from([(tid, Audio::from_stereo(vec![[0.01, 0.01]; 4800], 48000))]);
    let mut r = Renderer::new(&sources, &m, &[], 48000).unwrap();
    COUNT.with(|c| c.set(Some(0)));
    let mut sum = 0.;
    for _ in 0..4800 {
        sum += r.next_frame()[0];
    }
    let allocations = COUNT.with(|c| c.replace(None).unwrap());
    assert_eq!(allocations, 0);
    assert!(sum > 0.);
}
