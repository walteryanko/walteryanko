import {StudioHint} from './StudioTools';
import {useEffect,useRef,useState} from 'react';
import {api} from './api';
import {AudioLines, Clock3, Cpu, Drum, Gauge, Guitar, Layers3, LockKeyhole, Mic2, Music2, Sparkles, Zap} from 'lucide-react';
import {HardwareSummary, durationLabel, type PerformanceStatus, type SeparationMode, type SeparationRuntime} from './PerformancePanel';
import type {Session,Plan} from './types';
import type {MasterPlan,LoudnessMetrics} from './master-types';
import './full-auto.css';

export interface FullAutoJournal {
  id:string;phase:string;completed:string[];style:string;
  errors:{stage:string;message:string;at:number}[];
  mix_plan:Plan|null;master_plan:MasterPlan|null;
  mix_decision:string;master_decision:string;
  original:{metrics:LoudnessMetrics}|null;
  mix_analysis:{metrics:LoudnessMetrics}|null;master_analysis:{metrics:LoudnessMetrics}|null;
  sections:{name:string;start:number;end:number;confidence:string}[];
  translations:{preset:string;metrics:LoudnessMetrics}[];
}
const steps=[['preparing','Original preservado'],['separating','Separação / stems'],['analyzing','Análise e papéis'],['detecting_sections','Seções candidatas'],['building_mix','Mix Proposal'],['building_master','Master Proposal'],['translation_qa','Translation QA']];
type Props={session:Session|null;busy:boolean;onCall:(op:string,data?:unknown,quiet?:boolean)=>Promise<any>;onSong:(style:string,resume?:boolean)=>Promise<void>;onClose:()=>void;onExport:()=>void};
const value=(n:number|null|undefined)=>typeof n==='number'&&Number.isFinite(n)?n.toFixed(1):'—';
export default function FullAutoPanel({session,busy,onCall,onSong,onClose,onExport}:Props){
  const [journal,setJournal]=useState<FullAutoJournal|null>(session?.project.full_auto??null);
  const [progress,setProgress]=useState<{busy:boolean;progress:number;detail:string;phase:string;elapsed_seconds?:number;runtime?:SeparationRuntime|null;cancelling?:boolean}>({busy:false,progress:0,detail:'',phase:'idle'});
  const [profile,setProfile]=useState<PerformanceStatus|null>(null),[mode,setMode]=useState<SeparationMode>('auto'),[selecting,setSelecting]=useState(false);
  const modeSelected=useRef(false);
  const startingJournalId=useRef<string|null>(null);
  const profileAlive=useRef(true);
  const refreshProfile=()=>api<PerformanceStatus>('performance_status').then(p=>{if(profileAlive.current){setProfile(p);if(!modeSelected.current)setMode(p.preferences.mode);}}).catch(()=>{if(profileAlive.current)setError('Não foi possível ler o hardware. Atualize o perfil antes de separar.');});
  useEffect(()=>{profileAlive.current=true;void refreshProfile();return()=>{profileAlive.current=false;};},[]);
  const [style,setStyle]=useState('NATURAL'),[tab,setTab]=useState('mix'),[translation,setTranslation]=useState('bypass'),[matched,setMatched]=useState(true);
  const [blind,setBlind]=useState<{a:string;b:string}|null>(null),[revealed,setRevealed]=useState(false),[randomize,setRandomize]=useState(true);
  const [editing,setEditing]=useState(false),[json,setJson]=useState(''),[error,setError]=useState('');
  useEffect(()=>{setJournal(session?.project.full_auto??null);},[session]);
  useEffect(()=>{let active=true,inflight=false;const poll=async()=>{if(inflight)return;inflight=true;try{
    const s=await api<{session:FullAutoJournal|null;progress:typeof progress}>('full_auto_status');
    if(active){setJournal(s.session);setProgress(s.progress);}
  }catch{/* A new project may not yet exist. */}finally{inflight=false;}};
  void poll();const timer=setInterval(poll,750);return()=>{active=false;clearInterval(timer);};},[]);
  const active=busy||progress.busy||selecting;
  const previousSession=selecting&&journal?.id===startingJournalId.current;
  const completed=previousSession?[]:(journal?.completed??[]);
  const phase=previousSession?'preparing':(journal?.phase??'preparing');
  const ready=phase==='ready_for_review'&&!active;
  const selected=tab==='master'?journal?.master_plan:journal?.mix_plan;
  const decision=tab==='master'?journal?.master_decision:journal?.mix_decision;
  const preview=(kind:string)=>onCall('full_auto_preview',{kind,translation,match_loudness:blind?true:matched});
  const startBlind=()=>{const flip=randomize&&(crypto.getRandomValues(new Uint8Array(1))[0]&1)===1;const proposal=tab==='master'?'master':'mix';setBlind(flip?{a:proposal,b:'current'}:{a:'current',b:proposal});setRevealed(false);setEditing(false);};
  useEffect(()=>{setBlind(null);setRevealed(false);},[journal?.id,journal?.mix_plan?.plan_id,journal?.master_plan?.plan_id,journal?.mix_decision,journal?.master_decision]);
  const edit=()=>{setJson(JSON.stringify(selected,null,2));setEditing(true);setError('');};
  const save=async()=>{try{const plan=JSON.parse(json);const r=await onCall('full_auto_edit',{kind:tab,plan});if(r){setEditing(false);await onCall('full_auto_resume');}}catch{setError('JSON inválido. Nenhuma alteração foi aplicada.');}};
  const startSong=async()=>{if(!profile)return;startingJournalId.current=journal?.id??null;setSelecting(true);setError('');try{await api('performance_configure',{...profile.preferences,mode});await onSong(style);}catch{setError('Não foi possível iniciar. O original e os resultados salvos foram preservados.');}finally{setSelecting(false);}};
  const runtime=previousSession?null:progress.runtime;
  const neuralPhase=!previousSession&&['analyzing_input','loading_model','separating','writing_stems'].includes(progress.phase);
  const measured=!previousSession&&progress.phase==='separating'&&Number.isFinite(progress.progress);
  const activeStep=steps.find((s)=>s[0]===phase)?.[1]??'Finalizando sessão';
  return <div className="full-auto-workspace">
    <header className="full-auto-hero"><div className="full-auto-emblem"><Layers3 size={29}/></div><div><span className="eyebrow">FULL AUTO · COLOR ENGINE · BETA</span><h2>Uma música. Todas as possibilidades.</h2></div><button onClick={onClose} disabled={active}>Voltar ao estúdio</button></header>
    {!active&&<details className="full-auto-setup" open={!journal||!journal.completed.includes('separating')}><summary>Modo e recursos da separação</summary>
      <div className="full-auto-mode-title"><strong><Cpu size={17}/> Motor de separação</strong><span>HTDemucs · CPU local</span><button disabled={active} onClick={()=>void refreshProfile()}>Atualizar perfil</button></div>
      <div className="turbo-mode-grid" role="group" aria-label="Modo de separação Full Auto">{([
        {id:'auto',Icon:Sparkles,title:'AUTO',text:'Usa o perfil deste PC. Contexto de 25%, sem reduzir a qualidade sozinho.'},
        {id:'fast',Icon:Zap,title:'FAST',text:'Menos segmentos, overlap de 10%. Revise vozes, pratos e reverbs ao ouvir.'},
        {id:'hq',Icon:Gauge,title:'HQ',text:'Overlap de 25%. Mais contexto nas fronteiras e maior tempo de processamento.'}
      ] as const).map(m=><button key={m.id} disabled={!!journal&&!ready&&!journal.completed.includes('separating')} aria-pressed={mode===m.id} className={mode===m.id?'selected':''} onClick={()=>{modeSelected.current=true;setMode(m.id);}}><strong><m.Icon size={18}/>{m.title}</strong><small>{m.text}</small></button>)}</div>
      <HardwareSummary profile={profile}/>
      {profile?.preferences.workers!=null&&<button disabled={active} onClick={()=>void api<PerformanceStatus>('performance_configure',{...profile.preferences,workers:null}).then(setProfile).catch(()=>setError('Não foi possível mudar os workers.'))}>Usar workers automáticos</button>}
      {journal&&!ready&&!journal.completed.includes('separating')&&<StudioHint label="Retomar separação" text="Aproveita os trechos concluídos e ajusta os recursos ao computador."/>}
    </details>}
    <div className="full-auto-start"><label>Direção <select value={style} disabled={active} onChange={e=>setStyle(e.target.value)}>{['NATURAL','MODERN','WARM','PUNCHY','WIDE','INTIMATE'].map(s=><option key={s}>{s}</option>)}</select></label>
      <button className="primary" disabled={active||!profile} onClick={()=>void startSong()}><AudioLines size={17}/> Importar música · até 10 min</button>
      <button disabled={active||!session?.project.tracks.length} onClick={()=>void onCall('full_auto_start',{style})}>Usar stems deste projeto</button>
      {journal&&!ready&&<button className="primary" disabled={active} onClick={()=>void onCall('full_auto_resume')}>Retomar etapas pendentes</button>}
      {journal&&!journal.completed.includes('preparing')&&!active&&<button onClick={()=>void onSong(journal.style,true)}>Retomar selecionando a música</button>}
      {progress.busy&&<button className="full-auto-cancel" disabled={progress.cancelling} onClick={()=>void api('full_auto_cancel').catch(()=>setError('Não foi possível solicitar cancelamento.'))}>{progress.cancelling?'Cancelando…':'Cancelar'}</button>}
    </div>
    <p className="full-auto-local"><LockKeyhole size={14}/> Áudio local · sem chamada paga · original preservado · resultados concluídos podem ser retomados.</p>
    {error&&!editing&&<p role="alert" className="modal-error">{error}</p>}
    {journal&&<>
      <ol className="full-auto-steps" aria-label="Etapas Full Auto">{steps.map(([id,name])=><li key={id} className={completed.includes(id)?'done':phase===id?'active':''} aria-current={phase===id?'step':undefined}><span>{completed.includes(id)?'✓':'○'}</span>{name}</li>)}</ol>
      <section className={'full-auto-status '+(active?'is-running':'')} data-phase={phase} data-busy={active}>
        <div className="full-auto-progress-heading"><div><span className="eyebrow">{ready?'PRONTA PARA VOCÊ OUVIR':active?'PROCESSAMENTO LOCAL':'SESSÃO PRESERVADA'}</span><h3>{ready?'READY FOR REVIEW':active?activeStep:journal.phase==='cancelled'?'Cancelado · resultados preservados':journal.phase==='failed'?'Etapa interrompida':'Pronta para continuar'}</h3></div>{measured&&active&&<strong className="full-auto-percent">{Math.round(progress.progress*100)}<small>%</small></strong>}</div>
        <p role="status">{ready?'Mix e Master estão prontas para revisão. Nada aplicado ou exportado automaticamente.':previousSession?'Preparando uma nova sessão. As propostas anteriores permanecem no projeto anterior.':progress.busy?progress.detail:'Retome as etapas pendentes sem apagar resultados concluídos.'}</p>
        {active&&<><progress max={1} value={measured?progress.progress:undefined} aria-label="Progresso real da etapa"/>
          <div className="full-auto-live-stats"><div><Clock3 size={16}/><small>TEMPO DESTA EXECUÇÃO</small><strong>{!previousSession&&typeof progress.elapsed_seconds==='number'?durationLabel(progress.elapsed_seconds):'—'}</strong></div><div><Cpu size={16}/><small>WORKERS EM USO</small><strong>{runtime&&neuralPhase?`${runtime.workers} × 1 thread`:completed.includes('separating')?'Etapa DSP':'Preparando…'}</strong></div><div><Gauge size={16}/><small>RESTANTE DA SEPARAÇÃO</small><strong>{completed.includes('separating')?'Concluída':typeof runtime?.remaining_seconds==='number'?`~ ${durationLabel(runtime.remaining_seconds)}`:'Ainda medindo…'}</strong></div></div>
          {runtime&&neuralPhase&&<div className="full-auto-engine-info"><strong>{runtime.mode.toUpperCase()} · {runtime.backend}</strong><span>{runtime.completed_segments}/{runtime.total_segments} segmentos · {runtime.resumed_segments} recuperados</span><p>{runtime.reason}</p><small>Estimativa da etapa neural, baseada em segmentos concluídos nesta execução; análise e master vêm depois.</small></div>}
          <div className="full-auto-stems">{[{name:'Vocals',group:'vocals',Icon:Mic2},{name:'Drums',group:'drums',Icon:Drum},{name:'Bass',group:'bass',Icon:Guitar},{name:'Other',group:'other',Icon:Music2}].map(s=><div key={s.group} data-stem={s.group}><s.Icon size={24}/><strong>{s.name}</strong><small>{completed.includes('separating')?'Separação concluída':'Preparando stems'}</small></div>)}</div>
        </>}
      </section>
      {['failed','cancelled'].includes(journal.phase)&&journal.errors.at(-1)&&<p role="alert">{journal.errors.at(-1)?.stage}: {journal.errors.at(-1)?.message}</p>}
      {!active&&<><nav className="full-auto-tabs" aria-label="Revisão Full Auto">{[['mix','Mix Proposal'],['master','Master Proposal'],['translation','Translation'],['sections','Seções']].map(([id,label])=><button key={id} disabled={active||!!blind&&!revealed} className={tab===id?'selected':''} onClick={()=>{setTab(id);setEditing(false);}}>{label}</button>)}</nav>
      <div className="full-auto-content">{blind&&!revealed?<div className="blind-listen"><h3>Blind A/B</h3><p>As identidades estão ocultas. Compare no mesmo ponto; loudness match permanece ligado. Avalie clareza, punch, dinâmica, fadiga e compatibilidade mono antes de revelar.</p><strong>Escuta humana · nenhuma aprovação automática</strong></div>:<>
        {['mix','master'].includes(tab)&&<>{selected?<>
          <div className="full-auto-plan-heading"><div><h3>{selected.goal}</h3><p>{selected.summary}</p><span>{selected.actions.length} alterações · {decision}</span></div><button disabled={active||decision!=='pending'} onClick={edit}>Editar plano</button></div>
          {editing?<><label>Plano JSON<textarea aria-label="Plano Full Auto JSON" rows={14} value={json} onChange={e=>setJson(e.target.value)}/></label><button disabled={active} onClick={()=>void save()}>Validar e recalcular proposta</button><button onClick={()=>setEditing(false)}>Cancelar edição</button>{error&&<p role="alert">{error}</p>}</>:
            <table className="full-auto-actions"><thead><tr><th>Destino</th><th>Parâmetro</th><th>Valor</th><th>Motivo</th></tr></thead><tbody>{selected.actions.map((a,i)=><tr key={i}><td>{'track_id'in a?(session?.project.tracks.find(t=>t.id===a.track_id)?.name??a.track_id):a.module}</td><td>{'processor'in a?`${a.processor} · `:''}{a.parameter}</td><td>{a.operation} {a.value}</td><td>{a.reason}</td></tr>)}</tbody></table>}
        </>:<p>A proposta aparecerá quando esta etapa terminar.</p>}</>}
        {tab==='translation'&&<><h3>Simulações medidas · escuta humana pendente</h3><p>Filtros e mono folding genéricos. Estes números não aprovam a qualidade musical.</p><table><thead><tr><th>Preview</th><th>LUFS-I</th><th>dBTP</th><th>Correlação</th></tr></thead><tbody>{journal.translations.map(t=><tr key={t.preset}><td>{t.preset}</td><td>{value(t.metrics.integrated_lufs)}</td><td>{value(t.metrics.true_peak_dbtp)}</td><td>{value(t.metrics.correlation)}</td></tr>)}</tbody></table></>}
        {tab==='sections'&&<><h3>Candidatos; confirme ouvindo</h3><p>Os nomes e limites não são aplicados automaticamente. Use Regiões no Timeline para criar/ajustar as regiões confirmadas.</p>{journal.sections.map((s,i)=><p key={i}>{s.name} · {s.start.toFixed(1)}–{s.end.toFixed(1)} s · {s.confidence}</p>)}</>}
      </>} </div>
      {ready&&['mix','master'].includes(tab)&&<div className="blind-tools">{!blind?<><label><input type="checkbox" checked={randomize} onChange={e=>setRandomize(e.target.checked)}/> Randomizar A/B</label><button disabled={active} onClick={startBlind}>Iniciar Blind A/B</button></>:<><button onClick={()=>setRevealed(true)}>Revelar</button><button onClick={()=>setBlind(null)}>Sair do Blind A/B</button>{revealed&&<span>A = {blind.a} · B = {blind.b}</span>}</>}</div>}
      <footer className="full-auto-review"><div><label><input type="checkbox" checked={blind?true:matched} disabled={!!blind} onChange={e=>setMatched(e.target.checked)}/> Match loudness · LUFS</label><select aria-label="Translation Full Auto" value={translation} onChange={e=>setTranslation(e.target.value)}>{['bypass','mono','phone','laptop','small_speaker','cheap_earbuds'].map(p=><option key={p}>{p}</option>)}</select></div>
        <div className="full-auto-review-buttons"><button disabled={active||!journal.original} onClick={()=>void preview(blind?.a??'current')}>{blind&&!revealed?'A · Ouvir':'A · '+(blind?.a??'Atual')}</button><button disabled={active||!selected||!ready} onClick={()=>void preview(blind?.b??(tab==='master'?'master':'mix'))}>{blind&&!revealed?'B · Ouvir':'B · Preview '+(blind?.b??(tab==='master'?'Master':'Mix'))}</button>
          {['mix','master'].includes(tab)&&<><button className="primary" disabled={active||!!blind&&!revealed||!ready||decision!=='pending'||tab==='master'&&journal.mix_decision==='pending'} onClick={()=>void onCall('full_auto_apply',{kind:tab})}>Aplicar {tab==='master'?'Master':'Mix'}</button><button disabled={active||!!blind&&!revealed||!ready||decision!=='pending'} onClick={()=>void onCall('full_auto_reject',{kind:tab})}>Rejeitar {tab==='master'?'Master':'Mix'}</button></>}
          <button disabled={active} onClick={onExport}>Exportar estado aplicado…</button></div>
        {tab==='master'&&journal.mix_decision==='pending'&&<p className="hint">Esta Master usa a Mix proposta. Aplique a Mix primeiro, ou rejeite-a e retome para recalcular a Master sobre sua mix atual.</p>}
      </footer></>}
    </>}
  </div>;
}
