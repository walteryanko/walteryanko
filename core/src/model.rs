use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn db(v: f64) -> f64 {
    (20.0 * v.max(1e-6).log10()).max(-120.0)
}
pub fn amp(v: f64) -> f64 {
    10f64.powf(v / 20.0)
}
pub const ROLES: &[&str] = &[
    "kick",
    "snare",
    "drums",
    "percussion",
    "bass",
    "guitar",
    "keys",
    "synth",
    "lead_vocal",
    "backing_vocal",
    "double", "double_l", "double_r", "harmony", "adlib", "whisper", "vocal_other",
    "fx",
    "other",
];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EqBand {
    pub kind: String,
    pub frequency: f64,
    pub gain: f64,
    pub q: f64,
    pub enabled: bool,
}
impl EqBand {
    pub fn new(kind: &str, f: f64) -> Self {
        Self {
            kind: kind.into(),
            frequency: f,
            gain: 0.0,
            q: 0.707,
            enabled: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Compressor {
    pub enabled: bool,
    pub threshold: f64,
    pub ratio: f64,
    pub attack: f64,
    pub release: f64,
    pub makeup: f64,
    pub mix: f64,
}
impl Default for Compressor {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold: -18.0,
            ratio: 2.5,
            attack: 15.0,
            release: 120.0,
            makeup: 0.0,
            mix: 1.0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Saturation {
    pub drive: f64,
    pub mix: f64,
    pub output: f64,
}
impl Default for Saturation {
    fn default() -> Self {
        Self {
            drive: 0.0,
            mix: 0.0,
            output: 0.0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sidechain {
    pub source: Option<String>,
    pub threshold: f64,
    pub amount: f64,
    pub attack: f64,
    pub release: f64,
}
impl Default for Sidechain {
    fn default() -> Self {
        Self {
            source: None,
            threshold: -24.0,
            amount: 0.0,
            attack: 5.0,
            release: 160.0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Processing {
    pub gain: f64,
    pub pan: f64,
    pub width: f64,
    pub mute: bool,
    pub solo: bool,
    pub eq: Vec<EqBand>,
    pub compressor: Compressor,
    pub saturation: Saturation,
    pub send: f64,
    pub sidechain: Sidechain,
}
impl Default for Processing {
    fn default() -> Self {
        Self {
            gain: 0.0,
            pan: 0.0,
            width: 1.0,
            mute: false,
            solo: false,
            eq: vec![
                EqBand::new("highpass", 80.0),
                EqBand::new("lowpass", 18000.0),
                EqBand::new("lowshelf", 160.0),
                EqBand::new("highshelf", 8000.0),
                EqBand::new("peaking", 300.0),
                EqBand::new("peaking", 1000.0),
                EqBand::new("peaking", 3000.0),
                EqBand::new("peaking", 6000.0),
            ],
            compressor: Compressor::default(),
            saturation: Saturation::default(),
            send: 0.0,
            sidechain: Sidechain::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReverbSettings {
    pub decay: f64,
    pub predelay: f64,
    pub damping: f64,
    pub wet: f64,
}
impl Default for ReverbSettings {
    fn default() -> Self {
        Self {
            decay: 1.6,
            predelay: 24.0,
            damping: 0.45,
            wet: 0.35,
        }
    }
}
pub const BUS_IDS: [&str; 4] = ["drum_bus", "vocal_bus", "music_bus", "fx_bus"];
pub fn role_bus(role: &str) -> &'static str {
    match role {
        "kick" | "snare" | "drums" | "percussion" => "drum_bus",
        "lead_vocal" | "backing_vocal" | "double" | "double_l" | "double_r" | "harmony" | "adlib" | "whisper" | "vocal_other" => "vocal_bus",
        "fx" => "fx_bus",
        _ => "music_bus",
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Bus {
    pub gain: f64,
    pub mute: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MacroOffset {
    pub track_id: String,
    pub processor: String,
    pub parameter: String,
    pub amount: f64,
}
pub fn default_buses() -> BTreeMap<String, Bus> {
    BUS_IDS
        .into_iter()
        .map(|id| (id.to_owned(), Bus::default()))
        .collect()
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Mix {
    #[serde(default)]
    pub console: crate::console::Console,
    #[serde(default)]
    pub vocal: crate::vocal::Workspace,
    pub tracks: BTreeMap<String, Processing>,
    #[serde(default = "default_buses")]
    pub buses: BTreeMap<String, Bus>,
    #[serde(default)]
    pub routing: BTreeMap<String, String>,
    /// Version-one deterministic macro positions; absent means neutral 0.5.
    #[serde(default)]
    pub macro_values: BTreeMap<String, BTreeMap<String, f64>>,
    #[serde(default)]
    pub macro_bases: BTreeMap<String, Processing>,
    #[serde(default)]
    pub macro_offsets: BTreeMap<String, Vec<MacroOffset>>,
    pub master: f64,
    #[serde(default)]
    pub mastering: crate::mastering::MasterState,
    #[serde(default)]
    pub master_target: crate::master_plan::MasterTarget,
    pub reverb: ReverbSettings,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            console: crate::console::Console::default(),
            vocal: crate::vocal::Workspace::default(),
            tracks: BTreeMap::new(),
            buses: default_buses(),
            routing: BTreeMap::new(),
            macro_values: BTreeMap::new(),
            macro_bases: BTreeMap::new(),
            macro_offsets: BTreeMap::new(),
            master: -6.0,
            mastering: crate::mastering::MasterState::default(),
            master_target: crate::master_plan::MasterTarget::default(),
            reverb: ReverbSettings::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Metrics {
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    pub active_rms_dbfs: f64,
    pub approx_loudness: f64,
    pub crest_factor: f64,
    pub dynamic_range: f64,
    pub spectral_centroid: f64,
    #[serde(default)]
    pub spectral_flatness: f64,
    pub low_energy_ratio: f64,
    pub bands: [f64; 8],
    pub stereo_width: f64,
    pub correlation: f64,
    pub transient_activity: f64,
    pub sibilance_proxy: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub role: String,
    pub file: String,
    pub sha256: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub waveform: Vec<[f32; 2]>,
    pub metrics: Metrics,
    pub color: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub track_id: String,
    pub processor: String,
    pub parameter: String,
    pub operation: String,
    pub value: f64,
    pub reason: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub source_track: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixPlan {
    pub plan_id: String,
    pub goal: String,
    pub summary: String,
    pub source: String,
    pub confidence: String,
    pub actions: Vec<Action>,
}
impl MixPlan {
    pub fn new(goal: &str) -> Self {
        Self {
            plan_id: id(),
            goal: goal.into(),
            summary: goal.into(),
            source: "LOCAL MIX".into(),
            confidence: "Medium".into(),
            actions: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub name: String,
    pub start: f64,
    pub end: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    #[serde(default)]
    pub music: Option<crate::music::MusicState>,
    #[serde(default)]
    pub tracks: Option<Vec<Track>>,
    pub id: String,
    pub name: String,
    pub at: u64,
    pub mix: Mix,
    pub automation: Vec<Action>,
    #[serde(default)]
    pub sections: Option<Vec<Section>>,
    #[serde(default)]
    pub roles: Option<BTreeMap<String, String>>,
    /// Older projects did not store this metadata per version. The current
    /// available state is retained as fallback, not reconstructed history.
    #[serde(default)]
    pub metadata_inferred: bool,
    pub plan: Option<MixPlan>,
    #[serde(default)]
    pub master_plan: Option<crate::master_plan::MasterPlan>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub who: String,
    pub text: String,
    pub at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub music: crate::music::MusicState,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub sample_rate: u32,
    pub tracks: Vec<Track>,
    pub mix: Mix,
    pub automation: Vec<Action>,
    pub sections: Vec<Section>,
    pub versions: Vec<Version>,
    pub version_index: usize,
    pub plans: Vec<MixPlan>,
    #[serde(default)]
    pub master_plans: Vec<crate::master_plan::MasterPlan>,
    #[serde(default)]
    pub master_reference: Option<MasterReference>,
    #[serde(default)]
    pub full_auto: Option<crate::full_auto::FullAutoSession>,
    #[serde(default)]
    pub feature_flags: FeatureFlags,
    pub messages: Vec<Message>,
    pub selected_track: Option<String>,
    pub loop_start: f64,
    pub loop_end: f64,
    pub modified: u64,
}
impl Project {
    pub fn new(name: &str, sr: u32) -> Self {
        let mut p = Self {
            music: crate::music::MusicState::default(),
            format_version: 3,
            id: id(),
            name: name.into(),
            sample_rate: sr,
            tracks: vec![],
            mix: Mix::default(),
            automation: vec![],
            sections: vec![],
            versions: vec![],
            version_index: 0,
            plans: vec![],
            master_plans: vec![],
            master_reference: None,
            full_auto: None,
            feature_flags: FeatureFlags::default(),
            messages: vec![],
            selected_track: None,
            loop_start: 0.0,
            loop_end: 0.0,
            modified: now(),
        };
        p.snapshot("Original", None);
        p
    }
    pub fn duration(&self) -> f64 {
        self.tracks.iter().map(|t| self.music.clips.get(&t.id).map(|clips| clips.iter().map(|c|c.start+c.length).fold(0.,f64::max)).unwrap_or(t.duration)).fold(0.0, f64::max)
    }
    pub fn snapshot(&mut self, name: &str, plan: Option<MixPlan>) {
        if !self.versions.is_empty() {
            self.versions.truncate(self.version_index + 1);
        }
        self.versions.push(Version {
            music: Some(self.music.clone()),
            tracks: Some(self.tracks.clone()),
            id: id(),
            name: name.into(),
            at: now(),
            mix: self.mix.clone(),
            automation: self.automation.clone(),
            sections: Some(self.sections.clone()),
            roles: Some(
                self.tracks
                    .iter()
                    .map(|t| (t.id.clone(), t.role.clone()))
                    .collect(),
            ),
            metadata_inferred: false,
            plan,
            master_plan: None,
        });
        self.version_index = self.versions.len() - 1;
        self.modified = now();
    }
    pub fn restore(&mut self, i: usize) -> crate::Result<()> {
        let v = self.versions.get(i).ok_or("Versão inexistente")?;
        self.mix = v.mix.clone();
        if let Some(music) = &v.music { self.music = music.clone(); }
        if let Some(tracks) = &v.tracks { self.tracks = tracks.clone(); }
        self.automation = v.automation.clone();
        if let Some(sections) = &v.sections {
            self.sections = sections.clone();
        }
        if let Some(roles) = &v.roles {
            for track in &mut self.tracks {
                if let Some(role) = roles.get(&track.id) {
                    track.role = role.clone();
                }
            }
        }
        self.version_index = i;
        self.modified = now();
        Ok(())
    }
    pub fn message(&mut self, who: &str, text: &str) {
        self.messages.push(Message {
            who: who.into(),
            text: text.into(),
            at: now(),
        });
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Masking {
    pub a: String,
    pub b: String,
    pub region: [f64; 2],
    pub severity: String,
    pub score: f64,
    pub note: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Suggestion {
    pub title: String,
    pub detail: String,
    pub confidence: String,
    pub plan: MixPlan,
}

/// Processing feature switches preserve stored parameters when disabled.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeatureFlags {
    pub mastering_v2: bool,
    pub ai_master_engineer: bool,
    pub translation_lab: bool,
    pub section_intelligence: bool,
    pub mix_doctor: bool,
}
impl Default for FeatureFlags {
    fn default() -> Self {
        Self {
            mastering_v2: true,
            ai_master_engineer: true,
            translation_lab: true,
            section_intelligence: true,
            mix_doctor: true,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MasterReference {
    pub name: String,
    pub file: String,
    pub sha256: String,
}
