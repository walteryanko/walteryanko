//! Event-level separation integration. Inference stays in the existing provider.
use crate::{audio::{self,Audio},music::{self,AudioClip},project,Project,Result};
use std::{collections::BTreeMap,path::{Path,PathBuf}};
pub fn cache_key(value:&serde_json::Value)->Result<String>{
    use sha2::{Digest,Sha256};
    Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(value).map_err(|e|e.to_string())?)))
}

pub fn event(project:&Project,track_id:&str,clip_id:&str)->Result<AudioClip>{
    let track=project.tracks.iter().find(|t|t.id==track_id).ok_or("Pista de origem ausente")?;
    if project.music.midi.iter().any(|t|t.id==track_id){return Err("Selecione um evento de áudio".into());}
    if let Some(clips)=project.music.clips.get(track_id){return clips.iter().find(|c|c.id==clip_id).cloned().ok_or("Evento de origem ausente".into());}
    if clip_id!=format!("source-{track_id}"){return Err("Evento padrão inválido".into());}
    Ok(AudioClip{id:clip_id.into(),start:0.,offset:0.,length:track.duration,gain:0.,fade_in:0.,fade_out:0.,muted:false})
}
pub fn render_event(root:&Path,p:&Project,track_id:&str,c:&AudioClip,out:&Path)->Result<()> {
    let track=p.tracks.iter().find(|t|t.id==track_id).ok_or("Pista ausente")?;
    let file=project::safe_audio(root,&track.file)?;
    let (source,_)=crate::pcm_cache::load(root,&file,&track.sha256,p.sample_rate)?;
    if c.length<=0.||c.length>600.||c.offset<0.||c.offset+c.length>source.duration()+1./p.sample_rate as f64{return Err("Região de separação inválida (máximo 10 minutos)".into());}
    let sr=p.sample_rate;let frames=(c.length*sr as f64).round() as usize;let offset=(c.offset*sr as f64).round() as usize;let mut i=0;
    music::publish_float_wav(out,sr,frames,||{let time=i as f64/sr as f64;let value=source.frame(offset+i);i+=1;
        let env=if c.fade_in>0.{(time/c.fade_in).min(1.)}else{1.}*if c.fade_out>0.{((c.length-time)/c.fade_out).min(1.)}else{1.};
        [(value[0]*env*crate::amp(c.gain))as f32,(value[1]*env*crate::amp(c.gain))as f32]
    })
}
/// Validate every stem before importing. A caller publishes one project snapshot.
pub fn insert(root:&Path,p:&mut Project,audios:&mut BTreeMap<String,Audio>,source_id:&str,clip_id:&str,outputs:&[(String,PathBuf)],mute:bool)->Result<Vec<String>>{
    let original=event(p,source_id,clip_id)?;
    if outputs.is_empty()||outputs.len()>4{return Err("Selecione entre uma e quatro stems".into());}
    if p.tracks.len()+outputs.len()>24{return Err("Limite: 24 stems por projeto".into());}
    crate::memory::ensure_track_capacity(p.tracks.len()+outputs.len())?;
    let mut prepared=vec![];
    for (role,path) in outputs{
        if !["lead_vocal","drums","bass","other","combined"].contains(&role.as_str()){return Err("Categoria de stem inválida".into());}
        let hash=audio::hash(path)?;
        let (a,_)=crate::pcm_cache::load(root,path,&hash,p.sample_rate)?;
        if a.channels!=2||((a.frames()as f64)-(original.length*p.sample_rate as f64).round()).abs()>2.{return Err("Stem com canais ou duração incompatíveis; sessão preservada".into());}
        a.check()?;prepared.push((role.clone(),path.clone(),hash));
    }
    let mut next=p.clone();let mut next_audio=audios.clone();let mut inserted=vec![];
    for (role,path,hash) in prepared{
        // Repeated separation reuses source bytes but creates independent tracks/events.
        let previous=next.tracks.iter().find(|t|t.sha256==hash).cloned();
        let tid=if let Some(mut existing)=previous{
            existing.id=crate::id();existing.color=next.tracks.len();let tid=existing.id.clone();
            let source=project::safe_audio(root,&existing.file)?;
            let (a,_)=crate::pcm_cache::load(root,&source,&existing.sha256,next.sample_rate)?;
            next_audio.insert(tid.clone(),a);next.mix.tracks.entry(tid.clone()).or_default();next.tracks.push(existing);tid
        }else{
            let ids:Vec<_>=next.tracks.iter().map(|t|t.id.clone()).collect();
            project::import(root,&mut next,&mut next_audio,&[path])?;
            next.tracks.iter().find(|t|!ids.contains(&t.id)).map(|t|t.id.clone()).ok_or("Stem não importada; nenhuma edição aplicada")?
        };
        let t=next.tracks.iter_mut().find(|t|t.id==tid).ok_or("Stem não importada")?;t.role=if role=="combined"{"other".into()}else{role.clone()};
        t.name=format!("{} · stems",match role.as_str(){"lead_vocal"=>"Voz","drums"=>"Bateria","bass"=>"Baixo","combined"=>"Combinadas",_=>"Outros"});
        next.music.clips.entry(tid.clone()).or_default().push(AudioClip{id:crate::id(),start:original.start,offset:0.,length:original.length,gain:0.,fade_in:0.,fade_out:0.,muted:false});
        inserted.push(tid);
    }
    if mute {
        let cs=next.music.clips.entry(source_id.into()).or_insert_with(||vec![original.clone()]);
        if let Some(c)=cs.iter_mut().find(|c|c.id==clip_id){c.muted=true;}
    }
    // import() snapshots each file and updates old mix versions. This operation
    // owns one transaction: restore the untouched history before caller snapshot.
    project::sync_routing(&mut next);music::materialize_clips(root,&mut next,&mut next_audio)?;
    next.versions=p.versions.clone();next.version_index=p.version_index;
    next.loop_start=p.loop_start;next.loop_end=p.loop_end;
    *p=next;*audios=next_audio;Ok(inserted)
}
