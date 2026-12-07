//! Optional ACE-Step HTTP provider. No model download, source audio upload or
//! paid API invocation is built into this adapter. Default: Disabled.
use super::*;
pub trait NeuralAudioProvider {
    fn submit(&self,prompt:&str,bpm:f64,duration:f64)->Result<Value>;
    fn query(&self,task:&str)->Result<Value>;
}
struct AceStep { base:reqwest::Url, client:reqwest::Client, token:Option<String> }
impl AceStep {
    fn new(mode:&str,server:&str,token:Option<String>)->Result<Self>{
        if !["External Local Server","Remote GPU Service"].contains(&mode){return Err("Geração neural desativada; importe áudio manualmente para continuar".into());}
        let base=reqwest::Url::parse(server).map_err(|_|"URL do servidor inválida")?;let local=matches!(base.host_str(),Some("localhost"|"127.0.0.1"|"[::1]"|"::1"));
        if !base.username().is_empty()||base.password().is_some()||base.query().is_some()||base.fragment().is_some(){return Err("Servidor deve ser uma URL sem credenciais, query ou fragmento".into());}
        if mode=="External Local Server"&&!local{return Err("Servidor local deve usar localhost ou 127.0.0.1".into());}
        if (mode=="Remote GPU Service"&&base.scheme()!="https")||(!["http","https"].contains(&base.scheme())){return Err("Serviço remoto exige HTTPS".into());}
        let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(30)).build().map_err(|e|e.to_string())?;
        Ok(Self{base,client,token})
    }
    fn post(&self,path:&str,body:Value)->Result<Value>{
        tauri::async_runtime::block_on(async{let mut req=self.client.post(self.base.join(path).map_err(|e|e.to_string())?).json(&body);if let Some(token)=&self.token{req=req.bearer_auth(token);}
            let res=req.send().await.map_err(|e|format!("Servidor ACE-Step indisponível: {e}"))?.error_for_status().map_err(|e|e.to_string())?;
            if res.content_length().is_some_and(|n|n>2*1024*1024){return Err("Resposta do servidor grande demais".into());}
            let b=res.bytes().await.map_err(|e|e.to_string())?;if b.len()>2*1024*1024{return Err("Resposta excede o limite".into());}let v:Value=serde_json::from_slice(&b).map_err(|_|"Servidor retornou JSON inválido")?;
            if v["code"].as_i64()!=Some(200){return Err(v["error"].as_str().unwrap_or("Falha no ACE-Step").into());}Ok(v["data"].clone())})
    }
    fn download(&self,link:&str,path:&Path)->Result<()> {
        let url=self.base.join(link).map_err(|_|"Resultado contém URL inválida")?;
        if url.origin()!=self.base.origin()||url.path()!="/v1/audio"{return Err("Resultado deve ser um áudio do mesmo servidor".into());}
        tauri::async_runtime::block_on(async{let mut req=self.client.get(url);if let Some(token)=&self.token{req=req.bearer_auth(token);}let mut res=req.send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
            let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|e.to_string())?;let mut size=0;
            while let Some(chunk)=res.chunk().await.map_err(|e|e.to_string())?{size+=chunk.len();if size>128*1024*1024{return Err("Áudio neural excede 128 MiB".into());}f.write_all(&chunk).map_err(|e|e.to_string())?;}f.sync_all().map_err(|e|e.to_string())?;Ok(())})
    }
}
impl NeuralAudioProvider for AceStep {
    fn submit(&self,prompt:&str,bpm:f64,duration:f64)->Result<Value>{if prompt.len()>4000||!duration.is_finite()||!(1. ..=120.).contains(&duration){return Err("Use texto até 4000 caracteres e áudio de 1–120 s".into());}self.post("/release_task",json!({"prompt":prompt,"audio_format":"wav","audio_duration":duration,"bpm":bpm,"thinking":false,"lyrics":"[Instrumental]"}))}
    fn query(&self,task:&str)->Result<Value>{if task.len()>128||!task.chars().all(|x|x.is_ascii_alphanumeric()||"-_".contains(x)){return Err("ID de tarefa inválido".into());}self.post("/query_result",json!({"task_id_list":[task]}))}
}
pub(super) fn handle(shared:&Shared,op:&str,data:Value)->Result<Value>{
    let _job=shared.jobs.begin(op)?;if shared.recorder.lock().map_err(error)?.is_some(){return Err("Geração suspensa durante gravação".into());}
    let (mode,server,bpm,root,project_id)={let g=shared.session.lock().map_err(error)?;let s=g.as_ref().ok_or("Crie um projeto")?;(s.project.music.neural_mode.clone(),s.project.music.neural_server.clone(),s.project.music.bpm,s.root.clone(),s.project.id.clone())};
    let provider=AceStep::new(&mode,&server,data["token"].as_str().map(str::to_owned))?;
    match op {
        "music_neural_submit"=>{let result=provider.submit(required_str(&data,"prompt")?,bpm,data["duration"].as_f64().unwrap_or(30.))?;let mut g=shared.session.lock().map_err(error)?;let s=g.as_mut().ok_or("Projeto fechado")?;if s.project.id!=project_id{return Err("Projeto mudou durante a requisição".into());}s.project.music.neural_history.push(json!({"at":now(),"task":result,"provider":server,"status":"submitted"}));project::save(&s.root,&s.project)?;Ok(result)},
        "music_neural_poll"=>provider.query(required_str(&data,"task_id")?),
        "music_neural_fetch"=>{let task=required_str(&data,"task_id")?;let state=provider.query(task)?;let row=state.as_array().and_then(|a|a.first()).ok_or("Status ausente")?;if row["status"]!=1{return Err("Resultado ainda indisponível ou falhou".into());}let results:Value=serde_json::from_str(row["result"].as_str().ok_or("Resultado ausente")?).map_err(|_|"Resultado inválido")?;let link=results[0]["file"].as_str().ok_or("Arquivo de áudio ausente")?;
            let file=project::private_dir(&root,"cache")?.join(format!("ace-{}.wav",id()));provider.download(link,&file)?;let mut g=shared.session.lock().map_err(error)?;let s=g.as_mut().ok_or("Projeto fechado")?;if s.project.id!=project_id{return Err("Projeto mudou; áudio preservado no cache".into());}project::import(&s.root,&mut s.project,&mut s.audios,&[file])?;s.project.music.neural_history.push(json!({"at":now(),"task_id":task,"metadata":results,"status":"imported"}));persist(shared,s)?;Ok(session_json(s))},
        _=>Err("Operação neural desconhecida".into())
    }
}
