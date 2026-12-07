use crate::{
    model::{Compressor, EqBand},
    Result,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GainModule {
    pub enabled: bool,
    pub gain: f64,
}
impl Default for GainModule {
    fn default() -> Self {
        Self {
            enabled: false,
            gain: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterEq {
    pub enabled: bool,
    pub bands: Vec<EqBand>,
}
impl Default for MasterEq {
    fn default() -> Self {
        Self {
            enabled: false,
            bands: vec![
                EqBand::new("highpass", 25.0),
                EqBand::new("lowpass", 18000.0),
                EqBand::new("lowshelf", 120.0),
                EqBand::new("highshelf", 9000.0),
                EqBand::new("peaking", 250.0),
                EqBand::new("peaking", 1000.0),
                EqBand::new("peaking", 3500.0),
                EqBand::new("peaking", 7000.0),
            ],
        }
    }
}

/// Downward dynamic bell. `range` is the maximum positive amount of attenuation
/// in dB, not a static EQ gain. The linked detector listens to this band only.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DynamicEqBand {
    pub enabled: bool,
    pub frequency: f64,
    pub q: f64,
    pub threshold: f64,
    pub range: f64,
    pub attack: f64,
    pub release: f64,
}
impl DynamicEqBand {
    fn at(frequency: f64) -> Self {
        Self {
            enabled: false,
            frequency,
            q: 1.0,
            threshold: -18.0,
            range: 3.0,
            attack: 10.0,
            release: 120.0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DynamicEq {
    pub enabled: bool,
    pub bands: Vec<DynamicEqBand>,
}
impl Default for DynamicEq {
    fn default() -> Self {
        Self {
            enabled: false,
            bands: vec![
                DynamicEqBand::at(120.0),
                DynamicEqBand::at(3200.0),
                DynamicEqBand::at(7500.0),
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterImaging {
    pub enabled: bool,
    pub low_width: f64,
    pub mid_width: f64,
    pub high_width: f64,
    pub low_split_hz: f64,
    pub high_split_hz: f64,
    pub mono_low_enabled: bool,
    pub mono_low_hz: f64,
}
impl Default for MasterImaging {
    fn default() -> Self {
        Self {
            enabled: false,
            low_width: 1.0,
            mid_width: 1.0,
            high_width: 1.0,
            low_split_hz: 120.0,
            high_split_hz: 4000.0,
            mono_low_enabled: false,
            mono_low_hz: 100.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterSaturation {
    pub enabled: bool,
    pub drive: f64,
    pub mix: f64,
    pub output: f64,
}
impl Default for MasterSaturation {
    fn default() -> Self {
        Self {
            enabled: false,
            drive: 0.0,
            mix: 0.0,
            output: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterClipper {
    pub enabled: bool,
    pub threshold: f64,
    pub ceiling: f64,
    pub softness: f64,
}
impl Default for MasterClipper {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold: -1.0,
            ceiling: -1.0,
            softness: 0.5,
        }
    }
}

/// Experimental 4x intersample-aware, stereo-linked lookahead limiter. The
/// detection FIR is oversampled; audio stays at the project sample rate.
/// This is not a certified true-peak brickwall. Export must measure actual dBTP.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MasterLimiter {
    pub enabled: bool,
    pub input_gain: f64,
    pub ceiling: f64,
    pub release: f64,
    pub lookahead: f64,
}
impl Default for MasterLimiter {
    fn default() -> Self {
        Self {
            enabled: false,
            input_gain: 0.0,
            ceiling: -1.0,
            release: 120.0,
            lookahead: 5.0,
        }
    }
}

/// Single project-owned source of truth. All legacy defaults are bypassed.
/// Dither is deliberately an export setting, never an always-on DSP module.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct MasterState {
    pub enabled: bool,
    pub input_trim: GainModule,
    pub eq: MasterEq,
    pub dynamic_eq: DynamicEq,
    pub compressor: Compressor,
    pub imaging: MasterImaging,
    pub saturation: MasterSaturation,
    pub clipper: MasterClipper,
    pub limiter: MasterLimiter,
    /// Applied before the limiter so positive output trim cannot invalidate its
    /// ceiling. When the limiter is off this is simply the final gain stage.
    pub output: GainModule,
}

fn range(name: &str, value: f64, lo: f64, hi: f64) -> Result<()> {
    if !value.is_finite() || value < lo || value > hi {
        Err(format!("Master: {name} deve estar entre {lo} e {hi}"))
    } else {
        Ok(())
    }
}

/// Strict rejection, including disabled-module parameters. Nothing is clamped,
/// guessed, or partially applied. Fixed band counts simplify durable contracts.
pub fn validate_state(s: &MasterState, sr: u32) -> Result<()> {
    if !(8000..=192000).contains(&sr) {
        return Err("Master: sample rate não suportado".into());
    }
    range("input_trim.gain", s.input_trim.gain, -24.0, 24.0)?;
    range("output.gain", s.output.gain, -24.0, 12.0)?;
    if s.eq.bands.len() != 8 {
        return Err("Master EQ exige exatamente 8 bandas".into());
    }
    const EQ_KINDS: [&str; 8] = [
        "highpass",
        "lowpass",
        "lowshelf",
        "highshelf",
        "peaking",
        "peaking",
        "peaking",
        "peaking",
    ];
    for (index, b) in s.eq.bands.iter().enumerate() {
        if b.kind != EQ_KINDS[index] {
            return Err("Master EQ: tipo de banda inválido para este slot".into());
        }
        range("eq.frequency", b.frequency, 20.0, 20000.0)?;
        if b.enabled && b.frequency > sr as f64 * 0.475 {
            return Err("Master EQ: frequência próxima/acima de Nyquist".into());
        }
        range("eq.gain", b.gain, -12.0, 12.0)?;
        range("eq.q", b.q, 0.2, 12.0)?;
    }
    if s.dynamic_eq.bands.len() != 3 {
        return Err("Dynamic EQ exige exatamente 3 bandas".into());
    }
    for b in &s.dynamic_eq.bands {
        range("dynamic_eq.frequency", b.frequency, 20.0, 20000.0)?;
        if b.enabled && b.frequency > sr as f64 * 0.475 {
            return Err("Dynamic EQ: frequência próxima/acima de Nyquist".into());
        }
        range("dynamic_eq.q", b.q, 0.2, 12.0)?;
        range("dynamic_eq.threshold", b.threshold, -60.0, 0.0)?;
        range("dynamic_eq.range", b.range, 0.0, 12.0)?;
        range("dynamic_eq.attack", b.attack, 0.1, 200.0)?;
        range("dynamic_eq.release", b.release, 5.0, 2000.0)?;
    }
    let c = &s.compressor;
    range("compressor.threshold", c.threshold, -60.0, 0.0)?;
    range("compressor.ratio", c.ratio, 1.0, 10.0)?;
    range("compressor.attack", c.attack, 0.1, 200.0)?;
    range("compressor.release", c.release, 5.0, 2000.0)?;
    range("compressor.makeup", c.makeup, -12.0, 12.0)?;
    range("compressor.mix", c.mix, 0.0, 1.0)?;
    let i = &s.imaging;
    range("imaging.low_width", i.low_width, 0.0, 2.0)?;
    range("imaging.mid_width", i.mid_width, 0.0, 2.0)?;
    range("imaging.high_width", i.high_width, 0.0, 2.0)?;
    range("imaging.low_split_hz", i.low_split_hz, 40.0, 500.0)?;
    range("imaging.high_split_hz", i.high_split_hz, 1000.0, 12000.0)?;
    range("imaging.mono_low_hz", i.mono_low_hz, 30.0, 300.0)?;
    range("saturation.drive", s.saturation.drive, 0.0, 12.0)?;
    range("saturation.mix", s.saturation.mix, 0.0, 1.0)?;
    range("saturation.output", s.saturation.output, -12.0, 0.0)?;
    range("clipper.threshold", s.clipper.threshold, -18.0, 0.0)?;
    range("clipper.ceiling", s.clipper.ceiling, -12.0, 0.0)?;
    range("clipper.softness", s.clipper.softness, 0.0, 1.0)?;
    range("limiter.input_gain", s.limiter.input_gain, 0.0, 18.0)?;
    range("limiter.ceiling", s.limiter.ceiling, -12.0, -0.1)?;
    range("limiter.release", s.limiter.release, 10.0, 2000.0)?;
    range("limiter.lookahead", s.limiter.lookahead, 1.0, 10.0)?;
    Ok(())
}
