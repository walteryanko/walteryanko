use std::collections::BTreeMap;
use stempilot_core::{audio,music,project};
#[test]
fn cursor_recording_is_one_transaction_and_survives_undo_reopen() {
    let temp=tempfile::tempdir().unwrap();
    let (root,mut p)=project::create(temp.path(),"recording",48000).unwrap();
    let source=temp.path().join("capture.wav");
    let frames=vec![[0.125,-0.125];4800];
    audio::write_wav24(&source,&frames,48000).unwrap();
    let hash=audio::hash(&source).unwrap();
    let mut audios=BTreeMap::new();let count=p.versions.len();
    let id=music::import_recording(&root,&mut p,&mut audios,&source,0.25).unwrap();
    assert_eq!(p.versions.len(),count+1);
    assert_eq!(p.music.clips[&id][0].start,0.25);
    assert_eq!(audios[&id].frame(11999),[0.,0.]);
    assert!((audios[&id].frame(12000)[0]-0.125).abs()<1e-6);
    assert!((audios[&id].frame(12000)[1]+0.125).abs()<1e-6);
    project::save(&root,&p).unwrap();
    let (_,mut q,a)=project::open(&root).unwrap();
    assert_eq!(q.music.clips,p.music.clips);
    assert_eq!(a[&id].frame(12000),audios[&id].frame(12000));
    q.restore(count-1).unwrap();assert!(q.tracks.is_empty());assert!(q.music.clips.is_empty());
    q.restore(count).unwrap();assert_eq!(q.music.clips[&id][0].start,0.25);
    assert_eq!(audio::hash(&source).unwrap(),hash);
}
#[test]
fn recording_rejects_invalid_placement_without_session_mutation() {
    let temp=tempfile::tempdir().unwrap();let(root,mut p)=project::create(temp.path(),"safe",48000).unwrap();
    let source=temp.path().join("capture.wav");audio::write_wav24(&source,&vec![[0.125,0.125];4800],48000).unwrap();
    let before=serde_json::to_value(&p).unwrap();let mut audios=BTreeMap::new();
    for start in [f64::NAN,f64::INFINITY,-1.,1800.,1799.99] {
        assert!(music::import_recording(&root,&mut p,&mut audios,&source,start).is_err());
        assert_eq!(serde_json::to_value(&p).unwrap(),before);assert!(audios.is_empty());
    }
}
