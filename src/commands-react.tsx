import {Keyboard} from 'lucide-react';
import {useEffect,useRef,useState} from 'react';
import {commands,defaults,parsePreferences,bindingsFor,matchCommands,conflicts,customize,formatKey,keyChord,editableTarget,type Preferences} from './command-registry';
import './command-center.css';
import {importCubaseKeys} from './cubase-key-import';
type Handler=()=>void|Promise<unknown>;
type Scope={priority:number; active:()=>boolean; handlers:Record<string,Handler|undefined>};
const scopes=new Map<symbol,Scope>();
const storageKey='ycs.commands.v1';
let preferences=defaults();
try {const saved=localStorage.getItem(storageKey);if(saved)preferences=parsePreferences(saved);}catch{/* Preserve legacy defaults if storage is unavailable. */}
const subscribers=new Set<()=>void>();
function publish(p:Preferences){preferences=p;try{localStorage.setItem(storageKey,JSON.stringify(p));}catch{}for(const f of subscribers)f();}
export function runCommand(id:string):boolean {
  for(const s of [...scopes.values()].sort((a,b)=>b.priority-a.priority)) {
    if(s.active()&&s.handlers[id]){void s.handlers[id]!();return true;}
  }
  return false;
}
export function useCommandScope(handlers:Record<string,Handler|undefined>,active:()=>boolean=()=>true,priority=10){
  const ref=useRef({handlers,active});ref.current={handlers,active};
  useEffect(()=>{const token=Symbol();scopes.set(token,{priority,active:()=>ref.current.active(),get handlers(){return ref.current.handlers;}});return()=>{scopes.delete(token);};},[priority]);
}
export function useCommandHost(){
  useEffect(()=>{const onKey=(e:KeyboardEvent)=>{
    if(e.defaultPrevented||editableTarget(e.target))return;
    if(['Space','Enter','NumpadEnter'].includes(e.code)&&e.target instanceof Element&&e.target.closest('button,a,summary,[role=button],[role=tab]'))return;
    const matched=matchCommands(e,preferences);
    // Ambiguous imported assignments never execute two actions.
    if(matched.length===1&&runCommand(matched[0].id)){e.preventDefault();e.stopPropagation();}
  };window.addEventListener('keydown',onKey);return()=>window.removeEventListener('keydown',onKey);},[]);
}
export function useCommandPreferences(){const [p,setP]=useState(preferences);useEffect(()=>{const f=()=>setP(preferences);subscribers.add(f);return()=>{subscribers.delete(f);};},[]);return p;}
export function shortcutTitle(id:string){const c=commands.find(c=>c.id===id);return c?`${c.label}${bindingsFor(c,preferences).length?' · '+bindingsFor(c,preferences).map(formatKey).join(' / '):''}`:id;}
export function CommandCenter(){
  const p=useCommandPreferences();const [visible,show]=useState(false),[query,setQuery]=useState(''),[capture,setCapture]=useState(''),[pressed,setPressed]=useState(''),[error,setError]=useState('');
  const dialog=useRef<HTMLDialogElement>(null),trigger=useRef<HTMLButtonElement>(null);
  useEffect(()=>{if(visible)dialog.current?.showModal();else dialog.current?.close();},[visible]);
  const close=()=>{show(false);setCapture('');trigger.current?.focus();};
  return <><button ref={trigger} className='studio-tool' aria-label='Atalhos' data-tip='Configurar atalhos de teclado' onClick={()=>show(true)}><Keyboard size={17}/></button>{visible&&<dialog ref={dialog} className='ycs-command-dialog' onCancel={close} onClose={close} aria-label='Comandos de teclado' onKeyDown={e=>{
    if(!capture)return;e.preventDefault();e.stopPropagation();if(e.key==='Escape'){setCapture('');return;}
    if(['Control','Alt','Shift','Meta'].includes(e.key))return;
    if(capture==='search'){const key=keyChord(e.nativeEvent);setPressed(key);setQuery(formatKey(key));setCapture('');return;}
    try{publish(customize(p,capture,keyChord(e.nativeEvent)));setCapture('');setError('');}catch(err){setError(String(err));}
  }}><header><h2>Comandos de teclado</h2><button onClick={close} aria-label='Fechar atalhos'>×</button></header>
  <label>Preset<select value={p.preset} onChange={e=>{publish({version:1,preset:e.target.value as Preferences['preset'],bindings:p.bindings});setError('');}}><option value='ycs'>YCS Default</option><option value='cubase15'>Cubase Pro 15 Compatible · parcial</option><option value='custom'>User Custom</option></select></label>
  <p>Novas instalações usam o preset compatível com Cubase. Preferências salvas são preservadas. Ações de edição dependem do editor com foco. Importa JSON YCS e XML KeyCommandsPreset do Cubase. Só ações compatíveis são atribuídas; macros não são executadas.</p>
  <input aria-label='Buscar comando ou tecla' placeholder='Buscar ação, grupo ou tecla…' value={query} onChange={e=>{setQuery(e.target.value);setPressed('');}}/>
  <button aria-pressed={capture==='search'} onClick={()=>setCapture('search')}>{capture==='search'?'Pressione a tecla para buscar…':'Buscar por tecla pressionada'}</button>
  <div className='ycs-command-list'>{commands.filter(c=>pressed?bindingsFor(c,p).includes(pressed):(c.label+' '+c.group+' '+bindingsFor(c,p).map(formatKey).join(' ')).toLowerCase().includes(query.toLowerCase())).map(c=><div key={c.id}><span>{c.label}<small>{c.group}</small></span><button onClick={()=>setCapture(c.id)}>{capture===c.id?'Pressione uma tecla…':bindingsFor(c,p).map(formatKey).join(' / ')||'Sem tecla'}</button><button title='Remover atribuição' onClick={()=>{try{publish(customize(p,c.id,''));setError('');}catch(err){setError(String(err));}}}>Limpar</button></div>)}</div>
  {Object.keys(conflicts(p)).length>0&&<p role='alert'>Conflitos detectados; atalhos ambíguos estão bloqueados.</p>}{error&&<p role='alert'>{error}</p>}
  <footer><button onClick={()=>publish(defaults())}>Restaurar padrão atual</button><button onClick={()=>{const u=URL.createObjectURL(new Blob([JSON.stringify(p,null,2)],{type:'application/json'}));const a=document.createElement('a');a.href=u;a.download='YCS-key-commands.json';a.click();setTimeout(()=>URL.revokeObjectURL(u),1000);}}>Exportar preset</button><label>Importar preset<input type='file' accept='.json,.xml' onChange={async e=>{const f=e.target.files?.[0];if(!f)return;try{if(f.size>512000)throw Error('Preset grande demais.');const text=await f.text();if(f.name.toLowerCase().endsWith('.xml')){const result=importCubaseKeys(text);publish(result.preferences);setError(`${result.bound} comandos atribuídos; ${result.unsupported} ações sem equivalente; ${result.unreadable} teclas não reconhecidas.`);}else{const parsed=parsePreferences(text);if(Object.keys(conflicts(parsed)).length)throw new Error('Preset contém conflitos.');publish(parsed);setError('');}}catch(err){setError(String(err));}}}/></label></footer>
  <p>Referência: manual online Cubase Pro 15.0. A build 15.0.5 não foi executada. Ferramentas ainda sem implementação no editor não executam ações.</p>
  </dialog>}</>;
}
