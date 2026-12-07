#![allow(dead_code)]
extern crate self as stempilot_separation;
include!(concat!(env!("OUT_DIR"), "/model_metadata.rs"));
#[path = "../../../../../../separation/src/limits.rs"]
mod limits;
pub use limits::{decode_input, INPUT_PCM_BUDGET, MAX_SECONDS};
#[path = "../../original.rs"]
mod original;

#[cfg(test)]
mod supplied_mp3 {
    use super::*;
    use stempilot_core::{audio, project};
    struct Temporary(std::path::PathBuf);
    impl Drop for Temporary { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.0); } }
    fn input() -> std::path::PathBuf { std::env::var_os("STEMPILOT_QA_MP3").expect("Set STEMPILOT_QA_MP3 to the user-supplied local MP3").into() }
    #[test]
    #[ignore = "Local user-supplied MP3; never distributed in source fixtures"]
    fn supplied_master_import_analyze_and_reopen_preserve_every_frame() {
        let input=input();let before=audio::hash(&input).unwrap();
        let temp=Temporary(std::env::temp_dir().join(format!("stempilot-mp3-qa-{}",stempilot_core::id())));
        std::fs::create_dir_all(temp.0.join("audio")).unwrap();
        let metadata=original::copy_and_analyze(&input,&temp.0).unwrap();
        assert_eq!(metadata.sha256,before);
        let a=original::load(&temp.0,44100,160*1024*1024).unwrap();
        assert_eq!(a.frames(),13_195_008);assert_eq!(a.channels,2);
        assert_eq!(a.sr,44100);assert_eq!(a.duration(),metadata.analysis.duration_seconds);
        assert!(a.samples.iter().all(|s|s.is_finite()));
        assert_eq!(audio::hash(&input).unwrap(),before);
    }
    #[test]
    #[ignore = "Local user-supplied MP3; never distributed in source fixtures"]
    fn supplied_regular_stem_import_save_and_reopen_preserve_source() {
        let input=input();let before=audio::hash(&input).unwrap();
        let temp=Temporary(std::env::temp_dir().join(format!("stempilot-stem-qa-{}",stempilot_core::id())));
        std::fs::create_dir_all(&temp.0).unwrap();
        let (root,mut p)=project::create(&temp.0,"MP3 compatibility QA",44100).unwrap();
        let mut audios=std::collections::BTreeMap::new();
        project::import(&root,&mut p,&mut audios,&[input.clone()]).unwrap();
        project::save(&root,&p).unwrap();
        let (_,reopened,reloaded)=project::open(&root).unwrap();
        assert_eq!(reopened.tracks.len(),1);assert_eq!(reopened.tracks[0].sha256,before);
        assert_eq!(reloaded.values().next().unwrap().frames(),13_195_008);
        assert_eq!(audio::hash(&input).unwrap(),before);
    }
}
