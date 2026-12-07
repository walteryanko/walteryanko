//! Explicit native test mode uses real IPC handlers, persistence and DSP.
use super::*;
fn render_current(shared: &Shared) -> Result<Vec<[f32; 2]>> {
    let guard = shared.session.lock().map_err(error)?;
    let s = guard.as_ref().ok_or("Session absent")?;
    dsp::render(
        &s.audios,
        &s.project.mix,
        &s.project.automation,
        48000,
        false,
    )
}
pub(super) fn run(shared: &Shared, output: &Path) -> Result<()> {
    if !shared.resources.join("composer/worker.py").is_file() {
        return Err("Packaged composer absent".into());
    }
    if cfg!(windows) && !shared.resources.join("runtime/python/python.exe").is_file() {
        return Err("Packaged Python runtime absent".into());
    }
    let parent = output
        .parent()
        .ok_or("Output folder absent")?
        .join(format!("native-session-{}", id()));
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let initial = handle(
        shared,
        "new",
        json!({"parent":parent,"name":"Native YCS","sample_rate":48000}),
    )?;
    let root = initial["path"]
        .as_str()
        .ok_or("Created project path absent")?
        .to_owned();
    let composition = handle(
        shared,
        "music_compose",
        json!({"bars":4,"independent":true}),
    )?;
    if composition["project"]["music"]["generation_receipt"]["personal_model"] != false {
        return Err("Independent composition used a personal model".into());
    }
    let original_audio = render_current(shared)?;
    let first = composition["project"]["music"]["midi"][0].clone();
    let mut notes = first["notes"].clone();
    notes[0]["pitch"] = json!(notes[0]["pitch"].as_u64().unwrap() + 1);
    handle(
        shared,
        "music_set_track",
        json!({"id":first["id"],"notes":notes}),
    )?;
    let edited_audio = render_current(shared)?;
    if edited_audio == original_audio {
        return Err("MIDI pitch edit did not change real audio".into());
    }
    let undone = handle(shared, "undo", json!({}))?;
    if undone["project"]["music"]["midi"][0]["notes"] != first["notes"]
        || render_current(shared)? != original_audio
    {
        return Err("Undo failed to restore exact notes and audible graph".into());
    }
    let redone = handle(shared, "redo", json!({}))?;
    if redone["project"]["music"]["midi"][0]["notes"] != notes
        || render_current(shared)? != edited_audio
    {
        return Err("Redo failed to restore exact notes and audible graph".into());
    }
    drop(original_audio);
    drop(edited_audio);

    let source = parent.join("Native clip fixture.wav");
    audio::write_wav24(&source, &vec![[0.12, -0.12]; 4800], 48000)?;
    let source_hash = audio::hash(&source)?;
    let imported = handle(shared, "import", json!({"paths":[source]}))?;
    let tid = imported["project"]["tracks"]
        .as_array()
        .ok_or("Tracks absent")?
        .last()
        .ok_or("Imported track absent")?["id"]
        .as_str()
        .ok_or("Track id absent")?
        .to_owned();
    handle(
        shared,
        "music_set_clips",
        json!({"id":tid,"clips":[stempilot_core::music::AudioClip {
            id:id(), start:0.025, offset:0.0, length:0.075, gain:-6.0, fade_in:0.01, fade_out:0.01, muted:false,
        }]}),
    )?;
    {
        let guard = shared.session.lock().map_err(error)?;
        let s = guard.as_ref().ok_or("Session absent")?;
        let clip = s.audios.get(&tid).ok_or("Rendered clip absent")?;
        if clip.frame(0) != [0.0, 0.0] || !(0.05..0.061).contains(&clip.frame(1800)[0]) {
            return Err("Clip placement/gain changed no real audio".into());
        }
    }
    if audio::hash(&source)? != source_hash {
        return Err("Clip edit changed source bytes".into());
    }
    handle(shared, "music_export_midi", json!({}))?;
    handle(shared, "save", json!({}))?;
    handle(
        shared,
        "new",
        json!({"parent":parent,"name":"Switch session","sample_rate":48000}),
    )?;
    let restored = handle(shared, "open", json!({"path":root}))?;
    if restored["project"]["music"]["midi"][0]["notes"] != notes {
        return Err("Native reopen lost notes".into());
    }
    if restored["project"]["music"]["clips"][&tid]
        .as_array()
        .map(Vec::len)
        != Some(1)
    {
        return Err("Native reopen lost clips".into());
    }
    let flac = handle(shared, "music_export_encoded", json!({"format":"flac"}))?;
    let mp3 = handle(shared, "music_export_encoded", json!({"format":"mp3"}))?;
    if flac["receipt"]["lossless_pcm_match"] != true
        || mp3["receipt"]["lossy"] != true
        || flac["receipt"]["decoded_frames"].as_u64().unwrap_or(0) == 0
        || mp3["receipt"]["decoded_frames"].as_u64().unwrap_or(0) == 0
    {
        return Err("Native encoded exports were not verified".into());
    }
    let guard = shared.session.lock().map_err(error)?;
    let s = guard.as_ref().ok_or("Session absent")?;
    let raw = dsp::render(
        &s.audios,
        &s.project.mix,
        &s.project.automation,
        48000,
        false,
    )?;
    let export = s.root.join("exports/native.wav");
    audio::write_wav24(&export, &raw, 48000)?;
    let peak = raw.iter().flatten().fold(0f32, |a, b| a.max(b.abs()));
    if peak < 0.01 {
        return Err("Native export silent".into());
    }
    let profile=s.project.music.profile.clone();
    let baseline=s.project.clone();
    let clip=s.project.music.clips[&tid][0].clone();
    drop(guard);
    stempilot_separation::verify_model(&shared.model)?;
    let stem_start=std::time::Instant::now();
    let stems=handle(shared,"music_separate_event",json!({"id":tid,"clip_id":clip.id,"roles":["drums","bass","other","lead_vocal"],"mode":"auto","combine":false,"mute_original":true}))?;
    let stem_seconds=stem_start.elapsed().as_secs_f64();
    if stems["stem_receipt"]["tracks"].as_array().map(Vec::len)!=Some(4) || stems["project"]["music"]["clips"][&tid][0]["muted"]!=true{return Err("Packaged event separation failed".into());}
    let undo=handle(shared,"undo",json!({}))?;
    if undo["project"]["music"]!=serde_json::to_value(&baseline.music).map_err(|e|e.to_string())?||undo["project"]["tracks"]!=serde_json::to_value(&baseline.tracks).map_err(|e|e.to_string())?{return Err("Separation undo lost the original event or tracks".into());}
    handle(shared,"redo",json!({}))?;
    handle(shared,"save",json!({}))?;
    handle(shared,"new",json!({"parent":parent,"name":"After stems","sample_rate":48000}))?;
    let reopened_stems=handle(shared,"open",json!({"path":root}))?;
    if reopened_stems["project"]["music"]["clips"]!=stems["project"]["music"]["clips"]{return Err("Separated event roundtrip failed".into());}
    handle(shared,"ui_state",json!({"mode":"arrange","zoom":1,"selected_track":tid}))?;
    handle(shared,"save",json!({}))?;
    handle(shared,"new",json!({"parent":parent,"name":"Workspace persistence","sample_rate":48000}))?;
    let ui_reopened=handle(shared,"open",json!({"path":root}))?;
    if ui_reopened["ui_state"]["mode"]!="arrange" || ui_reopened["ui_state"]["selected_track"]!=tid {return Err("Project workspace selection did not survive reopen".into());}
    let console_e2e = run_console(shared, &parent)?;
    project::atomic_json(
        output,
        &json!({"workspace_arrange_persistence":true,"console_e2e":console_e2e,"native_os":std::env::consts::OS,"create":true,"pcm_independent":true,"midi_edit":true,"midi_undo_redo_audio":true,"audio_clip_edit":true,"source_preserved":true,"save_reopen":true,"midi_export":true,"wav_export":true,"flac_export":true,"mp3_export":true,"encoded_receipts":{"flac":flac["receipt"],"mp3":mp3["receipt"]},"wav_peak_linear":peak,"sample_rate":48000,"frames":raw.len(),"packaged_composer":true,"packaged_python":cfg!(windows),"source_fallback":false,"profile":profile,"packaged_separation_model":true,"event_separation":true,"separation_undo_redo_reopen":true,"event_separation_seconds":stem_seconds,"separation_fixture":"synthetic 75ms; not a quality benchmark","physical_recording":"pending","physical_playback":"pending","golden":"not sent to CI","ace_step":"Disabled"}),
    )
}


