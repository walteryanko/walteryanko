//! Real pinned-model tests. Run with STEMPILOT_MODEL=/path/to/model.bin
//! cargo test -p stempilot-separation --release --test integration -- --ignored --test-threads=1
use std::{fs, path::PathBuf};
use stempilot_core::{audio, project};
use stempilot_separation as sep;
mod support;

fn fixture(dir: &std::path::Path, seconds: f64) -> PathBuf {
    let path = dir.join("Synthetic-Music.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..(seconds * 44100.0) as usize {
        let t = i as f64 / 44100.0;
        let kick = (-(t % 0.5) * 28.0).exp() * (t * 55.0 * std::f64::consts::TAU).sin() * 0.2;
        let bass = (t * 82.4069 * std::f64::consts::TAU).sin() * 0.1;
        let tone = (t * 330.0 * std::f64::consts::TAU).sin() * 0.04;
        for pan in [0.7, 1.1] {
            writer
                .write_sample(((kick + bass + pan * tone) * 32767.0) as i16)
                .unwrap();
        }
    }
    writer.finalize().unwrap();
    path
}
fn model() -> PathBuf {
    PathBuf::from(
        std::env::var_os("STEMPILOT_MODEL")
            .expect("Set STEMPILOT_MODEL to the pinned HTDemucs weights"),
    )
}

#[test]
#[ignore = "Requires the real 84 MB model; exercises two overlapped inference segments"]
fn neural_separation_preserves_sources_alignment_and_project_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), 6.1);
    let original = audio::hash(&input).unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let mut progress = vec![];
    let stems = sep::separate(&input, &model(), &out, |p| {
        progress.push(p);
        false
    })
    .unwrap();
    assert_eq!(audio::hash(&input).unwrap(), original);
    assert_eq!(stems.len(), 4);
    assert!(progress.windows(2).all(|p| p[1] + 1e-6 >= p[0]));
    assert_eq!(*progress.last().unwrap(), 1.0);
    let mut hashes = std::collections::HashSet::new();
    for path in &stems {
        let a = audio::decode(path, 100_000_000).unwrap();
        assert_eq!((a.sr, a.channels, a.frames()), (44100, 2, 269010));
        assert!(a.samples.iter().all(|x| x.is_finite() && x.abs() < 2.0));
        assert!(a.samples.iter().any(|x| x.abs() > 1e-6));
        hashes.insert(audio::hash(path).unwrap());
    }
    assert_eq!(
        hashes.len(),
        4,
        "Separate model outputs, not duplicated input files"
    );
    let (root, mut p) = project::create(dir.path(), "Separated", 44100).unwrap();
    let mut audios = std::collections::BTreeMap::new();
    project::import(&root, &mut p, &mut audios, &stems).unwrap();
    project::save(&root, &p).unwrap();
    let (_, restored, restored_audio) = project::open(&root).unwrap();
    assert_eq!(restored.tracks.len(), 4);
    assert_eq!(restored_audio.len(), 4);
    let roles: Vec<_> = restored.tracks.iter().map(|t| t.role.as_str()).collect();
    assert!(roles.contains(&"lead_vocal") && roles.contains(&"bass") && roles.contains(&"drums"));
}

#[test]
#[ignore = "Requires real model; cancels after inference has started"]
fn cancellation_during_inference_removes_partial_stems() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), 0.3);
    let original = audio::hash(&input).unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let mut reached = 0.0f32;
    let result = sep::separate(&input, &model(), &out, |p| {
        reached = reached.max(p);
        p > 0.15
    });
    assert!(result.unwrap_err().contains("cancelada"));
    assert!(reached > 0.15);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
    assert_eq!(audio::hash(&input).unwrap(), original);
}

#[test]
#[ignore = "Requires real model; validates corrupt and overlong input before inference"]
fn invalid_audio_is_rejected_without_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("invalid.wav");
    fs::write(&input, b"broken").unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    assert!(sep::separate(&input, &model(), &out, |_| false).is_err());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
    let input = fixture(dir.path(), 600.001);
    assert!(sep::separate(&input, &model(), &out, |_| false)
        .unwrap_err()
        .contains("10 minutos"));
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
}

