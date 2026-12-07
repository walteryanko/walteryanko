import { useEffect,useRef,useState } from "react";
import { AudioLines, Check, Cpu, FolderOpen, Gauge, Layers3, Lock, Play, Sparkles, X, Zap } from "lucide-react";
import { api } from "./api";
import { TrackSymbol } from "./ColorWorkspace";
import { trackColor } from "./color-engine";
import { Waveform } from "./components";
import { HardwareSummary, durationLabel, type PerformanceStatus,type SeparationMode,type SeparationReport } from "./PerformancePanel";
import type {Track,Processing} from "./types";
type Status={busy:boolean;phase:string;progress:number;detail:string;cancelling:boolean;report?:SeparationReport|null};
const initial:Status={busy:false,phase:"idle",progress:0,detail:"",cancelling:false};
const steps=[['analyzing_original','Original'],['analyzing_input','Entrada'],['loading_model','Modelo'],['separating','Separação'],['writing_stems','Stems'],['importing','Análise'],['complete','Pronto']];
export default function SeparationPanel({busy,onStart,onClose,tracks=[],processing={},onAudition,onToggle}:{
  busy:boolean;onStart:(mode:SeparationMode)=>Promise<boolean>;onClose:()=>void;tracks?:Track[];processing?:Record<string,Processing>;
  onAudition?:(id:string)=>void;onToggle?:(id:string,key:"mute"|"solo")=>void;
}){
  const [status,setStatus]=useState<Status>(initial),[profile,setProfile]=useState<PerformanceStatus|null>(null),[mode,setMode]=useState<SeparationMode>("auto");
  const [completed,setCompleted]=useState(false),[selecting,setSelecting]=useState(false),[error,setError]=useState("");
  const selectedByUser=useRef(false);
  useEffect(()=>{let alive=true,inflight=false;
    void api<PerformanceStatus>("performance_status").then(p=>{if(alive){setProfile(p);if(!selectedByUser.current)setMode(p.preferences.mode);}}).catch(()=>{});
    const poll=async()=>{if(inflight)return;inflight=true;try{const s=await api<Status>("separation_status");if(alive)setStatus(s);}catch{/* Native connection error is handled by the app. */}finally{inflight=false;}};
    void poll();const timer=setInterval(poll,700);return()=>{alive=false;clearInterval(timer);};
  },[]);
  const start=async()=>{setError("");setCompleted(false);setStatus(initial);setSelecting(true);
    try{await api("performance_configure",{mode,workers:profile?.preferences.workers??null,history:profile?.preferences.history??true});setCompleted(await onStart(mode));}
    catch{setError("A separação não foi concluída. O original foi preservado; confira o aviso e tente retomar.");}finally{setSelecting(false);}
  };
  const active=busy||status.busy;const determinate=["separating","writing_stems","ready"].includes(status.phase);
  const percent=Math.round(Math.max(0,Math.min(1,status.progress||0))*100);
  const report=completed?status.report:null;
  const previous=profile?.history.find(x=>x.cpu===profile.hardware.cpu&&x.report.mode===mode&&x.report.duration_seconds>=30)?.report;
  return <div className="separation-panel">
    <div className="separation-heading"><div className="separation-symbol"><Layers3 size={30}/></div><div><span className="eyebrow">STEM SEPARATION ENGINE 2 · LOCAL</span><h2>Encontre cada parte da música.</h2></div></div>
    <p>Voz, bateria, baixo e instrumentos. Quatro stems alinhadas, um novo projeto e o original preservado para comparar.</p>
    {!active&&!completed&&<>
      <div className="turbo-mode-grid" role="group" aria-label="Modo da separação">
        {([{id:"auto",Icon:Sparkles,title:"AUTO",detail:"Usa o perfil deste PC. Overlap 25%, sem reduzir a qualidade por conta própria."},{id:"fast",Icon:Zap,title:"FAST",detail:"Overlap 10%. Menos segmentos; revise sustentações, reverbs e transientes."},{id:"hq",Icon:Gauge,title:"HQ",detail:"HQ · overlap 25%. Mais contexto nas fronteiras, com maior custo de inferência."}] as const).map(m=><button key={m.id} className={mode===m.id?"selected":""} aria-pressed={mode===m.id} onClick={()=>{selectedByUser.current=true;setMode(m.id);}}><strong><m.Icon size={17}/>{m.title}</strong><small>{m.detail}</small></button>)}
      </div>
      <HardwareSummary profile={profile}/>
      <div className="turbo-specs"><span><Cpu size={14}/> CPU · {profile?.hardware.features.avx2&&profile.hardware.features.fma?"AVX2/FMA":"compatível"}</span><span>HTDemucs 4s · 84 MB</span><span>44.1 kHz · WAV Float32</span><span>Até 10 min por música</span></div>
      <p className="hint">{previous?`Última medição neste modo: RTF ${previous.rtf.toFixed(2)} — aproximadamente ${previous.rtf.toFixed(1)} min de separação por minuto de áudio. É uma estimativa baseada neste PC, não uma garantia.`:"Tempo estimado: ainda sem medição neste computador. O primeiro resultado registrará a RTF real; você pode calibrar em Settings → Stems."}</p>
    </>}
    <div className="separation-sources">{[['lead_vocal','Voz'],['drums','Bateria'],['bass','Baixo'],['other','Outros']].map(([role,label])=><span key={role} style={{'--track-color':trackColor({role})} as React.CSSProperties}><TrackSymbol role={role}/>{label}</span>)}</div>
    <div className="separation-local"><Lock size={17}/><div><strong>Processado aqui. O áudio continua seu.</strong><small>Modelo incluído e verificado por SHA-256. Sem upload, sem API, sem Python externo. Artefatos e vazamentos ainda podem ocorrer.</small></div></div>
    {(active||completed)&&<>
      <ol className="turbo-specs" aria-label="Etapas da separação" style={{listStyle:'none',padding:0}}>{steps.map(([id,label])=><li key={id} aria-current={status.phase===id?'step':undefined} style={{color:status.phase===id?'var(--ce-drums)':'var(--ce-muted)',fontSize:11}}>{completed||steps.findIndex(s=>s[0]===status.phase)>steps.findIndex(s=>s[0]===id)?'✓':'○'} {label}</li>)}</ol>
      <div className="separation-progress"><div role="status">{completed?<Check size={18}/>:<AudioLines size={18}/>}<span>{completed?"Stems prontas. Ouça e revise no mixer.":status.cancelling?"Cancelamento solicitado; aguardando o kernel atual…":status.detail||"Preparando a sessão…"}</span></div>
        <progress max={100} value={completed?100:determinate?percent:undefined} aria-label="Progresso real da etapa"/>
        <small>{completed?"Projeto salvo · original preservado":determinate?`${percent}% da etapa neural · progresso de segmentos e camadas`:"Etapa sem percentual mensurável · sem progresso artificial"}</small>
      </div>
    </>}
    {report&&<div className="turbo-report"><div><small>ÁUDIO</small><strong>{durationLabel(report.duration_seconds)}</strong></div><div><small>SEPARAÇÃO</small><strong>{durationLabel(report.processing_seconds)}</strong></div><div><small>RTF MEDIDA</small><strong>{report.rtf.toFixed(2)}</strong></div><div><small>MODO / WORKERS</small><strong>{report.mode.toUpperCase()} · {report.worker_count}</strong></div><small>{report.backend} · {report.model} · {report.resumed_segments} segmentos recuperados</small></div>}
    {completed&&tracks.length>0&&<div className="turbo-results">{tracks.map(t=><div className="turbo-result" key={t.id} style={{'--track-color':trackColor(t)} as React.CSSProperties}><strong><TrackSymbol role={t.role}/>{t.name}</strong><Waveform track={t}/><small>{durationLabel(t.duration)} · {t.metrics.peak_dbfs.toFixed(1)} dBFS</small><div className="button-row"><button aria-label={`Ouvir ${t.name} em solo`} onClick={()=>onAudition?.(t.id)}><Play size={13}/></button><button aria-label={`Solo ${t.name}`} aria-pressed={processing[t.id]?.solo??false} onClick={()=>onToggle?.(t.id,"solo")}>S</button><button aria-label={`Mute ${t.name}`} aria-pressed={processing[t.id]?.mute??false} onClick={()=>onToggle?.(t.id,"mute")}>M</button></div></div>)}</div>}
    {error&&<p role="alert" className="modal-error">{error}</p>}
    <div className="separation-actions" style={{marginTop:18}}>{completed?<button className="primary" onClick={onClose}><FolderOpen/> Abrir no Mix</button>:<button className="primary" disabled={active||selecting} onClick={()=>void start()}><AudioLines/>{selecting&&!active?"Escolha a música e o destino…":`Selecionar música · ${mode.toUpperCase()}`}</button>}
      {status.busy&&<button disabled={status.cancelling} onClick={()=>void api<Status>("separation_cancel").then(setStatus).catch(()=>setError("Não foi possível solicitar cancelamento."))}><X/> Cancelar</button>}
    </div>
    <details className="separation-credit"><summary>Memória, retomada e qualidade</summary><p>O input usa cache em disco; os workspaces neurais respeitam um orçamento por worker. Recomendado: 8 GB de RAM e pelo menos 3 GB livres. O app deve permanecer aberto durante inferência. Se cancelar, selecione novamente a mesma música no mesmo modo para reutilizar os segmentos concluídos.</p><p>FAST e HQ usam o mesmo modelo HTDemucs v4, sem shifts extras. FAST reduz o overlap de 25% para 10%; não é outro modelo. Qualidade musical requer sua escuta. GPU, ONNX e Demucs v3 ainda não são backends funcionais desta edição.</p><p>Modelo: Meta / Demucs (MIT). Runtime: demucs.cpp / Eigen. SHA-256 <code style={{overflowWrap:'anywhere'}}>72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064</code></p></details>
  </div>;
}
