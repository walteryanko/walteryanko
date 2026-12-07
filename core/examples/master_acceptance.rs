//! Creates a copyright-free playable .stempilot fixture and real pre/master WAVs.
//! Run: cargo run --release -p stempilot-core --example master_acceptance -- /output/directory
use stempilot_core::{audio::{self,Audio},analysis,master_export::{self,ExportOptions},master_plan,loudness,project};
use std::{collections::BTreeMap,path::PathBuf,sync::Arc};
fn main()->Result<(),String>{
    let parent=PathBuf::from(std::env::args().nth(1).ok_or("Specify output directory")?);std::fs::create_dir_all(&parent).map_err(|e|e.to_string())?;
    let sr=48000;let frames=sr as usize*12;let mut rng=314159u32;
    let samples:Vec<[f32;2]>=(0..frames).map(|i|{let t=i as f64/sr as f64;let beat=t%0.5;
        rng^=rng<<13;rng^=rng>>17;rng^=rng<<5;let n=(rng as f64/u32::MAX as f64*2.-1.)*0.008*(-25.*(t%0.25)).exp();
        let kick=0.24*(-35.*beat).exp()*(std::f64::consts::TAU*(48.*beat+45.*(1.-(-30.*beat).exp())/30.)).sin();
        let bass=0.05*(std::f64::consts::TAU*110.*t).sin();let melody=0.04*(std::f64::consts::TAU*440.*t).sin()*(0.6+0.4*(std::f64::consts::TAU*t/3.).sin());
        [(kick+bass+melody+n)as f32,(kick+bass+melody*0.6-n)as f32]}).collect();
    let input=parent.join("Synthetic-Kick-Bass-Pad.wav");master_export::write_wav(&input,&samples,sr,"float32",false)?;
    let(root,mut p)=project::create(&parent,"StemPilot-2-Master-Acceptance",sr)?;let mut audios=BTreeMap::new();project::import(&root,&mut p,&mut audios,&[input])?;
    p.mix.master=0.;p.snapshot("Synthetic pre-master",None);
    let pre=master_export::render_mix(&p,&audios,"pre_master")?;let metrics=loudness::analyze_stereo(&pre,sr)?;
    let a=Audio { disk: None, samples:Arc::new(pre.iter().flatten().copied().collect()),channels:2,sr};let spectral=analysis::analyze(&a);
    let target=master_plan::target_preset("Streaming Balanced")?;
    let plan=master_plan::auto_master(&p.mix.mastering,&metrics,&spectral,&target,"Punchy")?;
    let state=master_plan::validate_plan(&p.mix.mastering,&plan,sr)?;
    let before=p.mix.clone();let index=p.version_index;
    p.mix.mastering=state;p.mix.master_target=target;p.master_plans.push(plan.clone());p.snapshot("Local Auto Master · reviewed QA fixture",None);p.versions.last_mut().unwrap().master_plan=Some(plan);
    let mastered=master_export::render_mix(&p,&audios,"master")?;assert_ne!(pre,mastered);
    p.restore(index)?;assert_eq!(p.mix,before);assert_eq!(pre,master_export::render_mix(&p,&audios,"pre_master")?);
    p.restore(index+1)?;project::save(&root,&p)?;
    let options=|mode:&str|ExportOptions{name:format!("QA-{mode}"),sample_rate:sr,format:"pcm24".into(),dither:true,mode:mode.into()};
    let(pre_path,_,pre_report)=master_export::export(&root,&p,&audios,&options("pre_master"))?;
    let(master_path,report_path,report)=master_export::export(&root,&p,&audios,&options("master"))?;
    let master_decoded=audio::decode(&master_path,20*1024*1024)?;assert_eq!(master_decoded.frames(),frames);
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"project":root,"pre_master":pre_path,"master":master_path,"report":report_path,"pre_lufs":pre_report.metrics.integrated_lufs,"master_lufs":report.metrics.integrated_lufs,"true_peak_dbtp":report.metrics.true_peak_dbtp,"different_audio":true,"history_restores":true,"perceptual_qa":"NOT_PERFORMED"})).unwrap());Ok(())
}
