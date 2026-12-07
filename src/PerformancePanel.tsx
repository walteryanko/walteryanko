import {StudioHint} from './StudioTools';
import { useEffect,useState } from "react";
import { Cpu, Gauge, RotateCcw, Zap } from "lucide-react";
import { api } from "./api";
export type SeparationMode = "auto"|"fast"|"hq";
export interface SeparationReport {duration_seconds:number;processing_seconds:number;rtf:number;worker_count:number;internal_threads:number;backend:string;mode:string;model:string;overlap:number;resumed_segments:number;segment_count:number;model_warm:boolean;decode_ms:number;resample_ms:number;inference_ms:number;write_ms:number}
export interface SeparationRuntime {mode:string;backend:string;workers:number;completed_segments:number;total_segments:number;resumed_segments:number;remaining_seconds:number|null;reason:string}
export interface PerformanceStatus {
  selection?:{workers:number;source:string;reason:string;cpu_limit:number;memory_limit:number;calibration_valid:boolean};
  hardware:{cpu:string;physical_cores:number|null;logical_cores:number;effective_cores:number;memory_available_mb:number|null;memory_total_mb:number|null;features:{avx2:boolean;fma:boolean};recommended_worker_count:number;os:string;gpu_devices:string[];gpu_memory_mb:number|null};
  preferences:{mode:SeparationMode;workers:number|null;history:boolean};options:{workers:number|null};lifecycle:string;
  calibration:null|{recommended_worker_count:number;trials:{workers:number;rtf:number;processing_seconds:number}[]};
  history:{cpu:string;app_version:string;report:SeparationReport}[];
}
export const durationLabel=(seconds:number)=>`${Math.floor(seconds/60)}:${Math.floor(seconds%60).toString().padStart(2,"0")}`;
export function HardwareSummary({profile}:{profile:PerformanceStatus|null}) {
  const h=profile?.hardware;
  return <div className="turbo-profile"><Cpu size={25}/><div><strong>{h?.cpu||"Lendo o perfil deste computador…"}</strong>
    <small>{h?`${h.memory_total_mb?`${(h.memory_total_mb/1024).toFixed(0)} GB instalados · `:""}${h.physical_cores??"?"} núcleos físicos · ${h.effective_cores} threads disponíveis · ${h.memory_available_mb?`${(h.memory_available_mb/1024).toFixed(1)} GB disponíveis`:"RAM não informada"}`:"Detecção local de CPU, memória e capacidades SIMD."}</small>
    {h&&<small>{h.features.avx2&&h.features.fma?"Kernels AVX2/FMA disponíveis":"Kernels CPU compatíveis"} · {profile.options.workers??h.recommended_worker_count} workers · 1 thread interna/worker</small>}
    {profile?.selection&&<small className="turbo-selection-reason">{profile.selection.reason}</small>}
    {h&&<small>Orçamento conservador: {((1408+1152*(profile.options.workers??h.recommended_worker_count))/1024).toFixed(1)} GB para motor, reservas e interface. O consumo real varia.</small>}
  </div></div>;
}
export default function PerformancePanel({busy,onRun}:{busy:boolean;onRun:(op:string,data?:object)=>Promise<unknown>}) {
  const [profile,setProfile]=useState<PerformanceStatus|null>(null),[error,setError]=useState("");
  const refresh=()=>api<PerformanceStatus>("performance_status").then(setProfile).catch(()=>setError("Não foi possível ler o perfil de performance."));
  useEffect(()=>{void refresh();},[]);
  const run=async(op:string,data?:object)=>{setError("");try{await onRun(op,data);await refresh();}catch{setError("A operação não foi concluída. Verifique o aviso do aplicativo.");}};
  return <section className="turbo-settings"><span className="eyebrow">STEMPILOT PERFORMANCE PROFILE</span><h2>Seu hardware, bem aproveitado.</h2>
    <HardwareSummary profile={profile}/>
    <StudioHint label="Processamento de stems" text="O motor reutiliza o modelo entre trabalhos e reúne os trechos em ordem."/>
    <div className="button-row"><button disabled={busy} onClick={()=>void run("performance_calibrate")}><Gauge size={17}/> Calibrar com inferência real</button><button disabled={busy} onClick={()=>void run("performance_unload")}><RotateCcw size={17}/> Liberar modelo da memória</button></div>
    <p className="hint">A calibração mede 1, 2 e até 4 workers, dentro do orçamento disponível. Pode levar alguns minutos; pause o áudio. Não é uma avaliação musical nem um benchmark Windows certificado.</p>
    {profile&&<>
      <label>Modo padrão<select disabled={busy} value={profile.preferences.mode} onChange={e=>void run("performance_configure",{...profile.preferences,mode:e.target.value})}><option value="auto">AUTO · perfil local, overlap 25%</option><option value="fast">FAST · overlap 10%, revisão auditiva recomendada</option><option value="hq">HQ · overlap 25%</option></select></label>
      <label>Workers<select disabled={busy} value={profile.preferences.workers??0} onChange={e=>void run("performance_configure",{...profile.preferences,workers:+e.target.value||null})}><option value={0}>Automático · calibração ou orçamento de hardware</option>{Array.from({length:profile.hardware.recommended_worker_count},(_,i)=>i+1).map(n=><option key={n} value={n}>{n} worker{n>1?"s":""}</option>)}</select></label>
      <label className="check"><input disabled={busy} type="checkbox" checked={profile.preferences.history} onChange={e=>void run("performance_configure",{...profile.preferences,history:e.target.checked})}/> Guardar métricas locais de performance (desmarcar apaga o histórico)</label>
      <div className="turbo-specs"><span><Cpu size={14}/>{profile.lifecycle.toUpperCase()}</span><span>HTDemucs 4s · pesos FP16</span><span>CPU local · GPU não implementada</span></div>
      <p className="hint">Adaptadores de vídeo: {profile.hardware.gpu_devices.length?profile.hardware.gpu_devices.join(" · "):"não identificados"}. VRAM: {profile.hardware.gpu_memory_mb??"não medida"}. Detectar uma placa não significa que a inferência GPU esteja disponível.</p>
      {profile.calibration&&<p><Zap size={14}/> Calibração {profile.selection?.calibration_valid===false?'antiga, não utilizada':'salva'}: {profile.calibration.recommended_worker_count} workers. RTF no trecho sintético: {profile.calibration.trials.map(t=>`${t.workers}×1: ${t.rtf.toFixed(2)}`).join(" · ")}</p>}
      <h3>Últimas separações neste aplicativo</h3>
      {profile.history.length?<table className="turbo-history"><thead><tr><th>Áudio</th><th>Tempo</th><th>RTF</th><th>Modo</th><th>Workers</th></tr></thead><tbody>{profile.history.slice(0,8).map((h,i)=><tr key={i}><td>{durationLabel(h.report.duration_seconds)}</td><td>{durationLabel(h.report.processing_seconds)}</td><td>{h.report.rtf.toFixed(2)}</td><td>{h.report.mode.toUpperCase()}</td><td>{h.report.worker_count}</td></tr>)}</tbody></table>:<p className="hint">Sem medições completas neste computador. Nenhuma estimativa de velocidade foi inventada.</p>}
    </>}{error&&<p role="alert" className="modal-error">{error}</p>}
  </section>;
}