fn run_console(shared: &Shared, parent: &Path) -> Result<Value> {
    use stempilot_core::console::{Console, Channel, BusStrip, Lane, Point, Send};
    let initial=handle(shared,"new",json!({"parent":parent,"name":"Console E2E","sample_rate":48000}))?;
    let root=initial["path"].as_str().ok_or("Console path absent")?.to_owned();
    let paths=[parent.join("console-a.wav"),parent.join("console-b.wav")];
    for (i,path) in paths.iter().enumerate() {
        let frames: Vec<_>=(0..48000).map(|n| {let x=((n as f64 * (220.+110.*i as f64)/48000.)*std::f64::consts::TAU).sin() as f32*0.08;[x,x]}).collect();
        audio::write_wav24(path,&frames,48000)?;
    }
    let hashes=[audio::hash(&paths[0])?,audio::hash(&paths[1])?];
    let imported=handle(shared,"import",json!({"paths":paths}))?;
    let tracks=imported["project"]["tracks"].as_array().ok_or("Console tracks absent")?;
    let ids:Vec<_>=tracks.iter().filter_map(|t|t["id"].as_str().map(str::to_owned)).collect();
    if ids.len()!=2 { return Err("Console requires two imported tracks".into()); }
    let eq=plan::action(&ids[0],"eq","4.enabled",1.,"Native EQ fixture");
    let eq_gain=plan::action(&ids[0],"eq","4.gain",-3.,"Native EQ fixture");
    let gain=plan::action(&ids[0],"gain","gain",-3.,"Native gain fixture");
    let pan=plan::action(&ids[1],"pan","pan",0.25,"Native pan fixture");
    handle(shared,"manual",json!({"actions":[gain,pan,eq,eq_gain]}))?;
    let before=render_current(shared)?;
    let mut console=Console::default();
    console.buses.insert("bus:qa".into(),BusStrip{gain_db:-3.,..Default::default()});
    for id in &ids { console.channels.insert(id.clone(),Channel{output:Some("bus:qa".into()),sends:vec![Send{target:"fx_bus".into(),level_db:-18.,pre_fader:true,enabled:true}],lanes:vec![Lane{parameter:"fader_db".into(),enabled:true,points:vec![Point{time:0.,value:-12.},Point{time:1.,value:0.}]}],..Default::default()}); }
    let updated=handle(shared,"console_update",json!({"console":console,"expected":Console::default()}))?;
    let after=render_current(shared)?;
    if before==after {return Err("Console did not alter real graph".into());}
    if handle(shared,"console_update",json!({"console":Console::default(),"expected":Console::default()})).is_ok() {return Err("Stale console transaction accepted".into());}
    handle(shared,"undo",json!({}))?; if render_current(shared)?!=before {return Err("Console undo differs".into());}
    handle(shared,"redo",json!({}))?; if render_current(shared)?!=after {return Err("Console redo differs".into());}
    handle(shared,"transport",json!({"action":"play"}))?;
    handle(shared,"transport",json!({"action":"pause"}))?;
    let wav=handle(shared,"export",json!({"name":"ConsoleNative","sample_rate":48000}))?;
    let flac=handle(shared,"music_export_encoded",json!({"format":"flac"}))?;
    let mp3=handle(shared,"music_export_encoded",json!({"format":"mp3"}))?;
    handle(shared,"save",json!({}))?;
    handle(shared,"new",json!({"parent":parent,"name":"Close console","sample_rate":48000}))?;
    let reopened=handle(shared,"open",json!({"path":root}))?;
    if reopened["project"]["mix"]["console"]!=updated["project"]["mix"]["console"] || render_current(shared)?!=after {return Err("Console reopen differs".into());}
    if hashes != [audio::hash(&paths[0])?,audio::hash(&paths[1])?] {return Err("Console changed source audio".into());}
    Ok(json!({"two_imports":true,"track_gain_pan_eq":true,"bus_sends_automation":true,"undo_redo_sample_exact":true,"stale_transaction_rejected":true,"save_reopen_sample_exact":true,"source_hashes":hashes,"wav":wav,"flac":flac,"mp3":mp3,"physical_device_verified":false}))
}
