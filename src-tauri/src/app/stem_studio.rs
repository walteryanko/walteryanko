//! Transactional event separation using the existing CPU provider and verified cache.
use super::*;
use stempilot_core::stem_studio as studio;
use stempilot_separation as separation_engine;
struct Temp(PathBuf);
impl Drop for Temp {fn drop(&mut self){let _=fs::remove_file(&self.0);}}

pub(super) fn run(shared:&Shared,data:&Value)->Result<Value>{
    let _heavy=shared.jobs.begin("music_separate_event")?;
    let _active=shared.separation.begin()?;
    let result:Result<Value>=(||{
        if shared.recorder.lock().map_err(error)?.is_some(){return Err("Finalize a gravação antes da separação".into());}
        separation_engine::verify_model(&shared.model)?;
        let roles:Vec<String>=serde_json::from_value(data["roles"].clone()).map_err(|_|"Categorias inválidas")?;
        let allowed=["drums","bass","other","lead_vocal"];
        if roles.is_empty()||roles.len()>4||roles.iter().any(|r|!allowed.contains(&r.as_str()))||roles.iter().collect::<std::collections::HashSet<_>>().len()!=roles.len(){return Err("Selecione categorias distintas de stems".into());}
        let tid=required_str(data,"id")?;let cid=required_str(data,"clip_id")?;
        let (root,project_id,revision,clip,input)={
            let guard=shared.session.lock().map_err(error)?;let s=guard.as_ref().ok_or("Abra um projeto")?;
            separation::ensure_resources(&s.root)?;
            let clip=studio::event(&s.project,tid,cid)?;
            let count=s.project.tracks.len()+if data["combine"].as_bool().unwrap_or(false){1}else{roles.len()};
            if count>24{return Err("Limite: 24 stems por projeto".into());}
            stempilot_core::memory::ensure_track_capacity(count)?;
            let input=project::private_dir(&s.root,"cache")?.join(format!("separation-input-{}.wav",id()));
            shared.player.send(Control::Pause);
            shared.separation.update("preparing",0.,"Preparando apenas a região selecionada; original preservado");
            studio::render_event(&s.root,&s.project,tid,&clip,&input)?;
            (s.root.clone(),s.project.id.clone(),s.revision,clip,input)
        };
        let _input=Temp(input.clone());let input_hash=audio::hash(&input)?;
        let mut options=performance::options(shared);options.workers=Some(1);options.resume=true;options.keep_segments=false;
        options.mode=match data["mode"].as_str().unwrap_or("auto"){"auto"=>separation_engine::Mode::Auto,"fast"=>separation_engine::Mode::Fast,"hq"=>separation_engine::Mode::Hq,_=>return Err("Perfil de separação inválido".into())};
        let key=studio::cache_key(&json!({"input":input_hash,"model":separation_engine::MODEL_SHA256,"engine":separation_engine::hardware::ENGINE_REVISION,"sample_rate":44100,"options":options,"integration":1}))?;
        let cache=shared.config.join("separation-event-cache");fs::create_dir_all(&cache).map_err(|e|e.to_string())?;
        separation::ensure_resources(&cache)?;
        let work=cache.join(&key);
        let paths=performance::run(shared,&input,&work,options)?;
        if shared.separation.is_cancelled(){return Err("Separação cancelada; sessão preservada".into());}
        let mut outputs:Vec<(String,PathBuf)>=allowed.iter().zip(paths.iter()).filter(|(r,_)|roles.iter().any(|x|x==**r)).map(|(r,p)|(r.to_string(),p.clone())).collect();
        let mut combined_temp=None;
        if data["combine"].as_bool().unwrap_or(false)&&outputs.len()>1{
            let sr=44100;let mut sources=vec![];
            for (_,path) in &outputs{let hash=audio::hash(path)?;sources.push(stempilot_core::pcm_cache::load(&root,path,&hash,sr)?.0);}
            let frames=sources[0].frames();if sources.iter().any(|s|s.frames()!=frames){return Err("Stems desalinhadas; importação recusada".into());}
            let combined=work.join(format!("combined-{}.wav",id()));let mut n=0;
            stempilot_core::music::publish_float_wav(&combined,sr,frames,||{let mut out=[0f32;2];for s in &sources{let f=s.frame(n);out[0]+=f[0]as f32;out[1]+=f[1]as f32;}n+=1;out})?;
            combined_temp=Some(Temp(combined.clone()));outputs=vec![("combined".into(),combined)];
        }
        shared.separation.update("importing",0.,"Validando duração e estéreo; inserindo na posição original");
        let mut guard=shared.session.lock().map_err(error)?;let s=guard.as_mut().ok_or("Projeto fechado durante separação")?;
        if s.project.id!=project_id||s.revision!=revision{return Err("Projeto mudou; resultados ficaram em cache, sem aplicar".into());}
        let before=s.project.clone();let before_audio=s.audios.clone();
        let applied:Result<Value>=(||{
            let tracks=studio::insert(&s.root,&mut s.project,&mut s.audios,tid,cid,&outputs,data["mute_original"].as_bool().unwrap_or(true))?;
            if shared.separation.is_cancelled(){return Err("Cancelado antes de confirmar; sessão preservada".into());}
            s.project.snapshot("Separar evento em stems",None);persist(shared,s)?;
            let mut response=session_json(s);response["stem_receipt"]=json!({"source_track":tid,"source_clip":cid,"input_sha256":input_hash,"cache_key":key,"model_sha256":separation_engine::MODEL_SHA256,"tracks":tracks,"start":clip.start,"length":clip.length,"roles":roles,"original_preserved":true,"neural_inference_or_verified_cache":true});Ok(response)
        })();
        if applied.is_err(){s.project=before;s.audios=before_audio;}
        drop(combined_temp);
        if applied.is_ok(){prune_cache(&cache,&work);shared.separation.update("complete",1.,"Stems inseridas; uma operação para desfazer");}
        applied
    })();
    // Failed/cancelled jobs consume this budget too; no inference is active here.
    prune_cache(&shared.config.join("separation-event-cache"),Path::new(""));
    if let Err(ref reason)=result{shared.separation.update("error",0.,reason);}
    result
}
// Bound completed application-owned caches to 1.5 GiB; never follow symlinks.
fn prune_cache(cache:&Path,current:&Path){
    fn size(path:&Path)->u64{fs::read_dir(path).ok().into_iter().flatten().filter_map(|e|e.ok()).filter_map(|e|{let m=e.file_type().ok()?;if m.is_symlink(){return Some(0);}Some(if m.is_dir(){size(&e.path())}else{e.metadata().ok()?.len()})}).sum()}
    let mut dirs:Vec<_>=fs::read_dir(cache).ok().into_iter().flatten().filter_map(|e|e.ok()).filter(|e|e.file_type().map(|t|t.is_dir()&&!t.is_symlink()).unwrap_or(false)&&e.file_name().to_string_lossy().len()==64).map(|e|{let m=e.metadata().ok().and_then(|m|m.modified().ok());let n=size(&e.path());(e.path(),m,n)}).collect();
    dirs.sort_by_key(|(_,modified,_)|*modified);let mut total:u64=dirs.iter().map(|(_,_,n)|n).sum();
    for (path,_,n) in dirs{if total<=1536*1024*1024{break;}if path!=current&&fs::remove_dir_all(&path).is_ok(){let _=fs::remove_file(path.with_extension("complete.json"));total=total.saturating_sub(n);}}
}
