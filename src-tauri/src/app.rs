use crate::ai::{self, AIProvider};
use crate::playback::{Control, Player};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use stempilot_core::{audio::Audio, dsp::Renderer, *};
use tauri::Manager;
mod mastering;
mod separation;
mod performance;
mod full_auto;
mod diagnostics;
mod jobs;
mod vocal;
mod music;
mod stem_studio;
mod record;
mod neural;
mod ycs_qa;
mod encoded;
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    model: String,
    enabled: bool,
    output_device: String,
    buffer_frames: u32,
    visual_quality: String,
    analyzer_fps: u32,
    reduced_motion: bool,
    autosave_seconds: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            model: "gpt-4.1-mini".into(),
            enabled: false,
            output_device: String::new(),
            buffer_frames: 512,
            visual_quality: "low".into(),
            analyzer_fps: 4,
            reduced_motion: false,
            autosave_seconds: 30,
        }
    }
}
#[derive(Clone)]
struct Proposal {
    plan: MixPlan,
    mix: Mix,
    automation: Vec<Action>,
    base_revision: u64,
    peak: f64,
    rms: f64,
    current_rms: f64,
}
struct Session {
    root: PathBuf,
    project: Project,
    audios: BTreeMap<String, Audio>,
    proposal: Option<Proposal>,
    mastering: mastering::MasterRuntime,
    vocal: vocal::Runtime,
    revision: u64,
    comparison: String,
    _lock: fs::File,
}
struct Shared {
    resources: PathBuf,
    recorder: Mutex<Option<record::Capture>>,
    session: Mutex<Option<Session>>,
    player: Player,
    config: PathBuf,
    model: PathBuf,
    separation: separation::Job,
    jobs: jobs::Jobs,
    settings: Mutex<Settings>,
    reference: Mutex<Option<Reference>>,
    audition: Mutex<Option<(PathBuf, Mix)>>,
}
struct Reference {
    root: PathBuf,
    audio: Audio,
    peak: f64,
    rms: f64,
    revision: u64,
    current_rms: f64,
}
struct State {
    shared: Arc<Shared>,
}
fn error<T>(_: std::sync::PoisonError<T>) -> String {
    "Estado indisponível. Reabra o aplicativo.".into()
}
fn key_entry() -> Result<keyring::Entry> {
    keyring::Entry::new("studio.yanko.stempilot.ai", "openai-api-key")
        .map_err(|_| "Windows Credential Manager indisponível".into())
}
fn get_key() -> Result<String> {
    #[cfg(windows)]
    {
        key_entry()?
            .get_password()
            .map_err(|_| "Configure a chave em Settings → AI".into())
    }
    #[cfg(not(windows))]
    {
        Err("Armazenamento seguro disponível no build Windows".into())
    }
}
fn set_key(k: &str) -> Result<()> {
    if k.len() < 16 || k.len() > 1024 || k.chars().any(char::is_whitespace) {
        return Err("Formato de chave inválido".into());
    }
    #[cfg(windows)]
    {
        key_entry()?
            .set_password(k)
            .map_err(|_| "Não foi possível salvar no Windows Credential Manager".into())
    }
    #[cfg(not(windows))]
    {
        Err("Armazenamento seguro disponível no Windows".into())
    }
}
fn lock_project(root: &Path) -> Result<fs::File> {
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".session.lock"))
        .map_err(|_| "Projeto sem permissão de escrita")?;
    f.try_lock_exclusive()
        .map_err(|_| "Este projeto já está aberto em outra instância do StemPilot")?;
    Ok(f)
}
fn session_json(s: &Session) -> Value {
    let original = separation::original_metadata(s).ok().flatten();
    json!({"recovery":fs::read(s.root.join("cache/recovery.json")).ok().and_then(|v|serde_json::from_slice::<Value>(&v).ok()),"memory_budget":memory::budget(&s.project, &s.audios),"project":s.project,"vocal":vocal::view(s),"mastering":s.mastering,"path":s.root.to_string_lossy(),"comparison":s.comparison,"proposal":s.proposal.as_ref().map(|p|json!({"plan":p.plan,"peak":p.peak,"rms":p.rms,"current_rms":p.current_rms})),"suggestions":plan::suggestions(&s.project),"masking":analysis::masking(&s.project.tracks),"original_master":original.is_some(),"original_metadata":original,"ui_state":fs::read(s.root.join("cache/ui-state.json")).ok().and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok()),"music_analysis":fs::read(s.root.join("cache/music-analysis.json")).ok().and_then(|bytes|serde_json::from_slice::<Value>(&bytes).ok())})
}
fn log(shared: &Shared, category: &str, message: &str) {
    let file = shared.config.join("studio.log");
    if fs::metadata(&file)
        .map(|m| m.len() > 1_000_000)
        .unwrap_or(false)
    {
        let _ = fs::rename(&file, shared.config.join("studio.previous.log"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{} [{}] {}", now(), category, message);
    }
}
fn session_renderer(s: &Session, mix: &Mix, automation: &[Action]) -> Result<Renderer> {
    let mut effective = mix.clone();
    if !s.project.feature_flags.mastering_v2 {
        effective.mastering.enabled = false;
    }
    let mut r = Renderer::new(&s.audios, &effective, automation, s.project.sample_rate)?;
    r.set_translation(if s.project.feature_flags.translation_lab {
        &s.mastering.translation
    } else {
        "bypass"
    })?;
    Ok(r)
}
fn load_audio(
    shared: &Shared,
    s: &Session,
    mix: &Mix,
    automation: &[Action],
    reset: bool,
    norm: f64,
) -> Result<()> {
    let r = session_renderer(s, mix, automation)?;
    shared.player.send(Control::Load(Box::new(r), reset, norm));
    Ok(())
}
fn persist(shared: &Shared, s: &mut Session) -> Result<()> {
    // Complete all fallible DSP validation before committing project.json.
    // Once saved, swapping the prepared renderer and invalidating drafts cannot fail.
    let renderer = session_renderer(s, &s.project.mix, &s.project.automation)?;
    s.project.modified = now();
    project::save(&s.root, &s.project)?;
    s.revision += 1;
    s.proposal = None;
    s.mastering.invalidate();
    vocal::invalidate(s);
    s.comparison = "current".into();
    shared
        .player
        .send(Control::Load(Box::new(renderer), false, 1.0));
    Ok(())
}
fn prepare(shared: &Shared, s: &mut Session, mut p: MixPlan, autolevel: bool) -> Result<()> {
    let (mix, automation) = plan::validate_plan(&s.project, &p)?;
    if autolevel && !s.audios.is_empty() {
        // Mix gain staging targets the pre-master. A limiter ceiling must not
        // conceal upstream peaks or cause the Mix planner to add gain repeatedly.
        let mut pre_master = mix.clone();
        pre_master.mastering.enabled = false;
        let (peak, _) = dsp::measure(
            &s.audios,
            &pre_master,
            &automation,
            s.project.sample_rate,
            None,
        )?;
        let target = (mix.master - 6.0 - peak).clamp(-60.0, 6.0);
        if let Some(a) = p
            .actions
            .iter_mut()
            .find(|a| a.track_id == "master" && a.processor == "master" && a.parameter == "gain")
        {
            a.value = target;
            a.operation = "set".into();
            a.reason = "Pico da proposta medido pelo mesmo DSP do playback; alvo -6 dBFS".into();
        } else {
            p.actions.push(plan::action(
                "master",
                "master",
                "gain",
                target,
                "Headroom medido; alvo -6 dBFS",
            ));
        }
    }
    let (mix, automation) = plan::validate_plan(&s.project, &p)?;
    let (peak, rms) = dsp::measure(&s.audios, &mix, &automation, s.project.sample_rate, None)?;
    let (_, current_rms) = dsp::measure(
        &s.audios,
        &s.project.mix,
        &s.project.automation,
        s.project.sample_rate,
        None,
    )?;
    let mut project = s.project.clone();
    project.message("engineer", &p.summary);
    let proposal = Proposal {
        plan: p,
        mix,
        automation,
        base_revision: s.revision,
        peak,
        rms,
        current_rms,
    };
    project::save(&s.root, &project)?;
    s.project = project;
    s.proposal = Some(proposal);
    log(shared, "Plan", "Proposal validated; waiting for producer");
    Ok(())
}
fn required_str<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or_else(|| format!("Campo {k} ausente"))
}
fn number(v: &Value, k: &str) -> Result<f64> {
    v[k].as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Valor {k} inválido"))
}
fn handle(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    if op == "music_separate_event" { return stem_studio::run(shared, &data); }
    if ["separation_status","separation_cancel"].contains(&op) { if op=="separation_cancel" {shared.separation.cancel();} return shared.separation.status(); }
    if op.starts_with("music_") && op != "music_analysis" { return music::handle(shared,op,data); }
    if shared.recorder.lock().map_err(error)?.is_some() && !["status","session","settings","transport","save","job_status"].contains(&op) { return Err("Análises e edições suspensas durante a gravação".into()); }
    if op == "performance_status" {return performance::status(shared);}
    if op == "job_status" { return Ok(json!(shared.jobs.status())); }
    if op == "job_cancel" { shared.jobs.cancel(); return Ok(json!(shared.jobs.status())); }
    let heavy = ["vocal_analyze","vocal_plan","vocal_prepare","vocal_preview","vocal_tighten","vocal_width","vocal_prominence","vocal_export","open", "import", "analyze", "section_candidates", "music_analysis", "master_analyze", "master_propose", "master_reference_load", "master_export", "export", "export_stems", "local_mix", "command"].contains(&op);
    let _job = if heavy { Some(shared.jobs.begin(op)?) } else { None };
    if !heavy && shared.jobs.active() && !["status", "session", "settings", "transport"].contains(&op) { return Err("Processamento em curso; aguarde ou cancele antes de editar.".into()); }

    if ["diagnostics", "support_export"].contains(&op) { return diagnostics::report(shared, op=="support_export"); }
    if op.starts_with("full_auto_") { return full_auto::handle(shared, op, data); }
    match op {
        "separate_song" => {
            *shared.reference.lock().map_err(error)? = None;
            return separation::run(shared, &data);
        }
        "full_automix" => {
            *shared.reference.lock().map_err(error)? = None;
            return full_auto::run(shared, &data, false);
        }
        "separation_status" => return shared.separation.status(),
        "separation_cancel" => {
            shared.separation.cancel();
            return shared.separation.status();
        }
        _ => {}
    }
    if shared.separation.is_busy() && !["status", "settings", "session"].contains(&op) {
        return Err("Aguarde ou cancele a separação antes de editar o projeto.".into());
    }
    if op=="performance_configure" {return performance::configure(shared,data);}
    if op=="performance_calibrate" {return performance::calibrate(shared);}
    if op=="performance_unload" {stempilot_separation::kernel::unload()?;return performance::status(shared);}
    if op.starts_with("vocal_") { return vocal::handle(shared,op,data); }
    if op.starts_with("master_") {
        return mastering::handle(shared, op, data);
    }
    if op == "status" {
        return Ok(
            serde_json::to_value(&*shared.player.status.lock().map_err(error)?)
                .unwrap_or(json!({})),
        );
    }
    if op == "settings" {
        let settings = shared.settings.lock().map_err(error)?.clone();
        let mut value = serde_json::to_value(settings).map_err(|_| "Configuração inválida")?;
        value["key_configured"] = json!(get_key().is_ok());
        value["version"] = json!(env!("CARGO_PKG_VERSION"));
        value["audio_local"] = json!(true);
        return Ok(value);
    }
    if op == "output_devices" {
        return Ok(json!({"devices":crate::playback::output_devices()?}));
    }
    if op == "configure_settings" {
        let mut settings = shared.settings.lock().map_err(error)?.clone();
        let quality = required_str(&data, "visual_quality")?;
        if !["low", "medium", "high"].contains(&quality) {
            return Err("Qualidade visual inválida".into());
        }
        let fps = data["analyzer_fps"]
            .as_u64()
            .filter(|n| [1, 2, 4, 8, 12, 15, 30].contains(n))
            .ok_or("FPS inválido")?;
        let autosave = data["autosave_seconds"]
            .as_u64()
            .filter(|n| [10, 15, 30, 60, 120].contains(n))
            .ok_or("Intervalo de autosave inválido")?;
        let buffer = data["buffer_frames"]
            .as_u64()
            .filter(|n| [0, 128, 256, 512, 1024, 2048].contains(n))
            .ok_or("Buffer inválido")?;
        let output = required_str(&data, "output_device")?;
        if !output.is_empty()
            && !crate::playback::output_devices()?
                .iter()
                .any(|n| n == output)
        {
            return Err("Saída de áudio indisponível".into());
        }
        let audio_changed =
            settings.output_device != output || settings.buffer_frames != buffer as u32;
        settings.output_device = output.into();
        settings.buffer_frames = buffer as u32;
        settings.visual_quality = quality.into();
        settings.analyzer_fps = fps as u32;
        settings.reduced_motion = data["reduced_motion"]
            .as_bool()
            .ok_or("Movimento reduzido inválido")?;
        settings.autosave_seconds = autosave as u32;
        if audio_changed {
            let status = shared.player.status.lock().map_err(error)?.clone();
            shared.player.send(Control::Configure(
                settings.output_device.clone(),
                settings.buffer_frames,
            ));
            if let Some(s) = shared.session.lock().map_err(error)?.as_ref() {
                load_audio(shared, s, &s.project.mix, &s.project.automation, true, 1.0)?;
                shared.player.send(Control::Seek(status.position));
            }
        }
        project::atomic_json(&shared.config.join("settings.json"), &settings)?;
        *shared.settings.lock().map_err(error)? = settings;
        return handle(shared, "settings", json!({}));
    }
    if op == "configure_ai" {
        let model = required_str(&data, "model")?;
        if model.is_empty()
            || model.len() > 100
            || !model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            return Err("ID do modelo inválido".into());
        }
        if let Some(key) = data["key"].as_str() {
            if !key.is_empty() {
                set_key(key)?;
            }
        }
        let mut settings = shared.settings.lock().map_err(error)?.clone();
        settings.model = model.into();
        settings.enabled = data["enabled"].as_bool().unwrap_or(false);
        project::atomic_json(&shared.config.join("settings.json"), &settings)?;
        *shared.settings.lock().map_err(error)? = settings;
        log(shared, "AI", "Provider settings updated; secrets excluded");
        return handle(shared, "settings", json!({}));
    }
    if op == "delete_key" {
        #[cfg(windows)]
        {
            match key_entry()?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(_) => {
                    return Err(
                        "Não foi possível remover a chave do Windows Credential Manager".into(),
                    )
                }
            }
        }
        let mut settings = shared.settings.lock().map_err(error)?;
        settings.enabled = false;
        project::atomic_json(&shared.config.join("settings.json"), &*settings)?;
        return Ok(json!({"deleted":true}));
    }
    let mut guard = shared.session.lock().map_err(error)?;
    if op == "new" || op == "demo" {
        if let Some(s) = guard.as_ref() {
            project::save(&s.root, &s.project)?;
        }
        let (root, mut p) = project::create(
            Path::new(required_str(&data, "parent")?),
            if op=="demo" {"Color Lab - sinais sintéticos"} else {required_str(&data, "name")?},
            data["sample_rate"].as_u64().unwrap_or(48000) as u32,
        )?;
        let lock = lock_project(&root)?;
        let mut audios=BTreeMap::new();
        if op=="demo" {
            let mut files=vec![];let sr=p.sample_rate;
            for (name,freq) in [("Drums",55.),("Bass",83.),("Lead Vocal",370.),("Other",550.)]{
                let file=root.join("cache").join(format!("{name}.wav"));
                let frames:Vec<[f32;2]>=(0..sr as usize*16).map(|i|{let t=i as f64/sr as f64;let env=if name=="Drums"{(-18.*(t%0.5)).exp()}else{0.6+0.3*(std::f64::consts::TAU*0.4*t).sin()};
                    let x=(0.08*env*((std::f64::consts::TAU*freq*t).sin()+0.2*(std::f64::consts::TAU*freq*2.*t).sin())) as f32;[x,x*if name=="Other"{0.65}else{1.}] }).collect();
                audio::write_wav24(&file,&frames,sr)?;files.push(file);
            }
            project::import(&root,&mut p,&mut audios,&files)?;
            for t in &mut p.tracks{t.role=match t.name.as_str(){"Drums"=>"drums","Bass"=>"bass","Lead Vocal"=>"lead_vocal",_=>"other"}.into();}
            project::sync_routing(&mut p);project::save(&root,&p)?;
        }
        let s = Session {
            root,
            project: p,
            audios,
            proposal: None,
            mastering: mastering::MasterRuntime::default(),
            vocal: vocal::Runtime::default(),
            revision: 0,
            comparison: "current".into(),
            _lock: lock,
        };
        load_audio(shared, &s, &s.project.mix, &[], true, 1.0)?;
        *guard = Some(s);
        *shared.reference.lock().map_err(error)? = None;
        *shared.audition.lock().map_err(error)? = None;
        log(shared, "Project", "Created project");
        return Ok(session_json(guard.as_ref().unwrap()));
    }
    if op == "open" {
        let path = Path::new(required_str(&data, "path")?);
        let root = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().ok_or("Pasta inválida")?.to_path_buf()
        };
        if let Some(s) = guard.as_ref() {
            if s.root == root {
                return Ok(session_json(s));
            }
            project::save(&s.root, &s.project)?;
        }
        let lock = lock_project(&root)?;
        let (root, p, audios) = project::open_controlled(path, &mut || shared.jobs.cancelled(), &mut |done, total| shared.jobs.progress(done, Some(total), "stems verificadas"))?;
        let s = Session {
            root,
            project: p,
            audios,
            proposal: None,
            mastering: mastering::MasterRuntime::default(),
            vocal: vocal::Runtime::default(),
            revision: 0,
            comparison: "current".into(),
            _lock: lock,
        };
        load_audio(shared, &s, &s.project.mix, &s.project.automation, true, 1.0)?;
        *guard = Some(s);
        *shared.reference.lock().map_err(error)? = None;
        *shared.audition.lock().map_err(error)? = None;
        log(shared, "Project", "Opened and verified source hashes");
        return Ok(session_json(guard.as_ref().unwrap()));
    }
    if op == "session" {
        return Ok(guard.as_ref().map(session_json).unwrap_or(Value::Null));
    }
    // Read-only analyzers clone Arc-backed PCM, release the project lock, and never run in the audio callback.
    if op == "spectrum" {
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        let request: spectrum::SpectrumRequest =
            serde_json::from_value(data).map_err(|_| "Seleção de espectro inválida")?;
        if request.post && s.comparison == "master_original" {
            return Err("POST por stem indisponível durante A/B do master estéreo original. Volte à mix atual ou escolha PRE para analisar as fontes separadas.".into());
        }
        let (mix, automation) = if s.comparison == "proposal" {
            s.proposal
                .as_ref()
                .map(|p| (p.mix.clone(), p.automation.clone()))
                .unwrap_or((s.project.mix.clone(), s.project.automation.clone()))
        } else if s.comparison == "original" {
            let version = s
                .project
                .versions
                .first()
                .ok_or("Versão original indisponível")?;
            (version.mix.clone(), version.automation.clone())
        } else if s.comparison == "listen" {
            let audition = shared.audition.lock().map_err(error)?;
            let (_, mix) = audition
                .as_ref()
                .filter(|(root, _)| root == &s.root)
                .ok_or("Audição de par indisponível")?;
            (mix.clone(), s.project.automation.clone())
        } else {
            (s.project.mix.clone(), s.project.automation.clone())
        };
        let audios = s.audios.clone();
        let sr = s.project.sample_rate;
        drop(guard);
        return serde_json::to_value(spectrum::snapshot(
            &audios,
            &mix,
            &automation,
            sr,
            &request,
        )?)
        .map_err(|_| "Espectro indisponível".into());
    }
    if op == "masking" {
        return Ok(json!(analysis::masking(
            &guard.as_ref().ok_or("Abra um projeto")?.project.tracks
        )));
    }
    if op == "mix_health" {
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        let (project, audios) = (s.project.clone(), s.audios.clone());
        drop(guard);
        let (peak, rms) = dsp::measure(
            &audios,
            &project.mix,
            &project.automation,
            project.sample_rate,
            Some(20.0),
        )?;
        let mut health = spectrum::mix_health(&project, peak, rms);
        health.note.push_str(" Master, headroom e dinâmica medidos nos primeiros 20 segundos da mix atual; clipping posterior pode não aparecer aqui. O Auto Mix e o export verificam a duração completa.");
        for category in &mut health.categories {
            if category.name.to_lowercase().contains("headroom")
                || category.name.to_lowercase().contains("dynamics")
            {
                category
                    .detail
                    .push_str(" Escopo do master: primeiros 20 s.");
            }
        }
        return Ok(json!(health));
    }
    if op == "music_analysis" {
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        if s.audios.is_empty() {
            return Err("Importe áudio primeiro".into());
        }
        let (project, audios, revision) = (s.project.clone(), s.audios.clone(), s.revision);
        drop(guard);
        let mut renderer = Renderer::new(
            &audios,
            &project.mix,
            &project.automation,
            project.sample_rate,
        )?;
        let frames = renderer.duration;
        let root = { shared.session.lock().map_err(error)?.as_ref().ok_or("Projeto fechado")?.root.clone() };
        let analysis = stempilot_core::pcm_cache::with_rendered_audio(&root, project.sample_rate, frames,
            &mut || shared.jobs.cancelled(), &mut |done| shared.jobs.progress(done, Some(frames), "frames de análise musical"),
            &mut || renderer.next_frame(), |audio| Ok(spectrum::analyze_music(audio)))?;
        if renderer.fault { return Err("DSP inválido; análise cancelada".into()); }
        let guard = shared.session.lock().map_err(error)?;
        let s = guard.as_ref().ok_or("Projeto fechado")?;
        if s.project.id != project.id || s.revision != revision {
            return Err("A mix mudou durante a análise; analise novamente".into());
        }
        project::atomic_json(&s.root.join("cache/music-analysis.json"), &analysis)?;
        return Ok(json!(analysis));
    }
    if op == "section_candidates" {
        let s = guard.as_ref().ok_or("Abra um projeto")?;
        if !s.project.feature_flags.section_intelligence {
            return Err("Section Intelligence desativado".into());
        }
        let project = s.project.clone();
        let audios = s.audios.clone();
        let revision = s.revision;
        drop(guard);
        let mut pre = project.clone();
        pre.mix.mastering.enabled = false;
        let candidates: Vec<_> = stempilot_core::full_auto::detect_sections(&pre, &audios, &mut || shared.jobs.cancelled())?.into_iter().map(|v| doctor::SectionCandidate {
            id: id(), name: v.name, start: v.start, end: v.end, confidence: v.confidence, reason: v.reason
        }).collect();
        let guard = shared.session.lock().map_err(error)?;
        let current = guard.as_ref().ok_or("Projeto fechado")?;
        if current.project.id != project.id || current.revision != revision {
            return Err("Projeto mudou durante a análise".into());
        }
        return Ok(
            json!({"candidates":candidates,"scope":"pre_master_full_program","requires_acceptance":true}),
        );
    }
    let s = guard.as_mut().ok_or("Crie ou abra um projeto primeiro")?;
    let backup = s.project.clone();
    let backup_proposal = s.proposal.clone();
    let backup_mastering = s.mastering.clone();
    let backup_audio = s.audios.clone();
    let backup_revision = s.revision;
    let backup_comparison = s.comparison.clone();
    let outcome: Result<Value> = (|| {
        match op {
            "import" => {
                shared.player.send(Control::Pause);
                let mut paths: Vec<PathBuf> = serde_json::from_value(data["paths"].clone())
                    .map_err(|_| "Seleção de arquivos inválida")?;
                if data["folder"].as_bool() == Some(true) {
                    let folder = paths.first().ok_or("Pasta ausente")?;
                    paths = fs::read_dir(folder)
                        .map_err(|_| "Não foi possível ler a pasta")?
                        .filter_map(|x| x.ok())
                        .map(|x| x.path())
                        .filter(|p| {
                            p.is_file()
                                && p.extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| {
                                        audio::IMPORT_EXTENSIONS
                                            .contains(&e.to_lowercase().as_str())
                                    })
                                    .unwrap_or(false)
                        })
                        .collect();
                    paths.sort();
                }
                let warnings = project::import_controlled(&s.root, &mut s.project, &mut s.audios, &paths, &mut || shared.jobs.cancelled(), &mut |n| shared.jobs.progress(n, None, "bytes PCM da stem atual"))?;
                persist(shared, s)?;
                let mut value = session_json(s);
                value["warnings"] = json!(warnings);
                log(shared, "Audio", "Stem import and analysis completed");
                return Ok(value);
            }
            "analyze" => {
                for t in &mut s.project.tracks {
                    if let Some(a) = s.audios.get(&t.id) {
                        t.metrics = analysis::analyze(a);
                        a.check()?;
                    }
                }
                project::save(&s.root, &s.project)?;
            }
            "detect_sections" => {
                let bytes = fs::read(s.root.join("cache/music-analysis.json"))
                    .map_err(|_| "Execute a análise musical antes de estimar regiões")?;
                let analysis: spectrum::MusicAnalysis = serde_json::from_slice(&bytes)
                    .map_err(|_| "Cache de análise musical inválido")?;
                if !s.project.sections.is_empty() {
                    return Err(
                        "Já há regiões. Ajuste-as manualmente para preservar suas marcações".into(),
                    );
                }
                if analysis.sections.len() > 128
                    || analysis.sections.iter().any(|section| {
                        !section.start.is_finite()
                            || !section.end.is_finite()
                            || section.start < 0.0
                            || section.end <= section.start
                            || section.end > s.project.duration()
                            || section.name.is_empty()
                            || section.name.len() > 120
                    })
                {
                    return Err(
                        "Regiões estimadas inválidas; execute novamente a análise musical".into(),
                    );
                }
                s.project.sections = analysis
                    .sections
                    .into_iter()
                    .map(|section| Section {
                        id: id(),
                        name: section.name,
                        start: section.start,
                        end: section.end,
                    })
                    .collect();
                s.project.snapshot("Regiões estimadas", None);
                persist(shared, s)?;
            }
            "save" => project::save(&s.root, &s.project)?,
            "local_mix" => {
                if s.audios.is_empty() {
                    return Err("Importe stems primeiro".into());
                }
                let mut p =
                    plan::local_mix(&s.project, data["style"].as_str().unwrap_or("NATURAL"));
                if let Some(direction) = data["direction"].as_str() {
                    if !direction.trim().is_empty() {
                        let extra = if doctor::has_section_intent(direction) {
                            doctor::section_command(&s.project, direction)?
                        } else {
                            plan::command(&s.project, direction)?
                        };
                        p.actions.extend(extra.actions);
                    }
                }
                prepare(shared, s, p, true)?;
            }
            "command" => {
                let input = required_str(&data, "text")?;
                if input.len() > 4000 {
                    return Err("Comando muito longo".into());
                }
                let p = if doctor::has_section_intent(input) {
                    doctor::section_command(&s.project, input)?
                } else {
                    plan::command(&s.project, input)?
                };
                s.project.message("user", input);
                prepare(shared, s, p, false)?;
            }
            "edit_plan" => {
                let p: MixPlan = serde_json::from_value(data["plan"].clone())
                    .map_err(|_| "JSON incompatível com o Mix Plan Schema")?;
                prepare(shared, s, p, false)?;
            }
            "macro" => {
                let p = macros::macro_plan(
                    &s.project,
                    required_str(&data, "id")?,
                    required_str(&data, "name")?,
                    number(&data, "value")?,
                )?;
                if data["apply"].as_bool() == Some(true) {
                    plan::apply(&mut s.project, &p)?;
                    let explanation = plan::explain(&s.project);
                    s.project.message("engineer", &explanation);
                    persist(shared, s)?;
                } else {
                    prepare(shared, s, p, false)?;
                }
            }
            "console_update" => {
                let next: stempilot_core::console::Console = serde_json::from_value(data["console"].clone()).map_err(|_| "Console inválido")?;
                let expected: stempilot_core::console::Console = serde_json::from_value(data["expected"].clone()).map_err(|_| "Estado-base do console ausente")?;
                if expected != s.project.mix.console { return Err("O console mudou; recarregue a edição antes de aplicar".into()); }
                stempilot_core::console::apply(&mut s.project, next)?;
                persist(shared, s)?;
                log(shared, "Console", "Routing/automation transaction applied with undo snapshot");
            }
            "manual_bus" => {
                let bus = required_str(&data, "id")?;
                let mut p = MixPlan::new("Ajuste de bus");
                p.source = "Manual".into();
                if data.get("gain").is_some() {
                    p.actions.push(plan::action(
                        bus,
                        "bus",
                        "gain",
                        number(&data, "gain")?,
                        "Ganho do grupo ajustado pelo produtor",
                    ));
                }
                if let Some(mute) = data["mute"].as_bool() {
                    p.actions.push(plan::action(
                        bus,
                        "bus",
                        "mute",
                        if mute { 1.0 } else { 0.0 },
                        "Mute do grupo ajustado pelo produtor",
                    ));
                }
                if p.actions.is_empty() {
                    return Err("Informe ganho ou mute do bus".into());
                }
                plan::apply(&mut s.project, &p)?;
                persist(shared, s)?;
            }
            "masking_listen" => {
                let ids: Vec<String> = serde_json::from_value(data["ids"].clone())
                    .map_err(|_| "Selecione um par de tracks")?;
                if ids.len() != 2
                    || ids[0] == ids[1]
                    || ids.iter().any(|id| !s.project.mix.tracks.contains_key(id))
                {
                    return Err("Par de tracks inválido".into());
                }
                if s.comparison == "listen" {
                    let audition = shared.audition.lock().map_err(error)?;
                    if audition
                        .as_ref()
                        .map(|(root, mix)| {
                            root == &s.root
                                && mix.tracks.iter().all(|(id, p)| p.solo == ids.contains(id))
                        })
                        .unwrap_or(false)
                    {
                        load_audio(shared, s, &s.project.mix, &s.project.automation, false, 1.0)?;
                        s.comparison = "current".into();
                        return Ok(session_json(s));
                    }
                }
                let mut mix = s.project.mix.clone();
                for (id, p) in &mut mix.tracks {
                    p.solo = ids.contains(id);
                    if p.solo {
                        p.mute = false;
                    }
                }
                load_audio(shared, s, &mix, &s.project.automation, false, 1.0)?;
                *shared.audition.lock().map_err(error)? = Some((s.root.clone(), mix));
                s.comparison = "listen".into();
                shared.player.send(Control::Play);
            }
            "masking_preview" => {
                let a = required_str(&data, "a")?;
                let b = required_str(&data, "b")?;
                let candidate = analysis::masking(&s.project.tracks)
                    .into_iter()
                    .find(|p| (p.a == a && p.b == b) || (p.a == b && p.b == a))
                    .ok_or("Este par não tem conflito candidato na análise atual")?;
                let first = s
                    .project
                    .tracks
                    .iter()
                    .find(|t| t.id == a)
                    .ok_or("Track inexistente")?;
                let second = s
                    .project
                    .tracks
                    .iter()
                    .find(|t| t.id == b)
                    .ok_or("Track inexistente")?;
                let mut p = MixPlan::new("Abrir espaço espectral · candidato");
                p.confidence = "Experimental".into();
                let (focus, competing) = if second.role == "lead_vocal"
                    || (second.role == "snare" && first.role == "guitar")
                {
                    (second, first)
                } else {
                    (first, second)
                };
                let bass = if first.role == "bass" {
                    Some(first)
                } else if second.role == "bass" {
                    Some(second)
                } else {
                    None
                };
                let kick = if ["kick", "drums"].contains(&first.role.as_str()) {
                    Some(first)
                } else if ["kick", "drums"].contains(&second.role.as_str()) {
                    Some(second)
                } else {
                    None
                };
                if let (Some(bass), Some(kick)) = (bass, kick) {
                    let mut source = plan::action(
                        &bass.id,
                        "sidechain",
                        "source",
                        0.0,
                        "Detector pré-fader da bateria; revise vazamentos das stems reconstruídas",
                    );
                    source.source_track = Some(kick.id.clone());
                    p.actions.push(source);
                    p.actions.push(plan::action(
                        &bass.id,
                        "sidechain",
                        "amount",
                        3.0,
                        "Ducking leve para reduzir sobreposição de graves",
                    ));
                } else {
                    let index=(4..8).find(|&index|!s.project.mix.tracks[&competing.id].eq[index].enabled).ok_or("As quatro bandas paramétricas já estão em uso. Ajuste o Inspector para preservar sua equalização atual.")?;
                    let frequency = (candidate.region[0] * candidate.region[1])
                        .sqrt()
                        .clamp(20.0, 20000.0);
                    p.actions.push(plan::action(
                        &competing.id,
                        "eq",
                        &format!("{index}.frequency"),
                        frequency,
                        "Centro da faixa de sobreposição estimada",
                    ));
                    p.actions.push(plan::action(
                        &competing.id,
                        "eq",
                        &format!("{index}.gain"),
                        -1.5,
                        "Pequeno corte estático; hipótese musical a comparar por audição",
                    ));
                    p.actions.push(plan::action(
                        &competing.id,
                        "eq",
                        &format!("{index}.q"),
                        1.0,
                        "Curva larga e moderada",
                    ));
                    p.actions.push(plan::action(
                        &competing.id,
                        "eq",
                        &format!("{index}.enabled"),
                        1.0,
                        "Ativar a banda de espaço espectral",
                    ));
                }
                p.summary=format!("Possível sobreposição entre {} e {} em {:.0}–{:.0} Hz. Compare a proposta antes de aplicar; a análise de origem não prova mascaramento audível.",focus.name,competing.name,candidate.region[0],candidate.region[1]);
                prepare(shared, s, p, false)?;
            }
            "preview" | "compare" => {
                let mode = if op == "preview" {
                    "proposal"
                } else {
                    required_str(&data, "mode")?
                };
                if mode == "master_original" {
                    let mut cache = shared.reference.lock().map_err(error)?;
                    if cache.as_ref().map(|r| r.root != s.root).unwrap_or(true) {
                        let audio = separation::original_audio(s)?;
                        let mut raw = Mix::default();
                        raw.master = 0.0;
                        raw.tracks
                            .insert("original-master".into(), Processing::default());
                        raw.routing
                            .insert("original-master".into(), "music_bus".into());
                        let (peak, rms) = dsp::measure(
                            &BTreeMap::from([("original-master".into(), audio.clone())]),
                            &raw,
                            &[],
                            s.project.sample_rate,
                            None,
                        )?;
                        *cache = Some(Reference {
                            root: s.root.clone(),
                            audio,
                            peak,
                            rms,
                            revision: u64::MAX,
                            current_rms: -120.0,
                        });
                    }
                    let reference = cache.as_mut().ok_or("Master original indisponível")?;
                    if reference.revision != s.revision {
                        reference.current_rms = dsp::measure(
                            &s.audios,
                            &s.project.mix,
                            &s.project.automation,
                            s.project.sample_rate,
                            None,
                        )?
                        .1;
                        reference.revision = s.revision;
                    }
                    let mut mix = Mix::default();
                    mix.master = 0.0;
                    mix.tracks
                        .insert("original-master".into(), Processing::default());
                    mix.routing
                        .insert("original-master".into(), "music_bus".into());
                    let audios =
                        BTreeMap::from([("original-master".into(), reference.audio.clone())]);
                    let norm = amp((reference.current_rms - reference.rms).clamp(-24.0, 9.0))
                        .min(amp(-0.5 - reference.peak));
                    let r = Renderer::new(&audios, &mix, &[], s.project.sample_rate)?;
                    shared.player.send(Control::Load(Box::new(r), false, norm));
                    s.comparison = mode.into();
                    return Ok(session_json(s));
                }
                let (mix, automation, norm) = match mode {
                    "proposal" => {
                        let p = s.proposal.as_ref().ok_or("Nenhuma proposta pronta")?;
                        if p.base_revision != s.revision {
                            return Err("A mix mudou; gere outra proposta".into());
                        }
                        (
                            p.mix.clone(),
                            p.automation.clone(),
                            amp((p.current_rms - p.rms).clamp(-9.0, 9.0)).min(amp(-0.5 - p.peak)),
                        )
                    }
                    "original" => {
                        let v = &s.project.versions[0];
                        let (peak, rms) = dsp::measure(
                            &s.audios,
                            &v.mix,
                            &v.automation,
                            s.project.sample_rate,
                            None,
                        )?;
                        let (_, reference) = dsp::measure(
                            &s.audios,
                            &s.project.mix,
                            &s.project.automation,
                            s.project.sample_rate,
                            None,
                        )?;
                        (
                            v.mix.clone(),
                            v.automation.clone(),
                            amp((reference - rms).clamp(-9.0, 9.0)).min(amp(-0.5 - peak)),
                        )
                    }
                    "current" => (s.project.mix.clone(), s.project.automation.clone(), 1.0),
                    _ => return Err("Comparação inválida".into()),
                };
                plan::validate_mix(&mix, s.project.sample_rate)?;
                load_audio(shared, s, &mix, &automation, false, norm)?;
                s.comparison = mode.into();
                if op == "preview" {
                    shared.player.send(Control::Play);
                }
            }
            "apply" => {
                let p = s.proposal.clone().ok_or("Nenhuma proposta para aplicar")?;
                if p.base_revision != s.revision {
                    return Err("Proposta obsoleta; prepare novamente".into());
                }
                plan::apply(&mut s.project, &p.plan)?;
                persist(shared, s)?;
                log(shared, "Plan", "Producer applied transaction");
            }
            "reject" => {
                s.proposal = None;
                s.comparison = "current".into();
                load_audio(shared, s, &s.project.mix, &s.project.automation, false, 1.0)?;
            }
            "undo" => {
                if s.project.version_index == 0 {
                    return Err("Já está na versão original".into());
                }
                s.project.restore(s.project.version_index - 1)?;
                music::restore_audio(s)?;
                persist(shared, s)?;
            }
            "redo" => {
                if s.project.version_index + 1 >= s.project.versions.len() {
                    return Err("Nenhuma alteração para refazer".into());
                }
                s.project.restore(s.project.version_index + 1)?;
                music::restore_audio(s)?;
                persist(shared, s)?;
            }
            "restore" => {
                let index = data["index"].as_u64().ok_or("Versão inválida")? as usize;
                s.project.restore(index)?;
                music::restore_audio(s)?;
                persist(shared, s)?;
            }
            "manual" => {
                let mut p = MixPlan::new(data["name"].as_str().unwrap_or("Manual adjustment"));
                p.source = "Manual".into();
                p.actions = serde_json::from_value(data["actions"].clone())
                    .map_err(|_| "Parâmetro inválido")?;
                plan::apply(&mut s.project, &p)?;
                persist(shared, s)?;
            }
            "role" => {
                let role = required_str(&data, "role")?;
                if !ROLES.contains(&role) {
                    return Err("Papel de track inválido".into());
                }
                let t = s
                    .project
                    .tracks
                    .iter_mut()
                    .find(|t| Some(t.id.as_str()) == data["id"].as_str())
                    .ok_or("Track inexistente")?;
                t.role = role.into();
                project::sync_routing(&mut s.project);
                s.project.snapshot("Papel e roteamento da track", None);
                persist(shared, s)?;
            }
            "section" => {
                let start = number(&data, "start")?;
                let end = number(&data, "end")?;
                if start < 0.0 || end <= start || end > s.project.duration() {
                    return Err(
                        "Região deve estar dentro da música e ter fim maior que início".into(),
                    );
                }
                let section_id = if let Some(existing) = data["id"].as_str() {
                    if !s
                        .project
                        .sections
                        .iter()
                        .any(|section| section.id == existing)
                    {
                        return Err("Região inexistente".into());
                    }
                    s.project.sections.retain(|section| section.id != existing);
                    existing.to_string()
                } else {
                    id()
                };
                s.project.sections.push(Section {
                    id: section_id,
                    name: required_str(&data, "name")?.chars().take(60).collect(),
                    start,
                    end,
                });
                s.project.snapshot("Editar região", None);
                persist(shared, s)?;
            }
            "delete_section" => {
                let section_id = required_str(&data, "id")?;
                if !s
                    .project
                    .sections
                    .iter()
                    .any(|section| section.id == section_id)
                {
                    return Err("Região inexistente".into());
                }
                s.project
                    .sections
                    .retain(|section| section.id != section_id);
                s.project.snapshot("Remover região", None);
                persist(shared, s)?;
            }
            "ui_state" => {
                let mode = required_str(&data, "mode")?;
                if !["timeline", "mixer", "spectrum", "canvas", "space", "3d", "arrange", "vocals", "master", "compose", "record", "generate"].contains(&mode) {
                    return Err("Modo visual inválido".into());
                }
                let selected = data["selected_track"].as_str();
                if let Some(id) = selected {
                    if !s.project.mix.tracks.contains_key(id) {
                        return Err("Track inexistente".into());
                    }
                }
                let zoom = data["zoom"].as_f64().unwrap_or(1.0);
                if !zoom.is_finite() || !(0.25..=16.0).contains(&zoom) {
                    return Err("Zoom inválido".into());
                }
                s.project.selected_track = selected.map(str::to_string);
                project::atomic_json(
                    &s.root.join("cache/ui-state.json"),
                    &json!({"mode":mode,"zoom":zoom,"selected_track":selected}),
                )?;
                project::save(&s.root, &s.project)?;
            }
            "export_stems" => {
                let sr = data["sample_rate"]
                    .as_u64()
                    .unwrap_or(s.project.sample_rate as u64) as u32;
                if ![44100, 48000].contains(&sr) {
                    return Err("Sample rate inválido".into());
                }
                project::private_dir(&s.root,"exports")?;
                let folder = s
                    .root
                    .join("exports")
                    .join(format!("Processed-Stems-{}", id()));
                fs::create_dir_all(folder.join("exports"))
                    .map_err(|_| "Não foi possível criar a pasta de exportação")?;
                let result: Result<Value> = (|| {
                    let mut files = vec![];
                    let mut peak: f64 = -120.0;
                    let any_solo = s.project.mix.tracks.values().any(|p| p.solo);
                    for t in &s.project.tracks {
                        let mut isolated = s.project.clone();
                        // A nonlinear master cannot be decomposed into summable processed stems.
                        isolated.mix.mastering.enabled = false;
                        for (track, p) in &mut isolated.mix.tracks {
                            let audible = track == &t.id && !p.mute && (!any_solo || p.solo);
                            p.mute = !audible;
                            p.solo = audible;
                        }
                        let (path, report_path, report) = stempilot_core::master_export::export_controlled(
                            &folder, &isolated, &s.audios,
                            &stempilot_core::master_export::ExportOptions { name: format!("{:02}-{}", files.len()+1,t.name), sample_rate:sr,format:"pcm24".into(),dither:true,mode:"pre_master".into() },
                            &mut || shared.jobs.cancelled(), &mut |done,total,unit| shared.jobs.progress(done,Some(total),unit))?;
                        let stem_peak = report.metrics.sample_peak_dbfs.unwrap_or(-120.);
                        fs::rename(&report_path, folder.join(report_path.file_name().ok_or("Nome de relatório inválido")?)).map_err(|_| "Falha ao concluir relatório da stem")?;
                        let destination =
                            folder.join(path.file_name().ok_or("Nome de arquivo inválido")?);
                        fs::rename(&path, &destination)
                            .map_err(|_| "Não foi possível concluir a stem exportada")?;
                        files.push(destination.to_string_lossy().into_owned());
                        peak = peak.max(stem_peak);
                    }
                    let _ = fs::remove_dir(folder.join("exports"));
                    project::atomic_json(
                        &folder.join("export.json"),
                        &json!({"version":"1.0.0","sample_rate":sr,"bits":24,"includes":"PRE-MASTER stems: track inserts, automation, bus gain, legacy master gain and isolated shared reverb return; nonlinear Master 2 chain excluded, sidechain detector retains original sources","files":files}),
                    )?;
                    Ok(
                        json!({"path":folder.to_string_lossy(),"count":files.len(),"files":files,"peak":peak}),
                    )
                })();
                if result.is_err() {
                    let _ = fs::remove_dir_all(&folder);
                }
                return result;
            }
            "transport" => match required_str(&data, "action")? {
                "play" => {
                    if s.audios.is_empty() {
                        return Err("Áudio não carregado".into());
                    }
                    shared.player.send(Control::Play)
                }
                "pause" => shared.player.send(Control::Pause),
                "stop" => {
                    load_audio(shared, s, &s.project.mix, &s.project.automation, true, 1.0)?;
                    shared.player.send(Control::Stop);
                    s.comparison = "current".into();
                }
                "seek" => {
                    let seconds = number(&data, "seconds")?;
                    if seconds < 0.0 || seconds > s.project.duration() {
                        return Err("Posição fora da música".into());
                    }
                    shared.player.send(Control::Seek(seconds));
                }
                "loop" => {
                    let start = number(&data, "start")?;
                    let end = number(&data, "end")?;
                    if start < 0.0 || end <= start || end > s.project.duration() {
                        return Err("Loop inválido".into());
                    }
                    s.project.loop_start = start;
                    s.project.loop_end = end;
                    shared.player.send(Control::Loop(
                        data["enabled"].as_bool().unwrap_or(false),
                        start,
                        end,
                    ));
                }
                _ => return Err("Transporte inválido".into()),
            },
            "critic" => {
                let suggestions = plan::suggestions(&s.project);
                let mut text =
                    "CRITIC · LOCAL ANALYSIS\nNenhum parâmetro foi alterado.\n".to_string();
                for suggestion in suggestions {
                    text.push_str(&format!("\n{}\n{}\n", suggestion.title, suggestion.detail));
                }
                let (peak, rms) = dsp::measure(
                    &s.audios,
                    &s.project.mix,
                    &s.project.automation,
                    s.project.sample_rate,
                    None,
                )?;
                text.push_str(&format!("\nMix processada: pico {peak:.1} dBFS; RMS {rms:.1} dBFS. Loudness é proxy de RMS, não LUFS.\n"));
                s.project.message("engineer", &text);
                project::save(&s.root, &s.project)?;
            }
            "explain" => {
                let text = plan::explain(&s.project);
                s.project.message("engineer", &text);
                project::save(&s.root, &s.project)?;
            }
            "export" => {
                project::save(&s.root, &s.project)?;
                let (path, peak) = project::export(
                    &s.root,
                    &s.project,
                    &s.audios,
                    data["name"].as_str().unwrap_or("Mix"),
                    data["sample_rate"]
                        .as_u64()
                        .unwrap_or(s.project.sample_rate as u64) as u32,
                )?;
                log(
                    shared,
                    "Export",
                    "24-bit WAV exported with the playback DSP",
                );
                return Ok(
                    json!({"path":path.to_string_lossy(),"peak":peak,"sample_rate":data["sample_rate"],"bits":24}),
                );
            }
            "reveal" => {
                let path = s.root.join("exports");
                #[cfg(windows)]
                {
                    std::process::Command::new("explorer.exe")
                        .arg(path)
                        .spawn()
                        .map_err(|_| "Não foi possível abrir a pasta")?;
                }
                #[cfg(not(windows))]
                {
                    let _ = path;
                }
            }
            _ => return Err("Operação desconhecida".into()),
        }
        Ok(session_json(s))
    })();
    if outcome.is_err() {
        s.project = backup;
        s.proposal = backup_proposal;
        s.mastering = backup_mastering;
        s.audios = backup_audio;
        s.revision = backup_revision;
        s.comparison = backup_comparison;
    }
    outcome
}
#[tauri::command]
async fn api(op: String, data: Value, state: tauri::State<'_, State>) -> Result<Value> {
    let shared = state.shared.clone();
    if op == "vocal_plan" && data["online"].as_bool() == Some(true) {
        use crate::ai::VocalEngineer;
        if shared.separation.is_busy() { return Err("Aguarde a separação".into()); }
        let settings=shared.settings.lock().map_err(error)?.clone();
        if !settings.enabled { return Err("AI remota desativada. O assistente vocal local continua disponível.".into()); }
        let key=get_key()?;
        let _job=shared.jobs.begin("vocal_plan")?;
        let worker=shared.clone();let request=data.clone();
        let(context,project_id,revision)=tauri::async_runtime::spawn_blocking(move||vocal::online_context(&worker,&request)).await.map_err(|_|"Falha na análise vocal")??;
        let provider=ai::OpenAIProvider{key,model:settings.model};
        let intent=data["intent"].as_str().unwrap_or("Vocal natural");
        let plan=provider.create_vocal_plan(context,intent).await?;
        let worker=shared.clone();
        return tauri::async_runtime::spawn_blocking(move||vocal::prepare_online(&worker,&project_id,revision,plan)).await.map_err(|_|"Falha ao validar o plano vocal")?;
    }
    if op == "master_propose" && data["online"].as_bool() == Some(true) {
        use crate::ai::MasterEngineer;
        if shared.separation.is_busy() {
            return Err("Aguarde a separação".into());
        }
        let settings = shared.settings.lock().map_err(error)?.clone();
        if !settings.enabled {
            return Err("Ative o provider ou use LOCAL MASTER".into());
        }
        let key = get_key()?;
        let worker = shared.clone();
        let request = data.clone();
        let (context, project_id, revision, target) =
            tauri::async_runtime::spawn_blocking(move || {
                mastering::online_context(&worker, &request)
            })
            .await
            .map_err(|_| "Não foi possível analisar a master")??;
        let provider = ai::OpenAIProvider {
            key,
            model: settings.model,
        };
        let input = data["text"]
            .as_str()
            .unwrap_or("Proponha uma master conservadora de acordo com o target; preview first.");
        if input.len() > 4000 {
            return Err("Comando muito longo".into());
        }
        let plan = provider.create_master_plan(context, input).await?;
        return tauri::async_runtime::spawn_blocking(move || {
            mastering::prepare_online(&shared, &project_id, revision, plan, target)
        })
        .await
        .map_err(|_| "Tarefa Master não pôde ser concluída")?;
    }

    if ["full_automix", "full_auto_start", "full_auto_resume"].contains(&op.as_str()) && data["online"].as_bool() == Some(true) {
        return Err("Full Auto é local e não chama serviços pagos. Use AI Mix/Master explicitamente após a revisão.".into());
    }
    if op == "ai" {
        if shared.separation.is_busy() {
            return Err("Aguarde a separação antes de usar o Mix Engineer.".into());
        }
        let (mode, text) = (
            data["mode"].as_str().unwrap_or("command").to_string(),
            data["text"].as_str().unwrap_or("").to_string(),
        );
        if text.len() > 4000 {
            return Err("Comando muito longo".into());
        }
        let (settings, context, revision, project_id) = {
            let settings = shared.settings.lock().map_err(error)?.clone();
            if !settings.enabled {
                return Err("AI ONLINE OFFLINE. Ative em Settings → AI ou use LOCAL MIX.".into());
            }
            let guard = shared.session.lock().map_err(error)?;
            let session = guard.as_ref().ok_or("Abra um projeto")?;
            if session.audios.is_empty() {
                return Err("Importe as stems primeiro".into());
            }
            (
                settings,
                ai::context(&session.project),
                session.revision,
                session.project.id.clone(),
            )
        };
        let provider = ai::OpenAIProvider {
            key: get_key()?,
            model: settings.model,
        };
        let plan=match mode.as_str(){"command"=>Some(provider.analyze_intent(context,&text).await?),"auto"=>Some(provider.create_mix_plan(context,&format!("Prepare an initial AUTO MIX, style/direction: {text}. No limiter. Target approximately -6 dBFS peak headroom.")).await?),_=>None};
        let response = if plan.is_none() {
            let context = {
                let guard = shared.session.lock().map_err(error)?;
                ai::context(&guard.as_ref().ok_or("Projeto fechado")?.project)
            };
            Some(match mode.as_str() {
                "critic" => provider.critique_mix(context).await?,
                "explain" => provider.explain_changes(context, &text).await?,
                "suggest" => provider.suggest_improvements(context).await?,
                "compare" => provider.compare_versions(context, &text).await?,
                _ => return Err("Modo AI desconhecido".into()),
            })
        } else {
            None
        };
        return tauri::async_runtime::spawn_blocking(move || {
            if shared.separation.is_busy() {
                return Err("A separação começou. Gere uma nova proposta quando terminar.".into());
            }
            let mut guard = shared.session.lock().map_err(error)?;
            let s = guard.as_mut().ok_or("Projeto fechado")?;
            if s.revision != revision || s.project.id != project_id {
                return Err(
                    "O projeto mudou durante a resposta da IA. Gere uma nova proposta.".into(),
                );
            }
            s.project.message("user", &text);
            if let Some(p) = plan {
                prepare(&shared, s, p, mode == "auto")?;
            } else if let Some(text) = response {
                s.project.message("engineer", &text);
                project::save(&s.root, &s.project)?;
            }
            Ok(session_json(s))
        })
        .await
        .map_err(|_| "A tarefa da IA não pôde ser concluída")?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let result = handle(&shared, &op, data);
        if result.is_err() {
            log(
                &shared,
                "Error",
                &format!(
                    "Operation failed: {}",
                    op.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .take(32)
                        .collect::<String>()
                ),
            );
        }
        result
    })
    .await
    .map_err(|_| {
        String::from("A tarefa não pôde ser concluída. Nenhum arquivo de origem foi alterado.")
    })?
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config = app.path().app_config_dir()?;
            fs::create_dir_all(&config)?;
            let model = app
                .path()
                .resource_dir()?
                .join("models")
                .join(stempilot_separation::MODEL_FILE);
            let settings: Settings = fs::read(config.join("settings.json"))
                .ok()
                .and_then(|data| serde_json::from_slice(&data).ok())
                .unwrap_or_default();
            app.manage(State {
                shared: Arc::new(Shared {
                    resources: app.path().resource_dir()?,
                    recorder: Mutex::new(None),
                    session: Mutex::new(None),
                    player: Player::new(settings.output_device.clone(), settings.buffer_frames),
                    config,
                    model,
                    separation: separation::Job::default(),
                    jobs: jobs::Jobs::default(),
                    settings: Mutex::new(settings),
                    reference: Mutex::new(None),
                    audition: Mutex::new(None),
                }),
            });
            let ycs_args:Vec<_>=std::env::args_os().collect();
            if let Some(i)=ycs_args.iter().position(|v|v=="--ycs-e2e-output") {
                let output=ycs_args.get(i+1).map(PathBuf::from).ok_or("Missing output path")?;
                let shared=app.state::<State>().shared.clone();let handle=app.handle().clone();
                std::thread::spawn(move||{let result=ycs_qa::run(&shared,&output);if let Err(e)=&result{let _=project::atomic_json(&output,&json!({"error":e}));}handle.exit(if result.is_ok(){0}else{1});});
            }
            // Explicit CI/user invocation; runs real core checks, no paid calls.
            let args:Vec<_>=std::env::args_os().collect();
            if let Some(i)=args.iter().position(|v|v=="--self-test-output") {
                let output=args.get(i+1).map(PathBuf::from).ok_or("Missing self-test output path")?;
                let shared=app.state::<State>().shared.clone();let handle=app.handle().clone();
                std::thread::spawn(move||{
                    let result=diagnostics::report(&shared,false).and_then(|r|{
                        if output.exists(){return Err("Self-test output already exists".into());}
                        project::atomic_json(&output,&r["report"])?;
                        if r["report"]["self_tests"]["master_bypass"]!=true || r["report"]["self_tests"]["loudness_calibration"]!=true || r["report"]["model_integrity"]!=true {return Err("Self-test failed".into());}
                        Ok(())
                    });
                    handle.exit(if result.is_ok(){0}else{1});
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![api])
        .run(tauri::generate_context!())
        .expect("Desktop initialization failed");
}
