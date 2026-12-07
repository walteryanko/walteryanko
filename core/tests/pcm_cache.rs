use std::{collections::BTreeMap, fs};
use stempilot_core::{audio, pcm_cache, project};
fn fixture(dir: &std::path::Path, sr: u32, ch: u16) -> std::path::PathBuf {
    let p = dir.join(format!("Ô, Érica synthetic {sr}-{ch}.wav"));
    let mut w = hound::WavWriter::create(&p, hound::WavSpec { sample_rate: sr, channels: ch, bits_per_sample: 24, sample_format: hound::SampleFormat::Int }).unwrap();
    for n in 0..(sr as usize * 2 + 7) { for c in 0..ch {
        w.write_sample(((n as f64 * (0.08 + c as f64 * 0.03)).sin() * 1_000_000.) as i32).unwrap();
    }}
    w.finalize().unwrap(); p
}
#[test]
fn cache_matches_resident_decoder_and_sinc_in_both_rates_and_channels() {
    let dir = tempfile::tempdir().unwrap();
    for sr in [44100, 48000] { for ch in [1, 2] { for target in [44100, 48000] {
        let p = fixture(dir.path(), sr, ch);
        let hash = audio::hash(&p).unwrap();
        let resident = audio::resample(&audio::decode(&p, 4*1024*1024).unwrap(), target);
        let (disk, rate) = pcm_cache::load(dir.path(), &p, &hash, target).unwrap();
        assert_eq!(rate, sr); assert_eq!(disk.frames(), resident.frames());
        assert!(disk.samples.is_empty()); assert!(disk.bytes() <= 256*1024);
        for n in 0..disk.frames() { assert_eq!(disk.frame(n), resident.frame(n), "{sr}/{target}/{ch} @ {n}"); }
        assert_eq!(disk.frame(disk.frames()), [0.;2]); disk.check().unwrap();
        let b = disk.clone();
        for n in [0, 32767, 32768, disk.frames()-1, 5, 100] { assert_eq!(b.frame(n), disk.frame(n)); }
        let a = stempilot_core::loudness::analyze(&disk).unwrap();
        let b = stempilot_core::loudness::analyze(&resident).unwrap();
        assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
    }}}
}
#[test]
fn corrupt_or_missing_cache_is_rebuilt_without_modifying_originals() {
    let dir = tempfile::tempdir().unwrap(); let p = fixture(dir.path(), 48000, 2);
    let sha = audio::hash(&p).unwrap();
    let (a, _) = pcm_cache::load(dir.path(), &p, &sha, 48000).unwrap();
    let expected = a.frame(49999); drop(a);
    let cache = dir.path().join(format!("cache/pcm-v1-{sha}-48000.bin"));
    fs::write(&cache, b"broken").unwrap();
    let (b, _) = pcm_cache::load(dir.path(), &p, &sha, 48000).unwrap(); assert_eq!(b.frame(49999), expected); drop(b);
    fs::remove_file(cache).unwrap();
    let (c, _) = pcm_cache::load(dir.path(), &p, &sha, 48000).unwrap(); assert_eq!(c.frame(49999), expected);
    assert_eq!(audio::hash(&p).unwrap(), sha);
}
#[test]
fn cancellation_and_zero_byte_input_do_not_publish_partial_caches() {
    let dir = tempfile::tempdir().unwrap(); let p = fixture(dir.path(), 44100, 2);
    let sha = audio::hash(&p).unwrap(); let mut calls = 0;
    let result = pcm_cache::load_controlled(dir.path(), &p, &sha, 48000, &mut || { calls += 1; calls > 2 }, &mut |_| {});
    assert!(result.is_err()); assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(), 0);
    let zero = dir.path().join("zero.wav"); fs::write(&zero, []).unwrap();
    assert!(pcm_cache::load(dir.path(), &zero, &audio::hash(&zero).unwrap(), 48000).is_err());
    assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(), 0);
    assert_eq!(audio::hash(&p).unwrap(), sha);
}
#[test]
fn project_reopen_is_disk_backed_and_invalid_import_is_transactional() {
    let dir = tempfile::tempdir().unwrap(); let file = fixture(dir.path(), 48000, 2);
    let (root, mut p) = project::create(dir.path(), "Cache QA", 48000).unwrap();
    let mut audios = BTreeMap::new(); project::import(&root, &mut p, &mut audios, &[file.clone()]).unwrap(); project::save(&root, &p).unwrap();
    let old = serde_json::to_value(&p).unwrap();
    let bad = dir.path().join("bad.wav"); fs::write(&bad, b"not a wav").unwrap();
    assert!(project::import(&root, &mut p, &mut audios, &[bad]).is_err()); assert_eq!(serde_json::to_value(&p).unwrap(), old);
    let (_, opened, loaded) = project::open(&root).unwrap(); assert_eq!(serde_json::to_value(opened).unwrap(), old);
    assert!(loaded.values().all(|a| a.disk.is_some() && a.samples.is_empty()));
    assert_eq!(audios.values().next().unwrap().frame(50000), loaded.values().next().unwrap().frame(50000));
}
#[test]
fn cache_read_failure_is_not_treated_as_valid_silence() {
    let dir = tempfile::tempdir().unwrap(); let p = fixture(dir.path(), 48000, 2); let sha = audio::hash(&p).unwrap();
    let (a, _) = pcm_cache::load(dir.path(), &p, &sha, 48000).unwrap();
    fs::write(dir.path().join(format!("cache/pcm-v1-{sha}-48000.bin")), []).unwrap();
    assert!(a.frame(0)[0].is_nan()); assert!(a.check().is_err());
    assert!(stempilot_core::loudness::analyze(&a).is_err());
}

