//! Editable symbolic music. Light instruments render offline through the real
//! StemPilot audio graph. No neural models or sample packs are loaded.
use crate::{
    audio::{self, Audio},
    id, Project, Result, Track,
};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub const INSTRUMENTS: &[&str] = &["piano", "bass", "drums", "lead", "pad", "pluck", "strings"];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub id: String,
    pub beat: f64,
    pub length: f64,
    pub pitch: u8,
    pub velocity: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Controller {
    pub beat: f64,
    pub channel: u8,
    pub kind: String,
    pub value: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MidiTrack {
    pub id: String,
    pub name: String,
    pub instrument: String,
    pub notes: Vec<Note>,
    #[serde(default)]
    pub controllers: Vec<Controller>,
    #[serde(default)]
    pub frozen: bool,
    #[serde(default)]
    pub locked: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AudioClip {
    pub id: String,
    pub start: f64,
    pub offset: f64,
    pub length: f64,
    pub gain: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    #[serde(default)]
    pub muted: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MusicState {
    pub schema: u32,
    pub profile: String,
    pub bpm: f64,
    pub meter: String,
    pub center: u8,
    pub collection: String,
    pub seed: u64,
    pub midi: Vec<MidiTrack>,
    pub clips: BTreeMap<String, Vec<AudioClip>>,
    pub dna_path: Option<String>,
    pub dna_sha256: Option<String>,
    pub generation_receipt: Option<serde_json::Value>,
    pub neural_mode: String,
    pub neural_server: String,
    pub neural_history: Vec<serde_json::Value>,
    pub metronome: bool,
}
impl Default for MusicState {
    fn default() -> Self {
        Self {
            schema: 1,
            profile: "YCS_LOW_RESOURCE_8GB".into(),
            bpm: 136.,
            meter: "4/4".into(),
            center: 2,
            collection: "AEOLIAN".into(),
            seed: 42,
            midi: vec![],
            clips: BTreeMap::new(),
            dna_path: None,
            dna_sha256: None,
            generation_receipt: None,
            neural_mode: "Disabled".into(),
            neural_server: String::new(),
            neural_history: vec![],
            metronome: false,
        }
    }
}
pub fn validate(m: &MusicState) -> Result<()> {
    if m.schema != 1
        || !m.bpm.is_finite()
        || !(30. ..=240.).contains(&m.bpm)
        || m.center > 11
        || m.midi.len() > 24
    {
        return Err("Configuração musical inválida".into());
    }
    if !["2/4", "3/4", "4/4", "6/8", "7/8", "5/4"].contains(&m.meter.as_str()) {
        return Err("Métrica inválida".into());
    }
    let mut ids = std::collections::HashSet::new();
    for t in &m.midi {
        if !ids.insert(&t.id)
            || !INSTRUMENTS.contains(&t.instrument.as_str())
            || t.notes.len() > 32000
        {
            return Err("Instrumento MIDI inválido".into());
        }
        for n in &t.notes {
            if !n.beat.is_finite()
                || !n.length.is_finite()
                || n.beat < 0.
                || n.beat > 4096.
                || n.length <= 0.
                || n.length > 256.
                || n.pitch > 127
                || n.velocity == 0
                || n.velocity > 127
            {
                return Err("Nota MIDI inválida".into());
            }
        }
        for c in &t.controllers {
            if !c.beat.is_finite()
                || c.beat < 0.
                || c.beat > 4096.
                || c.channel > 15
                || !["bend", "sustain", "program"].contains(&c.kind.as_str())
            {
                return Err("Controlador MIDI inválido".into());
            }
        }
    }
    for cs in m.clips.values() {
        if cs.len() > 2048 {
            return Err("Clips demais".into());
        }
        for c in cs {
            if [c.start, c.offset, c.length, c.gain, c.fade_in, c.fade_out]
                .iter()
                .any(|v| !v.is_finite())
                || c.start < 0.
                || c.offset < 0.
                || c.length <= 0.
                || c.start + c.length > 1800.
                || c.fade_in < 0.
                || c.fade_out < 0.
                || !(-60. ..=12.).contains(&c.gain)
            {
                return Err("Clip inválido".into());
            }
        }
    }
    if ![
        "Disabled",
        "Manual Import",
        "External Local Server",
        "Remote GPU Service",
    ]
    .contains(&m.neural_mode.as_str())
    {
        return Err("Provedor neural inválido".into());
    }
    Ok(())
}

/// Event-scheduled voices; rendered one frame at a time into a bounded WAV writer.
pub struct Synth {
    sr: u32,
    position: usize,
    notes: Vec<(usize, usize, Note)>,
    next: usize,
    active: Vec<(usize, usize, Note)>,
    instrument: String,
    controllers: Vec<Controller>,
    next_cc: usize,
    bend: f64,
}
impl Synth {
    pub fn new(t: &MidiTrack, bpm: f64, sr: u32) -> Self {
        let mut notes: Vec<_> = t
            .notes
            .iter()
            .cloned()
            .map(|n| {
                let a = (n.beat * 60. / bpm * sr as f64).round() as usize;
                let mut end = (n.beat + n.length) * 60. / bpm;
                // Hold a note until the first sustain-off following its note-off.
                let off = n.beat + n.length;
                let sustain = t
                    .controllers
                    .iter()
                    .filter(|c| c.kind == "sustain" && c.beat <= off)
                    .max_by(|a, b| a.beat.total_cmp(&b.beat))
                    .map(|c| c.value >= 64)
                    .unwrap_or(false);
                if sustain {
                    if let Some(c) = t
                        .controllers
                        .iter()
                        .filter(|c| c.kind == "sustain" && c.beat > off && c.value < 64)
                        .min_by(|a, b| a.beat.total_cmp(&b.beat))
                    {
                        end = c.beat * 60. / bpm;
                    }
                }
                (a, (end * sr as f64).round() as usize, n)
            })
            .collect();
        notes.sort_by_key(|x| x.0);
        let mut controllers = t.controllers.clone();
        controllers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        Self {
            sr,
            position: 0,
            notes,
            next: 0,
            active: Vec::with_capacity(64),
            instrument: t.instrument.clone(),
            controllers,
            next_cc: 0,
            bend: 0.,
        }
    }
    pub fn frames(&self) -> usize {
        self.notes.iter().map(|x| x.1).max().unwrap_or(0) + self.sr as usize / 2
    }
    pub fn next(&mut self, bpm: f64) -> [f32; 2] {
        while self.next_cc < self.controllers.len()
            && self.controllers[self.next_cc].beat * 60. / bpm * self.sr as f64
                <= self.position as f64
        {
            let c = &self.controllers[self.next_cc];
            if c.kind == "bend" {
                self.bend = c.value as f64 / 8192. * 2.;
            }
            self.next_cc += 1;
        }
        while self.next < self.notes.len() && self.notes[self.next].0 <= self.position {
            self.active.push(self.notes[self.next].clone());
            self.next += 1;
        }
        let rel = if self.instrument == "pad" || self.instrument == "strings" {
            0.4
        } else {
            0.12
        };
        self.active
            .retain(|(_, b, _)| self.position < *b + (rel * self.sr as f64) as usize);
        let mut value = 0.;
        for (a, b, n) in &self.active {
            let time = (self.position - *a) as f64 / self.sr as f64;
            let len = (*b - *a) as f64 / self.sr as f64;
            let freq = 440. * 2f64.powf((n.pitch as f64 - 69. + self.bend) / 12.);
            let ph = std::f64::consts::TAU * freq * time;
            let attack = match self.instrument.as_str() {
                "pad" => 0.15,
                "strings" => 0.08,
                _ => 0.004,
            };
            let release = if time > len {
                (1. - (time - len) / rel).max(0.)
            } else {
                1.
            };
            let env = (time / attack).min(1.) * release;
            let s = match self.instrument.as_str() {
                "drums" => {
                    let mut k = (self.position as u64)
                        .wrapping_add(n.pitch as u64 * 10007)
                        .wrapping_mul(6364136223846793005);
                    k ^= k >> 17;
                    let noise = ((k & 65535) as f64 / 32768. - 1.) * 0.7;
                    match n.pitch {
                        35 | 36 => {
                            (std::f64::consts::TAU
                                * (48. * time + 110. / 35. * (1. - (-35. * time).exp())))
                            .sin()
                                * (-14. * time).exp()
                        }
                        38 | 40 => {
                            noise * (-24. * time).exp()
                                + 0.25
                                    * (std::f64::consts::TAU * 180. * time).sin()
                                    * (-25. * time).exp()
                        }
                        _ => noise * (-if n.pitch == 46 { 16. } else { 70. } * time).exp(),
                    }
                }
                "piano" => {
                    (ph + (2. * ph).sin() * (-3. * time).exp() * 1.5).sin() * (-1.8 * time).exp()
                        + 0.18 * (3. * ph).sin() * (-5. * time).exp()
                }
                "bass" => 0.85 * ph.sin() + 0.2 * (2. * ph).sin() + 0.08 * (3. * ph).sin(),
                "pluck" => {
                    (ph + 0.8 * (2. * ph).sin() * (-8. * time).exp()).sin() * (-6. * time).exp()
                }
                "pad" => {
                    0.55 * ph.sin()
                        + 0.22 * (ph * 1.002).sin()
                        + 0.15 * (ph * 0.998).sin()
                        + 0.07 * (2. * ph).sin()
                }
                "strings" | "lead" => {
                    (1..=8)
                        .filter(|h| freq * (*h as f64) < self.sr as f64 * 0.45)
                        .map(|h| (ph * h as f64).sin() / (h as f64).powf(1.4))
                        .sum::<f64>()
                        * 0.6
                }
                _ => 0.,
            };
            value += s * env * n.velocity as f64 / 127. * 0.16;
        }
        self.position += 1;
        let out = value.tanh() as f32;
        [out, out]
    }
}
pub fn publish_float_wav(
    path: &Path,
    sr: u32,
    frames: usize,
    mut next: impl FnMut() -> [f32; 2],
) -> Result<()> {
    let temp = path.with_extension(format!("{}.part", id()));
    // Keep the original writable handle. On Windows sync_all calls
    // FlushFileBuffers, which rejects a handle opened only for reading.
    // Do not enter cleanup unless this invocation owns the temporary file.
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("Não foi possível criar áudio temporário: {e}"))?;
    let result = (|| {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: sr,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut file = file;
        let mut w = hound::WavWriter::new(std::io::BufWriter::new(&mut file), spec)
            .map_err(|e| e.to_string())?;
        for _ in 0..frames {
            for x in next() {
                if !x.is_finite() {
                    return Err("Síntese inválida".into());
                }
                w.write_sample(x).map_err(|e| e.to_string())?;
            }
        }
        w.finalize()
            .map_err(|e| format!("Não foi possível finalizar áudio temporário: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Não foi possível sincronizar áudio temporário: {e}"))?;
        // No writer or file handle remains open during publication/cleanup.
        drop(file);
        fs::rename(&temp, path)
            .map_err(|e| format!("Não foi possível publicar áudio gerado: {e}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod publication_tests {
    use super::*;

    #[test]
    fn published_wav_is_complete_and_handles_are_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synth ação with spaces.wav");
        publish_float_wav(&path, 48000, 1024, || [0.25, -0.25]).unwrap();
        {
            let mut reader = hound::WavReader::open(&path).unwrap();
            assert_eq!(reader.duration(), 1024);
            assert_eq!(reader.spec().sample_rate, 48000);
            assert_eq!(reader.spec().sample_format, hound::SampleFormat::Float);
            let samples: Vec<f32> = reader.samples().map(|sample| sample.unwrap()).collect();
            assert_eq!(samples.len(), 2048);
            assert!(samples.chunks_exact(2).all(|s| s == [0.25, -0.25]));
        }
        let renamed = dir.path().join("renamed.wav");
        fs::rename(&path, &renamed).unwrap();
        fs::remove_file(&renamed).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        dir.close().unwrap();
    }

    #[test]
    fn failed_synthesis_preserves_previous_audio_and_removes_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stable.wav");
        publish_float_wav(&path, 48000, 16, || [0.125, 0.125]).unwrap();
        let before = fs::read(&path).unwrap();
        let mut emitted = 0;
        let result = publish_float_wav(&path, 48000, 16, || {
            emitted += 1;
            if emitted == 8 {
                [f32::NAN, 0.0]
            } else {
                [0.5, 0.5]
            }
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        dir.close().unwrap();
    }

    #[test]
    fn failed_publication_releases_handles_and_removes_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("destination.wav");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("preserve.txt"), b"original").unwrap();
        assert!(publish_float_wav(&path, 48000, 16, || [0.5, 0.5]).is_err());
        assert_eq!(fs::read(path.join("preserve.txt")).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        dir.close().unwrap();
    }
}
pub fn materialize_midi(
    root: &Path,
    p: &mut Project,
    sources: &mut BTreeMap<String, Audio>,
) -> Result<()> {
    validate(&p.music)?;
    if p.tracks.len()
        + p.music
            .midi
            .iter()
            .filter(|m| !p.tracks.iter().any(|t| t.id == m.id))
            .count()
        > 24
    {
        return Err("Perfil de 8 GB permite até 24 pistas".into());
    }
    for t in p.music.midi.clone() {
        let mut synth = Synth::new(&t, p.music.bpm, p.sample_rate);
        let frames = synth.frames();
        let bpm = p.music.bpm;
        let encoded =
            serde_json::to_vec(&(t.clone(), bpm, p.sample_rate)).map_err(|e| e.to_string())?;
        use sha2::{Digest, Sha256};
        let hash = format!("{:x}", Sha256::digest(&encoded));
        let file = root.join("audio").join(format!("midi-{}-{hash}.wav", t.id));
        if !file.exists() {
            publish_float_wav(&file, p.sample_rate, frames, || synth.next(bpm))?;
        }
        let sh = audio::hash(&file)?;
        let (a, _) = crate::pcm_cache::load(root, &file, &sh, p.sample_rate)?;
        let track = Track {
            id: t.id.clone(),
            name: t.name.clone(),
            role: match t.instrument.as_str() {
                "bass" => "bass",
                "drums" => "drums",
                _ => "keys",
            }
            .into(),
            file: format!("audio/{}", file.file_name().unwrap().to_string_lossy()),
            sha256: sh,
            duration: a.duration(),
            sample_rate: p.sample_rate,
            channels: 2,
            waveform: audio::waveform(&a),
            metrics: crate::analysis::analyze(&a),
            color: p.tracks.len(),
        };
        if let Some(old) = p.tracks.iter_mut().find(|x| x.id == t.id) {
            *old = track;
        } else {
            p.tracks.push(track);
        }
        p.mix.tracks.entry(t.id.clone()).or_default();
        sources.insert(t.id.clone(), a);
    }
    crate::project::sync_routing(p);
    Ok(())
}
pub fn materialize_clips(
    root: &Path,
    p: &mut Project,
    sources: &mut BTreeMap<String, Audio>,
) -> Result<()> {
    validate(&p.music)?;
    for (tid, clips) in &p.music.clips {
        if p.music.midi.iter().any(|t| &t.id == tid) {
            continue;
        }
        let t = p
            .tracks
            .iter()
            .find(|t| &t.id == tid)
            .ok_or("Pista do clip desapareceu")?;
        let source = crate::project::safe_audio(root, &t.file)?;
        let (a, _) = crate::pcm_cache::load(root, &source, &t.sha256, p.sample_rate)?;
        if clips
            .iter()
            .any(|c| c.offset + c.length > a.duration() + 0.001)
        {
            return Err("Recorte excede o áudio original".into());
        }
        let frames = (clips.iter().map(|c| c.start + c.length).fold(0., f64::max)
            * p.sample_rate as f64)
            .ceil() as usize;
        if frames == 0 {
            sources.remove(tid);
            continue;
        }
        use sha2::{Digest, Sha256};
        let hash = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(clips, &t.sha256, p.sample_rate)).map_err(|e| e.to_string())?
            )
        );
        let out = root.join("cache").join(format!("clips-{hash}.wav"));
        let mut pos = 0;
        if !out.exists() {
            publish_float_wav(&out, p.sample_rate, frames, || {
                let time = pos as f64 / p.sample_rate as f64;
                pos += 1;
                let mut f = [0f32; 2];
                for c in clips {
                    let x = time - c.start;
                    if !c.muted && x >= 0. && x < c.length {
                        let at = ((c.offset + x) * p.sample_rate as f64).round() as usize;
                        let sample = a.frame(at);
                        let env = if c.fade_in > 0. {
                            (x / c.fade_in).min(1.)
                        } else {
                            1.
                        } * if c.fade_out > 0. {
                            ((c.length - x) / c.fade_out).min(1.)
                        } else {
                            1.
                        };
                        for ch in 0..2 {
                            f[ch] += (sample[ch] * env * crate::amp(c.gain)) as f32;
                        }
                    }
                }
                f
            })?;
        }
        let h = audio::hash(&out)?;
        sources.insert(
            tid.clone(),
            crate::pcm_cache::load(root, &out, &h, p.sample_rate)?.0,
        );
    }
    Ok(())
}
pub fn import_midi(path: &Path, m: &mut MusicState) -> Result<Vec<MidiTrack>> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("MIDI excede 16 MiB".into());
    }
    let smf = Smf::parse(&bytes).map_err(|e| format!("MIDI inválido: {e}"))?;
    let ppq = match smf.header.timing {
        Timing::Metrical(v) => v.as_int() as f64,
        _ => return Err("MIDI SMPTE não suportado".into()),
    };
    let mut out = vec![];
    for events in &smf.tracks {
        let mut beat = 0.;
        let mut t = MidiTrack {
            id: id(),
            name: format!("MIDI {}", out.len() + 1),
            instrument: "piano".into(),
            notes: vec![],
            controllers: vec![],
            frozen: false,
            locked: false,
        };
        let mut active = BTreeMap::new();
        for e in events {
            beat += e.delta.as_int() as f64 / ppq;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(v)) => {
                    if beat == 0. {
                        m.bpm = 60_000_000. / v.as_int() as f64;
                    } else {
                        return Err(
                            "Mapa com mudanças de tempo exige edição prévia para tempo fixo".into(),
                        );
                    }
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, _, _)) => {
                    if beat == 0. {
                        m.meter = format!("{n}/{}", 2u32.pow(d as u32));
                    }
                }
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                    t.name = String::from_utf8_lossy(n).chars().take(80).collect()
                }
                TrackEventKind::Midi { channel, message } => match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        if channel.as_int() == 9 {
                            t.instrument = "drums".into();
                        }
                        active.insert((channel.as_int(), key.as_int()), (beat, vel.as_int()));
                    }
                    MidiMessage::NoteOff { key, .. } | MidiMessage::NoteOn { key, .. } => {
                        if let Some((a, v)) = active.remove(&(channel.as_int(), key.as_int())) {
                            if beat > a {
                                t.notes.push(Note {
                                    id: id(),
                                    beat: a,
                                    length: beat - a,
                                    pitch: key.as_int(),
                                    velocity: v,
                                });
                            }
                        }
                    }
                    MidiMessage::PitchBend { bend } => t.controllers.push(Controller {
                        beat,
                        channel: channel.as_int(),
                        kind: "bend".into(),
                        value: bend.as_int() as i32,
                    }),
                    MidiMessage::Controller { controller, value } if controller.as_int() == 64 => {
                        t.controllers.push(Controller {
                            beat,
                            channel: channel.as_int(),
                            kind: "sustain".into(),
                            value: value.as_int() as i32,
                        })
                    }
                    MidiMessage::ProgramChange { program } => {
                        t.controllers.push(Controller {
                            beat,
                            channel: channel.as_int(),
                            kind: "program".into(),
                            value: program.as_int() as i32,
                        });
                        if beat == 0. {
                            t.instrument = match program.as_int() {
                                32..=39 => "bass",
                                40..=51 => "strings",
                                80..=87 => "lead",
                                88..=95 => "pad",
                                24..=31 => "pluck",
                                _ => "piano",
                            }
                            .into();
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if !active.is_empty() {
            return Err("MIDI contém notas sem Note Off".into());
        }
        if !t.notes.is_empty() {
            out.push(t);
        }
    }
    if out.is_empty() {
        return Err("MIDI não contém notas".into());
    }
    Ok(out)
}
pub fn export_midi(path: &Path, m: &MusicState) -> Result<()> {
    validate(m)?;
    let ppq = 960.;
    let denom = m
        .meter
        .split('/')
        .last()
        .and_then(|x| x.parse::<u8>().ok())
        .unwrap_or(4);
    let num = m
        .meter
        .split('/')
        .next()
        .and_then(|x| x.parse::<u8>().ok())
        .unwrap_or(4);
    let mut tracks = vec![vec![
        TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(((60_000_000. / m.bpm) as u32).into())),
        },
        TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(MetaMessage::TimeSignature(num, denom.ilog2() as u8, 24, 8)),
        },
        TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        },
    ]];
    for (i, t) in m.midi.iter().enumerate() {
        let ch = if t.instrument == "drums" {
            9
        } else {
            (i % 15 + if i % 15 >= 9 { 1 } else { 0 }) as u8
        };
        let mut es = vec![(
            0u32,
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(t.name.as_bytes())),
        )];
        let prog = match t.instrument.as_str() {
            "bass" => 33,
            "strings" => 48,
            "lead" => 80,
            "pad" => 89,
            "pluck" => 24,
            _ => 0,
        };
        es.push((
            0,
            1,
            TrackEventKind::Midi {
                channel: ch.into(),
                message: MidiMessage::ProgramChange {
                    program: prog.into(),
                },
            },
        ));
        for n in &t.notes {
            es.push((
                (n.beat * ppq).round() as u32,
                3,
                TrackEventKind::Midi {
                    channel: ch.into(),
                    message: MidiMessage::NoteOn {
                        key: n.pitch.into(),
                        vel: n.velocity.into(),
                    },
                },
            ));
            es.push((
                ((n.beat + n.length) * ppq).round() as u32,
                2,
                TrackEventKind::Midi {
                    channel: ch.into(),
                    message: MidiMessage::NoteOff {
                        key: n.pitch.into(),
                        vel: 0.into(),
                    },
                },
            ));
        }
        for c in &t.controllers {
            let msg = match c.kind.as_str() {
                "bend" => MidiMessage::PitchBend {
                    bend: midly::PitchBend(((c.value + 8192).clamp(0, 16383) as u16).into()),
                },
                "sustain" => MidiMessage::Controller {
                    controller: 64.into(),
                    value: (c.value.clamp(0, 127) as u8).into(),
                },
                "program" => MidiMessage::ProgramChange {
                    program: (c.value.clamp(0, 127) as u8).into(),
                },
                _ => continue,
            };
            es.push((
                (c.beat * ppq).round() as u32,
                1,
                TrackEventKind::Midi {
                    channel: ch.into(),
                    message: msg,
                },
            ));
        }
        es.sort_by_key(|e| (e.0, e.1));
        let mut at = 0;
        let mut events = vec![];
        for (tick, _, kind) in es {
            events.push(TrackEvent {
                delta: (tick - at).into(),
                kind,
            });
            at = tick;
        }
        events.push(TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        tracks.push(events);
    }
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(960.into())),
        tracks,
    };
    let mut bytes = vec![];
    smf.write_std(&mut bytes).map_err(|e| e.to_string())?;
    let temp = path.with_extension("midi-part");
    let mut f = fs::File::create(&temp).map_err(|e| e.to_string())?;
    f.write_all(&bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    drop(f);
    fs::rename(temp, path).map_err(|e| e.to_string())
}

