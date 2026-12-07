use crate::{audio::Audio, Masking, Metrics, Track};
pub const BAND_EDGES: [f64; 9] = [
    20.0, 80.0, 160.0, 350.0, 1000.0, 2500.0, 5000.0, 10000.0, 22000.0,
];
/// Existing local track analysis shares the incremental measurement implementation.
pub fn analyze(a: &Audio) -> Metrics {
    let mut meter = StreamAnalysis::new(a.sr, a.channels, a.frames());
    for i in 0..a.frames() {
        meter.push_frame(a.frame(i));
    }
    meter.finish()
}
#[path = "analysis_stream.rs"]
mod stream;
pub use stream::StreamAnalysis;
pub fn masking(tracks: &[Track]) -> Vec<Masking> {
    let mut out = vec![];
    for (i, a) in tracks.iter().enumerate() {
        for b in tracks.iter().skip(i + 1) {
            let pair = [a.role.as_str(), b.role.as_str()];
            let low = (pair.contains(&"kick") || pair.contains(&"drums")) && pair.contains(&"bass");
            let vocal = pair.contains(&"lead_vocal")
                && (pair.contains(&"guitar")
                    || pair.contains(&"keys")
                    || pair.contains(&"synth")
                    || pair.contains(&"backing_vocal"));
            let snare = pair.contains(&"snare") && pair.contains(&"guitar");
            if !low && !vocal && !snare {
                continue;
            }
            let indices = if low { vec![0, 1] } else { vec![3, 4, 5] };
            let band = *indices
                .iter()
                .max_by(|&&x, &&y| {
                    (a.metrics.bands[x] * b.metrics.bands[x])
                        .total_cmp(&(a.metrics.bands[y] * b.metrics.bands[y]))
                })
                .unwrap();
            let score = (a.metrics.bands[band] * b.metrics.bands[band]).sqrt();
            if score > 0.035 {
                out.push(Masking{a:a.id.clone(),b:b.id.clone(),region:[BAND_EDGES[band],BAND_EDGES[band+1]],severity:if score>0.25{"High"}else{"Medium"}.into(),score,note:"Possível sobreposição espectral nos arquivos de origem. Não comprova mascaramento perceptivo; confirme ouvindo a mix.".into()});
            }
        }
    }
    out
}
