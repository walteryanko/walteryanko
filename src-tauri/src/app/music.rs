//! Fixed typed commands only. Symbolic generation runs in a child process,
//! audio rendering runs in the existing background engine, never the callback.
use super::*;
use std::process::{Command, Stdio};
use stempilot_core::music::{self as engine, MidiTrack, Note};

fn worker(shared: &Shared, request: Value) -> Result<Value> {
    let root = if shared.resources.join("composer/worker.py").is_file() {
        shared.resources.clone()
    } else if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    } else {
        return Err("Compositor ausente no pacote instalado; reinstale o pacote completo".into());
    };
    let python = if cfg!(windows) {
        root.join("runtime/python/python.exe")
    } else {
        PathBuf::from("python3")
    };
    if cfg!(windows) && !python.exists() {
        return Err("Runtime de composição ausente; instale o pacote completo".into());
    }
    let mut cmd = Command::new(python);
    cmd.arg("-I")
        .arg(root.join("composer/worker.py"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Compositor não abriu: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("Entrada do compositor ausente")?
        .write_all(&serde_json::to_vec(&request).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.stdout.len() > 8 * 1024 * 1024 {
        return Err("Resposta do compositor excede o limite".into());
    }
    let v: Value = serde_json::from_slice(&output.stdout).map_err(|_| {
        format!(
            "Resposta inválida do compositor: {}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(200)
                .collect::<String>()
        )
    })?;
    if v["ok"] != true {
        return Err(v["error"].as_str().unwrap_or("Falha composicional").into());
    }
    Ok(v["result"].clone())
}
fn refresh(shared: &Shared, s: &mut Session, name: &str) -> Result<Value> {
    engine::materialize_midi(&s.root, &mut s.project, &mut s.audios)?;
    engine::materialize_clips(&s.root, &mut s.project, &mut s.audios)?;
    s.project.snapshot(name, None);
    persist(shared, s)?;
    Ok(session_json(s))
}
pub(super) fn restore_audio(s: &mut Session) -> Result<()> {
    let mut sources = BTreeMap::new();
    for t in &s.project.tracks {
        let path = project::safe_audio(&s.root, &t.file)?;
        let (a, _) =
            stempilot_core::pcm_cache::load(&s.root, &path, &t.sha256, s.project.sample_rate)?;
        sources.insert(t.id.clone(), a);
    }
    s.audios = sources;
    engine::materialize_clips(&s.root, &mut s.project, &mut s.audios)?;
    Ok(())
}
pub(super) fn handle(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    if shared.separation.is_busy() {return Err("Aguarde ou cancele a separação antes de editar".into());}
    if op == "music_record_devices" {
        return super::record::devices();
    }
    if op == "music_record_start" {
        return super::record::start(shared, data);
    }
    if op == "music_record_stop" {
        return super::record::stop(shared);
    }
    if op == "music_neural_submit" || op == "music_neural_poll" || op == "music_neural_fetch" {
        return super::neural::handle(shared, op, data);
    }
    let _job = shared.jobs.begin(op)?;
    // Heavy music work pauses transport and is disallowed during live recording.
    if shared.recorder.lock().map_err(error)?.is_some() {
        return Err("Encerre a gravação antes de editar ou analisar".into());
    }
    let mut guard = shared.session.lock().map_err(error)?;
    let s = guard.as_mut().ok_or("Crie um projeto")?;
    let before = s.project.clone();
    let before_audio = s.audios.clone();
    shared.player.send(Control::Pause);
    let result = (|| match op {
        "music_export_encoded" => super::encoded::export(shared, s, &data),
        "music_config" => {
            let m = &mut s.project.music;
            if let Some(v) = data["bpm"].as_f64() {
                m.bpm = v;
            }
            if let Some(v) = data["center"].as_u64() {
                m.center = u8::try_from(v).map_err(|_| "Centro inválido")?;
            }
            if let Some(v) = data["meter"].as_str() {
                m.meter = v.into();
            }
            if let Some(v) = data["collection"].as_str() {
                m.collection = v.into();
            }
            if let Some(v) = data["seed"].as_u64() {
                m.seed = v;
            }
            if let Some(v) = data["metronome"].as_bool() {
                m.metronome = v;
            }
            return refresh(shared, s, "Tempo / tonalidade / métrica");
        }
        "music_add_track" => {
            let instrument = required_str(&data, "instrument")?;
            s.project.music.midi.push(MidiTrack {
                id: id(),
                name: data["name"]
                    .as_str()
                    .unwrap_or(instrument)
                    .chars()
                    .take(80)
                    .collect(),
                instrument: instrument.into(),
                notes: vec![],
                controllers: vec![],
                frozen: false,
                locked: false,
            });
            return refresh(shared, s, "Nova pista MIDI");
        }
        "music_set_track" => {
            let tid = required_str(&data, "id")?;
            let t = s
                .project
                .music
                .midi
                .iter_mut()
                .find(|t| t.id == tid)
                .ok_or("Pista MIDI inexistente")?;
            if let Some(v) = data["frozen"].as_bool() {
                t.frozen = v;
            }
            if let Some(v) = data["locked"].as_bool() {
                t.locked = v;
            }
            if data.get("notes").is_some() {
                if t.locked || t.frozen {
                    return Err("Desbloqueie ou descongele a pista para editar".into());
                }
                t.notes =
                    serde_json::from_value(data["notes"].clone()).map_err(|_| "Notas inválidas")?;
            }
            if let Some(v) = data["instrument"].as_str() {
                if t.frozen {
                    return Err("Descongele antes de trocar o instrumento".into());
                }
                t.instrument = v.into();
            }
            return refresh(shared, s, "Edição MIDI");
        }
        "music_import_midi" => {
            let path = Path::new(required_str(&data, "path")?);
            let tracks = engine::import_midi(path, &mut s.project.music)?;
            s.project.music.midi.extend(tracks);
            return refresh(shared, s, "Importação MIDI");
        }
        "music_export_midi" => {
            let dir = project::private_dir(&s.root, "exports")?;
            let path = dir.join(format!(
                "{}-{}.mid",
                project::safe_name(&s.project.name),
                id()
            ));
            engine::export_midi(&path, &s.project.music)?;
            return Ok(json!({"path":path.to_string_lossy()}));
        }
        "music_load_dna" => {
            let path = required_str(&data, "path")?;
            let r = worker(shared, json!({"op":"verify","dna_path":path}))?;
            s.project.music.dna_path = Some(path.into());
            s.project.music.dna_sha256 = r["sha256"].as_str().map(str::to_owned);
            s.project.snapshot("Golden carregado somente leitura", None);
            persist(shared, s)?;
            return Ok(session_json(s));
        }
        "music_compose" => {
            let m = &s.project.music;
            let mut intent = json!({"bars":data["bars"].as_u64().unwrap_or(16),"bpm":m.bpm,"meter":m.meter,"center":m.center,"seed":m.seed,"ensemble":data["ensemble"].as_str().unwrap_or("polyphony"),"mode":data["mode"].as_str().unwrap_or("piece"),"fidelity":data["fidelity"].as_f64().unwrap_or(0.75),"novelty":data["novelty"].as_f64().unwrap_or(0.3)});
            if m.dna_path.is_none() && data["independent"].as_bool() != Some(true) {
                return Err(
                    "Carregue o Golden ou escolha composição independente explicitamente".into(),
                );
            }
            let source = data["track_id"]
                .as_str()
                .and_then(|tid| m.midi.iter().find(|t| t.id == tid))
                .map(|t| json!(t.notes));
            if let Some(v) = data["density"].as_f64() {
                intent["density"] = json!(v);
            }
            let r = worker(
                shared,
                json!({"op":"compose","intent":intent,"collection":m.collection,"dna_path":m.dna_path,"independent":data["independent"].as_bool()==Some(true),"source":source}),
            )?;
            let mut tracks: Vec<MidiTrack> = serde_json::from_value(r["tracks"].clone())
                .map_err(|_| "Tracks do PCM inválidas")?;
            for t in &mut tracks {
                t.id = id();
                for n in &mut t.notes {
                    n.id = id();
                }
            }
            s.project.music.midi.extend(tracks);
            s.project.music.generation_receipt = Some(r["receipt"].clone());
            return refresh(shared, s, "Composição PCM / notas editáveis");
        }
        "music_set_clips" => {
            let tid = required_str(&data, "id")?.to_owned();
            let clips =
                serde_json::from_value(data["clips"].clone()).map_err(|_| "Clips inválidos")?;
            s.project.music.clips.insert(tid, clips);
            return refresh(shared, s, "Arranjo / recorte / fades");
        }
        "music_agent_propose" => {
            let text = required_str(&data, "text")?.to_lowercase();
            let mut tracks = vec![];
            let beats = data["bars"].as_u64().unwrap_or(16).clamp(1, 64) * 4;
            if text.contains("psytrance") || text.contains("bateria") || text.contains("drum") {
                let mut t = MidiTrack {
                    id: id(),
                    name: "Bateria · agente simbólico".into(),
                    instrument: "drums".into(),
                    notes: vec![],
                    controllers: vec![],
                    frozen: false,
                    locked: false,
                };
                for b in 0..beats {
                    t.notes.push(Note {
                        id: id(),
                        beat: b as f64,
                        length: 0.2,
                        pitch: 36,
                        velocity: 105,
                    });
                    t.notes.push(Note {
                        id: id(),
                        beat: b as f64 + 0.5,
                        length: 0.12,
                        pitch: 42,
                        velocity: 65,
                    });
                    if b % 4 == 1 || b % 4 == 3 {
                        t.notes.push(Note {
                            id: id(),
                            beat: b as f64,
                            length: 0.15,
                            pitch: 38,
                            velocity: 82,
                        });
                    }
                }
                tracks.push(t);
            }
            if text.contains("baixo") || text.contains("bass") || text.contains("psytrance") {
                let mut t = MidiTrack {
                    id: id(),
                    name: "Baixo offbeat · agente simbólico".into(),
                    instrument: "bass".into(),
                    notes: vec![],
                    controllers: vec![],
                    frozen: false,
                    locked: false,
                };
                let existing = s.project.music.midi.iter().find(|t| t.instrument == "bass");
                for b in 0..beats {
                    let pitch = existing
                        .and_then(|t| {
                            t.notes
                                .iter()
                                .filter(|n| n.beat <= b as f64 && n.beat + n.length > b as f64)
                                .min_by_key(|n| n.pitch)
                                .map(|n| n.pitch)
                        })
                        .unwrap_or(36 + s.project.music.center);
                    t.notes.push(Note {
                        id: id(),
                        beat: b as f64 + 0.5,
                        length: 0.28,
                        pitch,
                        velocity: 89,
                    });
                }
                tracks.push(t);
            }
            if tracks.is_empty() {
                return Err("Comando ainda não reconhecido. Experimente criar bateria psytrance ou baixo offbeat. Para progressão ou variação, use o PCM e as ferramentas do piano roll.".into());
            }
            let plan = json!({"id":id(),"revision":s.revision,"summary":"Adicionar pistas editáveis; nenhuma pista existente será removida","text":text,"tracks":tracks});
            project::atomic_json(&s.root.join("cache/music-agent-proposal.json"), &plan)?;
            return Ok(plan);
        }
        "music_agent_apply" => {
            let path = s.root.join("cache/music-agent-proposal.json");
            let proposal: Value =
                serde_json::from_slice(&fs::read(&path).map_err(|_| "Proposta ausente")?)
                    .map_err(|_| "Proposta corrompida")?;
            if proposal["revision"].as_u64() != Some(s.revision) || proposal["id"] != data["id"] {
                return Err("Projeto mudou; gere uma nova proposta".into());
            }
            let ts: Vec<MidiTrack> = serde_json::from_value(proposal["tracks"].clone())
                .map_err(|_| "Proposta inválida")?;
            s.project.music.midi.extend(ts);
            let v = refresh(shared, s, "Agente musical aprovado")?;
            let _ = fs::remove_file(path);
            return Ok(v);
        }
        "music_neural_config" => {
            s.project.music.neural_mode = required_str(&data, "mode")?.into();
            s.project.music.neural_server = data["server"].as_str().unwrap_or("").into();
            if s.project.music.neural_mode == "Remote GPU Service" && data["consent"] != true {
                return Err("Autorize explicitamente o servidor externo configurado".into());
            }
            engine::validate(&s.project.music)?;
            s.project.snapshot("Provedor neural opcional", None);
            persist(shared, s)?;
            return Ok(session_json(s));
        }
        _ => return Err("Ferramenta musical não implementada".into()),
    })();
    if result.is_err() {
        s.project = before;
        s.audios = before_audio;
    }
    result
}
