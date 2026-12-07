import {ToolButton} from './StudioTools';
import { AudioLines, ChartNoAxesColumnIncreasing, FilePlus, Folder, FolderOpen, Guitar, History, Layers3, MicVocal, Music2, Save, SlidersHorizontal, Sparkles, Upload, X, Drum } from "lucide-react";
import { roleGroup, type RecentProject } from "./color-engine";
export function TrackSymbol({role,size=17}:{role:string;size?:number}) {
  const Icon = {vocals:MicVocal,drums:Drum,bass:Guitar,other:Music2}[roleGroup(role)];
  return <Icon size={size} aria-hidden="true" className="track-symbol"/>;
}
export function ColorNavigation({active,busy,ready,onSelect}:{active:string;busy:boolean;ready:boolean;onSelect:(id:string)=>void}) {
  const items = [
    {id:"project",label:"Arquivos",Icon:Folder}, {id:"arrange",label:"Projeto",Icon:Music2}, {id:"separation",label:"Separação",Icon:Layers3},
    {id:"timeline",label:"Stems",Icon:SlidersHorizontal}, {id:"vocals",label:"Vocals",Icon:MicVocal}, {id:"master",label:"Master",Icon:ChartNoAxesColumnIncreasing},
    {id:"spectrum",label:"Análise",Icon:AudioLines}, {id:"ai",label:"StemPilot AI",Icon:Sparkles}, {id:"export",label:"Export",Icon:Upload},
  ];
  const areaHints: Record<string,string> = {project:'Abrir arquivos e projetos recentes',arrange:'Editar o arranjo',separation:'Separar uma gravação em stems',timeline:'Ver as pistas de áudio',vocals:'Editar vocais',master:'Abrir masterização',spectrum:'Analisar frequências',ai:'Abrir assistente de mixagem',export:'Exportar a mixagem'};
  return <nav className="color-navigation" aria-label="Áreas da YCS Music DAW" onKeyDown={e=>{
    if (!["ArrowLeft","ArrowRight","Home","End"].includes(e.key)) return;
    const buttons=Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"));
    const index=buttons.indexOf(document.activeElement as HTMLButtonElement); if (index<0) return;
    e.preventDefault();buttons[e.key==="Home"?0:e.key==="End"?buttons.length-1:(index+(e.key==="ArrowRight"?1:-1)+buttons.length)%buttons.length]?.focus();
  }}>
    {items.map(({id,label,Icon})=><ToolButton icon={Icon} label={label} hint={areaHints[id]} key={id} data-area={id} className={active===id?"is-current":""} aria-pressed={active===id}
      disabled={(id==="separation"&&busy)||(!ready&&["arrange","timeline","master","spectrum","export","vocals"].includes(id))} onClick={()=>onSelect(id)}/>)}
  </nav>;
}
export function ProjectSidebar({name,recents,busy,onClose,onNew,onOpen,onSave,onHistory,onRecent,onDemo}:{
  name?:string;recents:RecentProject[];busy:boolean;onClose:()=>void;onNew:()=>void;onOpen:()=>void;onSave:()=>void;onHistory:()=>void;onRecent:(p:RecentProject)=>void;onDemo:()=>void;
}) {
  return <aside className="color-project" aria-label="Projeto">
    <div className="color-project-heading"><span>PROJETO</span><button className="icon" aria-label="Fechar painel Projeto" onClick={onClose}><X size={16}/></button></div>
    <strong className="color-project-name">{name||"Sua próxima ideia"}</strong>
    <button className="primary" onClick={onNew} disabled={busy}><FilePlus/> Novo projeto</button>
    <button onClick={onOpen} disabled={busy}><FolderOpen/> Abrir projeto</button>
    <button onClick={onSave} disabled={!name||busy}><Save/> Salvar</button>
    <button onClick={onHistory} disabled={!name}><History/> Histórico</button>
    <button onClick={onDemo} disabled={busy}><Music2/> Projeto de exemplo</button>
    <h3>RECENTES</h3>
    {recents.length ? recents.map(p=><button key={p.path} className="recent-project" disabled={busy} onClick={()=>onRecent(p)} title={p.name}><Music2 size={15}/><span>{p.name}</span></button>) : <p>Seus projetos aparecerão aqui depois de abertos.</p>}

  </aside>;
}