#[test]
#[ignore = "Requires real model; 600 s silence checks full resampling and WAV emission, not neural speed"]
fn ten_minute_silence_writes_four_complete_aligned_stems() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("ten-minutes.wav");
    support::silence(&input, 48_000, 2, 48_000 * 600);
    let hash = audio::hash(&input).unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let mut last = 0.0f32;
    let stems = sep::separate(&input, &model(), &out, |progress| {
        assert!(progress + 1e-6 >= last);
        last = progress;
        false
    }).unwrap();
    assert_eq!(stems.len(), 4);
    assert_eq!(last, 1.0);
    for stem in &stems {
        let decoded = audio::decode(stem, sep::INPUT_PCM_BUDGET).unwrap();
        assert_eq!((decoded.sr, decoded.channels, decoded.frames()), (44_100, 2, 26_460_000));
        assert!(decoded.samples.iter().all(|sample| *sample == 0.0));
    }
    assert_eq!(audio::hash(&input).unwrap(), hash);
}

#[test]
#[ignore = "Real bundled neural model + full review-first core pipeline; no Windows device or listening claim"]
fn full_auto_neural_to_review_resume_apply_and_real_master_export(){
    use stempilot_core::{full_auto as fa,master_export};
    let dir=tempfile::tempdir().unwrap();let input=fixture(dir.path(),6.1);let before=audio::hash(&input).unwrap();let (root,mut p)=project::create(dir.path(),"Full Auto real model QA",44100).unwrap();let work=root.join("separation").join("qa");fs::create_dir(&work).unwrap();
    let started=std::time::Instant::now();let stems=sep::separate(&input,&model(),&work,|_|false).unwrap();let inference=started.elapsed().as_secs_f64();let mut audios=std::collections::BTreeMap::new();project::import(&root,&mut p,&mut audios,&stems).unwrap();
    let original=p.mix.clone();let mut journal=fa::FullAutoSession::new("NATURAL").unwrap();journal.complete("preparing");journal.complete("separating");journal.source_sha256=Some(before.clone());journal.expected_fingerprint=fa::fingerprint(&p).unwrap();for f in &stems{journal.artifacts.push(fa::Artifact{file:format!("separation/qa/{}",f.file_name().unwrap().to_string_lossy()),sha256:audio::hash(f).unwrap(),bytes:fs::metadata(f).unwrap().len()});}p.full_auto=Some(journal);
    fa::run_remaining(&mut p,&audios,&mut |p|project::save(&root,p),&mut ||false).unwrap();assert_eq!(p.mix,original);assert_eq!(p.full_auto.as_ref().unwrap().phase,"ready_for_review");let (_,mut reopened,audios)=project::open(&root).unwrap();let proposed=fa::candidate(&reopened,true).unwrap();let expected=master_export::render_mix(&proposed,&audios,"master").unwrap();assert_ne!(expected,master_export::render_mix(&reopened,&audios,"master").unwrap());
    fa::apply(&mut reopened,"mix").unwrap();fa::apply(&mut reopened,"master").unwrap();assert_eq!(expected,master_export::render_mix(&reopened,&audios,"master").unwrap());let opts=master_export::ExportOptions{name:"Full-Auto-QA".into(),sample_rate:44100,format:"pcm24".into(),dither:true,mode:"master".into()};let(file,_,report)=master_export::export(&root,&reopened,&audios,&opts).unwrap();let decoded=audio::decode(&file,64*1024*1024).unwrap();assert_eq!(decoded.frames(),expected.len());assert!(!report.sample_clipping);assert!(report.metrics.integrated_lufs.is_some());assert_eq!(audio::hash(&input).unwrap(),before);println!("real neural duration 6.1 s; separation {inference:.3} s; READY FOR REVIEW, reopen, independent apply, actual WAV export PASS");
}
