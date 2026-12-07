use super::*;
fn memory() -> Value {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Memory {
            length: u32,
            load: u32,
            total: u64,
            available: u64,
            total_page: u64,
            available_page: u64,
            total_virtual: u64,
            available_virtual: u64,
            extended: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(s: *mut Memory) -> i32;
        }
        let mut m: Memory = unsafe { std::mem::zeroed() };
        m.length = std::mem::size_of::<Memory>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
            return json!({"total_bytes":m.total,"available_bytes":m.available});
        }
    }
    Value::Null
}
fn webview_version() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        for hive in ["HKCU", "HKLM"] {
            let key=format!("{hive}\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{{F1E7E67E-3D52-4b70-8B50-359BC588530D}}");
            if let Ok(r) = std::process::Command::new("reg.exe")
                .args(["query", &key, "/v", "pv"])
                .creation_flags(0x08000000)
                .output()
            {
                if r.status.success() {
                    if let Some(v) =
                        String::from_utf8_lossy(&r.stdout)
                            .split_whitespace()
                            .find(|s| {
                                s.matches('.').count() == 3
                                    && s.chars().all(|c| c.is_ascii_digit() || c == '.')
                            })
                    {
                        return Some(v.into());
                    }
                }
            }
        }
    }
    None
}
pub(super) fn report(shared: &Shared, export: bool) -> Result<Value> {
    let (schema, tracks, flags, phase, root) = {
        let g = shared.session.lock().map_err(error)?;
        match g.as_ref() {
            Some(s) => (
                Some(s.project.format_version),
                s.project.tracks.len(),
                Some(s.project.feature_flags.clone()),
                s.project.full_auto.as_ref().map(|f| f.phase.clone()),
                s.root.clone(),
            ),
            None => (None, 0, None, None, shared.config.clone()),
        }
    };
    let probe = root.join(format!(".diagnostic-{}.tmp", id()));
    let writable = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut f| {
            f.write_all(b"StemPilot write probe")?;
            f.sync_all()
        })
        .is_ok();
    let _ = fs::remove_file(probe);
    let model_ok = stempilot_separation::verify_model(&shared.model).is_ok();
    let status = shared.player.status.lock().map_err(error)?.clone();
    let settings = shared.settings.lock().map_err(error)?.clone();
    let mut proc = stempilot_core::mastering::MasterProcessor::new(
        &stempilot_core::mastering::MasterState::default(),
        48000,
    )?;
    let bypass_ok = proc.process([0.125, -0.25]) == [0.125, -0.25];
    let mut meter = loudness::LoudnessAnalyzer::new(48000, 2)?;
    for block in 0..40 {
        let samples: Vec<f32> = (0..4800)
            .flat_map(|i| {
                let v = (amp(-18.)
                    * (std::f64::consts::TAU * 1000. * (block * 4800 + i) as f64 / 48000.).sin())
                    as f32;
                [v, v]
            })
            .collect();
        meter.push_interleaved(&samples)?;
    }
    let metrics = meter.finish()?;
    let log = fs::read_to_string(shared.config.join("studio.log")).unwrap_or_default();
    let report = json!({"report_version":1,"app_version":env!("CARGO_PKG_VERSION"),"beta":true,"os_family":std::env::consts::OS,"architecture":std::env::consts::ARCH,
        "logical_cpus":std::thread::available_parallelism().map(|n|n.get()).ok(),"memory":memory(),"webview2_version":webview_version(),
        "separation_engine":{"selection":performance::status(shared).ok().map(|v|v["selection"].clone()),"hardware":stempilot_separation::hardware::detect(),"capabilities":stempilot_separation::engine::capabilities(),"lifecycle":stempilot_separation::kernel::lifecycle()},
        "audio":{"device_available":crate::playback::output_devices().map(|d|d.contains(&status.device)).unwrap_or(false)&&status.error.is_none(),"sample_rate":status.sample_rate,"buffer_frames":status.buffer_frames,"underrun_frames":status.underrun_frames,"callback_frames":status.callback_frames,"driver_error":status.error.is_some()},
        "model_integrity":model_ok,"local_separation_available":model_ok,"project_write_access":writable,"project_schema":schema,"track_count":tracks,"full_auto_phase":phase,"feature_flags":flags,
        "ai":{"enabled":settings.enabled,"key_configured":get_key().is_ok(),"provider":"OpenAI","paid_request_executed":false},
        "self_tests":{"master_bypass":bypass_ok,"loudness_calibration":metrics.integrated_lufs.is_some_and(|v|(v+18.).abs()<0.06)},
        "events":support::sanitized_events(&log),"excluded":["audio","prompts","track_names","project_name","personal_paths","API_keys","raw_logs"],"human_listening":"NOT LISTENED","windows_hardware_acceptance":"NOT PERFORMED BY SELF TEST"});
    if export {
        let folder = shared.config.join("support");
        fs::create_dir_all(&folder).map_err(|_| "Pasta de suporte indisponível")?;
        let path = folder.join(format!("StemPilot-Support-{}.json", id()));
        project::atomic_json(&path, &report)?;
        return Ok(json!({"report":report,"path":path.to_string_lossy()}));
    }
    Ok(json!({"report":report}))
}
