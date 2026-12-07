use stempilot_core::{audio::Audio, *, master_plan::*, master_analysis};
use std::{collections::BTreeMap,sync::Arc};
#[test]
fn measured_target_fit_is_reviewable_and_does_not_mutate_project() {
    for target_lufs in [-14.,-8.,-4.] {
        let mut p=Project::new("Fit QA",48000); let id=id(); p.mix.tracks.insert(id.clone(),Processing::default());
        let a=Audio{disk:None,sr:48000,channels:2,samples:Arc::new((0..48000*3).flat_map(|i|{let s=(0.04*(std::f64::consts::TAU*1000.*i as f64/48000.).sin()) as f32;[s,s]}).collect())};
        let audios=BTreeMap::from([(id,a)]);let before=serde_json::to_value(&p).unwrap();
        let (m,s)=master_analysis::measure(&p,&audios,"master",&mut || false).unwrap();
        let t=MasterTarget{name:"Custom".into(),integrated_lufs:target_lufs,true_peak_dbtp:-0.1};
        let plan=auto_master(&p.mix.mastering,&m,&s,&t,"natural").unwrap();
        let fitted=master_analysis::fit_loudness(&p,&audios,&plan,&t,&mut || false,&mut |_,_| {}).unwrap();
        assert_eq!(serde_json::to_value(&p).unwrap(),before);
        p.mix.mastering=validate_plan(&p.mix.mastering,&fitted,48000).unwrap();
        let (out,_)=master_analysis::measure(&p,&audios,"master",&mut || false).unwrap();
        assert!((out.integrated_lufs.unwrap()-target_lufs).abs()<0.25,"{} != {target_lufs}",out.integrated_lufs.unwrap());
        assert!(out.true_peak_dbtp.unwrap()<=-0.05);assert_eq!(out.clipped_samples,0);
    }
}