#[test]
fn missing_or_invalid_manifest_recovers_valid_previous_state() {
    for missing in [false, true] {
        let dir=tempfile::tempdir().unwrap(); let file=fixture(dir.path(),48000,2);
        let (root,mut p)=project::create(dir.path(),"Recovery",48000).unwrap(); let mut audio=BTreeMap::new();
        project::import(&root,&mut p,&mut audio,&[file]).unwrap(); project::save(&root,&p).unwrap();
        project::save(&root,&p).unwrap();
        let expected=serde_json::to_value(&p).unwrap();
        if missing { fs::remove_file(root.join("project.json")).unwrap(); } else { fs::write(root.join("project.json"),b"{ interrupted").unwrap(); }
        let (_,recovered,sources)=project::open(&root).unwrap();
        assert_eq!(serde_json::to_value(&recovered).unwrap(),expected); assert_eq!(sources.len(),1);
        assert!(root.join("cache/recovery.json").exists());
        project::save(&root,&recovered).unwrap(); assert_eq!(serde_json::to_value(project::open(&root).unwrap().1).unwrap(),expected);
    }
}
#[test]
fn rendered_analysis_is_bounded_and_temp_is_cleaned_on_cancel() {
    let dir=tempfile::tempdir().unwrap(); let mut n=0;
    let result=pcm_cache::with_rendered_audio(dir.path(),48000,96000,&mut || false,&mut |_| {},&mut || { n+=1;[0.1,0.1] },|a| {assert!(a.bytes()<=256*1024);assert!(a.samples.is_empty());Ok(a.frames())}).unwrap();
    assert_eq!(result,96000);assert_eq!(n,96000);assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(),0);
    assert!(pcm_cache::with_rendered_audio(dir.path(),48000,96000,&mut || true,&mut |_| {},&mut || [0.,0.],|_| Ok(())).is_err());
    assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(),0);
}
#[test]
fn memory_budget_depends_on_tracks_not_duration() {
    for tracks in [8,12,24,128] {stempilot_core::memory::ensure_track_capacity(tracks).unwrap();}
    assert!(stempilot_core::memory::ensure_track_capacity(usize::MAX).is_err());
}
#[test]
fn cancelled_export_never_leaves_a_publishable_wav() {
    let dir=tempfile::tempdir().unwrap();let file=fixture(dir.path(),48000,2);
    let (root,mut p)=project::create(dir.path(),"Cancel export",48000).unwrap();let mut a=BTreeMap::new();project::import(&root,&mut p,&mut a,&[file]).unwrap();
    let opt=stempilot_core::master_export::ExportOptions{name:"Cancelled".into(),sample_rate:48000,format:"pcm24".into(),dither:true,mode:"master".into()};
    for limit in [1,10,50] {let mut steps=0;let r=stempilot_core::master_export::export_controlled(&root,&p,&a,&opt,&mut || {steps+=1;steps>limit},&mut |_,_,_| {});assert!(r.is_err());assert_eq!(fs::read_dir(root.join("exports")).unwrap().count(),0);}
    project::open(&root).unwrap();
}

#[test]
fn future_schema_is_not_silently_replaced_by_an_old_backup() {
    let d=tempfile::tempdir().unwrap();let (root,mut p)=project::create(d.path(),"future",48000).unwrap();project::save(&root,&p).unwrap();p.format_version=99;
    let bytes=serde_json::to_vec(&p).unwrap();fs::write(root.join("project.json"),&bytes).unwrap();
    assert!(project::open(&root).is_err());assert_eq!(fs::read(root.join("project.json")).unwrap(),bytes);assert!(!root.join("cache/recovery.json").exists());
}

#[test]
#[cfg(unix)]
fn project_cache_and_audio_cannot_escape_through_links() {
    let d=tempfile::tempdir().unwrap();let outside=tempfile::tempdir().unwrap();let (root,mut p)=project::create(d.path(),"confinement",48000).unwrap();
    let f=fixture(d.path(),48000,2);let mut a=BTreeMap::new();
    fs::remove_dir(root.join("cache")).unwrap();std::os::unix::fs::symlink(outside.path(),root.join("cache")).unwrap();
    assert!(project::import(&root,&mut p,&mut a,&[f]).is_err());assert!(p.tracks.is_empty());assert_eq!(fs::read_dir(outside.path()).unwrap().count(),0);
}

#[test]
fn separation_cache_is_an_authorized_project_directory() {
    let d=tempfile::tempdir().unwrap();
    let (root,_)=project::create(d.path(),"Full Auto",48000).unwrap();
    assert_eq!(project::private_dir(&root,"separation").unwrap(),root.join("separation"));
    assert!(project::private_dir(&root,"../separation").is_err());
    assert!(project::private_dir(&root,"untrusted").is_err());
    #[cfg(unix)] {
        let outside=tempfile::tempdir().unwrap();
        fs::remove_dir(root.join("separation")).unwrap();
        std::os::unix::fs::symlink(outside.path(),root.join("separation")).unwrap();
        assert!(project::private_dir(&root,"separation").is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(),0);
    }
}