/// Commit a captured source at the cursor as one undoable, non-destructive edit.
/// File import/cache work happens before publishing either project or audio state.
pub fn import_recording(root: &std::path::Path, project: &mut crate::Project,
    sources: &mut std::collections::BTreeMap<String, crate::audio::Audio>,
    path: &std::path::Path, start: f64) -> crate::Result<String> {
    if !start.is_finite() || !(0.0..1800.0).contains(&start) {
        return Err("Posição de gravação inválida".into());
    }
    let mut next = project.clone();
    let mut next_sources = sources.clone();
    crate::project::import(root, &mut next, &mut next_sources, &[path.to_path_buf()])?;
    let track = next.tracks.iter().find(|t| !project.tracks.iter().any(|old| old.id == t.id))
        .ok_or("Take não importado; áudio capturado permanece no cache")?;
    if start + track.duration > 1800.0 {
        return Err("Take excede o fim da timeline; arquivo capturado preservado".into());
    }
    let tid = track.id.clone();
    let end = start + track.duration;
    next.music.clips.insert(tid.clone(), vec![AudioClip {id:crate::id(), start, offset:0.,
        length:track.duration, gain:0., fade_in:0., fade_out:0., muted:false}]);
    materialize_clips(root, &mut next, &mut next_sources)?;
    next.versions = project.versions.clone();
    next.version_index = project.version_index;
    next.loop_start = project.loop_start;
    next.loop_end = project.loop_end.max(end);
    next.snapshot("Gravação no cursor", None);
    *project = next;
    *sources = next_sources;
    Ok(tid)
}
