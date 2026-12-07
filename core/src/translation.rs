//! Monitoring-only approximations. Never included in project/export DSP state.
use crate::{dsp::Biquad, EqBand, Result};
pub const PRESETS: &[&str] = &[
    "bypass",
    "mono",
    "phone",
    "laptop",
    "small_speaker",
    "cheap_earbuds",
    "club",
];
pub struct TranslationMonitor {
    mono: bool,
    filters: Vec<Biquad>,
    enabled: bool,
}
impl TranslationMonitor {
    pub fn new(preset: &str, sr: u32) -> Result<Self> {
        if !PRESETS.contains(&preset) {
            return Err(
                "Preview de tradução não suportado; codecs não são simulados nesta versão".into(),
            );
        }
        let (mono, low, high) = match preset {
            "mono" => (true, 0.0, 0.0),
            "phone" => (true, 350.0, 5500.0),
            "laptop" => (true, 180.0, 11000.0),
            "small_speaker" => (false, 140.0, 13000.0),
            "cheap_earbuds" => (false, 90.0, 12000.0),
            "club" => (false, 25.0, 180.0),
            _ => (false, 0.0, 0.0),
        };
        let filters = [("highpass", low), ("lowpass", high)]
            .into_iter()
            .filter(|(_, f)| *f > 0.0)
            .map(|(kind, f)| {
                let mut eq = EqBand::new(kind, f);
                eq.enabled = true;
                Biquad::new(&eq, sr)
            })
            .collect();
        Ok(Self {
            mono,
            filters,
            enabled: preset != "bypass",
        })
    }
    pub fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.enabled {
            return frame;
        }
        let mut f = frame.map(f64::from);
        if self.mono {
            let mono = (f[0] + f[1]) * 0.5;
            f.fill(mono);
        }
        for filter in &mut self.filters {
            f = filter.process(f);
        }
        f.map(|v| v as f32)
    }
}
