use std::collections::BTreeMap;
use stempilot_core::{audio,music,project,stem_studio,id};

#[test]
fn event_stems_align_mute_undo_reopen_and_preserve_source(){
    let tmp=tempfile::tempdir().unwrap();let(root,mut p)=project::create(tmp.path(),"Stems ação",48000).unwrap();let input=tmp.path().join("song.wav");
    audio::write_wav24(&input,&vec![[0.2,-0.1];48000],48000).unwrap();let hash=audio::hash(&input).unwrap();let mut audios=BTreeMap::new();
    project::import(&root,&mut p,&mut audios,&[input.clone()]).unwrap();let tid=p.tracks[0].id.clone();
    let clip=music::AudioClip{id:id(),start:1.25,offset:0.25,length:0.5,gain:0.,fade_in:0.,fade_out:0.,muted:false};p.music.clips.insert(tid.clone(),vec![clip.clone()]);
    p.snapshot("Before separation",None);let before=p.version_index;let history=serde_json::to_value(&p.versions).unwrap();
    let region=tmp.path().join("region.wav");stem_studio::render_event(&root,&p,&tid,&clip,&region).unwrap();let a=audio::decode(&region,10*1024*1024).unwrap();assert_eq!(a.frames(),24000);
    let mut outputs=vec![];for (i,role) in ["drums","bass","other","lead_vocal"].iter().enumerate(){let file=tmp.path().join(format!("{role}.wav"));audio::write_wav24(&file,&vec![[0.01*(i+1)as f32,-0.02*(i+1)as f32];24000],48000).unwrap();outputs.push((role.to_string(),file));}
    let ids=stem_studio::insert(&root,&mut p,&mut audios,&tid,&clip.id,&outputs,true).unwrap();assert_eq!(ids.len(),4);assert!(p.music.clips[&tid][0].muted);
    assert_eq!(p.version_index,before);assert_eq!(serde_json::to_value(&p.versions).unwrap(),history);
    assert_eq!(audios[&tid].frame(70000),[0.,0.]);
    for stem in &ids{assert_eq!(p.music.clips[stem][0].start,1.25);assert_eq!(audios[stem].frame(0),[0.,0.]);assert!(audios[stem].frame(62000)[0]>0.);}
    p.snapshot("After separation",None);assert_eq!(p.version_index,before+1);project::save(&root,&p).unwrap();let(_,mut opened,_)=project::open(&root).unwrap();assert!(opened.music.clips[&tid][0].muted);opened.restore(opened.version_index-1).unwrap();assert!(!opened.music.clips[&tid][0].muted);assert_eq!(opened.tracks.len(),1);assert_eq!(audio::hash(&input).unwrap(),hash);
}
#[test]
fn wrong_duration_cannot_modify_project(){
    let tmp=tempfile::tempdir().unwrap();let(root,mut p)=project::create(tmp.path(),"Invalid",48000).unwrap();let input=tmp.path().join("song.wav");audio::write_wav24(&input,&vec![[0.2,0.2];4800],48000).unwrap();let mut a=BTreeMap::new();project::import(&root,&mut p,&mut a,&[input]).unwrap();let tid=p.tracks[0].id.clone();let before=serde_json::to_value(&p).unwrap();
    let bad=tmp.path().join("bad.wav");audio::write_wav24(&bad,&vec![[0.1,0.1];480],48000).unwrap();assert!(stem_studio::insert(&root,&mut p,&mut a,&tid,&format!("source-{tid}"),&[("drums".into(),bad)],true).is_err());assert_eq!(serde_json::to_value(&p).unwrap(),before);
}
#[test]
fn legacy_clips_default_to_audible_and_cache_identity_tracks_model_parameters(){
    let c:music::AudioClip=serde_json::from_value(serde_json::json!({"id":"old","start":0.,"offset":0.,"length":1.,"gain":0.,"fade_in":0.,"fade_out":0.})).unwrap();assert!(!c.muted);
    let a=stem_studio::cache_key(&serde_json::json!({"audio":"same","model":"v1","mode":"hq"})).unwrap();let b=stem_studio::cache_key(&serde_json::json!({"audio":"same","model":"v1","mode":"fast"})).unwrap();assert_ne!(a,b);
}
