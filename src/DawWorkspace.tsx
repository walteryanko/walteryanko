import {AudioLines, Circle, FileInput, FileOutput, ListMusic, Mic, Pencil, SlidersHorizontal, Square, Timer} from 'lucide-react';
import {ToolButton} from './StudioTools';
import {indexTracks,matchingTracks} from './studio-search';
import {useEffect,useMemo,useRef,useState} from 'react';
import {open} from '@tauri-apps/plugin-dialog';
import AudioArrangement from './AudioArrangement';
import {api,action} from './api';
import {useCommandScope,shortcutTitle} from './commands-react';
import type {Session,Status} from './types';
import type {MusicState} from './music-tools';
import './music.css';
import './daw-workflow.css';
export type DawCall=(op:string,data?:unknown)=>Promise<Session|null|undefined>;
export default function DawWorkspace({session,status,busy,selected,index,onSelect,onEditor,onCall,onImport,active=true}:{session:Session;status:Status;busy:boolean;selected:string;index:number;onSelect:(id:string,index:number)=>void;onEditor:(id:string)=>void;onCall:DawCall;onImport:()=>void;active?:boolean}) {
  const music=(session.project as typeof session.project&{music:MusicState}).music;
  const [inputs,setInputs]=useState<string[]>([]),[input,setInput]=useState(''),[recording,setRecording]=useState(false),[recordBusy,setRecordBusy]=useState(false),[message,setMessage]=useState('');
  const [query,setQuery]=useState('');const find=useRef<HTMLInputElement>(null);
  const trackIndex = useMemo(() => indexTracks(session.project.tracks), [session.project.tracks]);
  const visibleTracks = useMemo(() => matchingTracks(session.project.tracks, query, trackIndex), [session.project.tracks, query, trackIndex]);
  const locked=busy||recordBusy||recording;
  const track=session.project.tracks.find(t=>t.id===selected),fx=track&&session.project.mix.tracks[track.id];
  async function devices(){try{const result=await api<{devices:string[];default?:string}>('music_record_devices');setInputs(result.devices);setInput(v=>v||result.default||'');}catch(e){setMessage(String(e));}}
  async function record(){if(busy||recordBusy)return;setRecordBusy(true);setMessage('');try{if(recording){const result=await onCall('music_record_stop');setRecording(false);if(result)setMessage('Take gravado e importado.');}else{await api('music_record_start',{device:input,start:status.position});setRecording(true);}}catch(e){setMessage(String(e));}finally{setRecordBusy(false);}}
  async function importMidi(){try{const path=await open({multiple:false,filters:[{name:'MIDI',extensions:['mid','midi']}]});if(typeof path==='string')await onCall('music_import_midi',{path});}catch(e){setMessage(String(e));}}
  useCommandScope({
    'track.find':()=>find.current?.focus(),
    'track.mute':track&&fx?()=>onCall('manual',{name:'Mute da pista',actions:[action(track.id,'gain','mute',fx.mute?0:1)]}):undefined,
    'track.solo':track&&fx?()=>onCall('manual',{name:'Solo da pista',actions:[action(track.id,'gain','solo',fx.solo?0:1)]}):undefined,
    'transport.record':record,
    'edit.open':track?()=>onEditor(track.id):undefined,
  },()=>(active||recording)&&!busy&&!document.querySelector('dialog[open],[aria-modal="true"]'),10);
  useEffect(()=>{setQuery('');},[session.project.id]);
  return <section className='daw-project' aria-label='Janela de projeto' hidden={!active}>
    <div className='daw-input-tools'><div className='daw-project-toolbar'>
      <ToolButton icon={AudioLines} label='Importar áudio' disabled={locked} onClick={onImport}/>
      <label className='tool-field' data-tip='Adicionar instrumento MIDI'><ListMusic size={16}/><select aria-label='Adicionar instrumento MIDI' disabled={locked} value='' onChange={async e=>{const instrument=e.target.value;if(!instrument)return;const result=await onCall('music_add_track',{instrument});const id=(result?.project as typeof session.project&{music:MusicState})?.music.midi.at(-1)?.id;if(id){onSelect(id,0);onEditor(id);}}}><option value=''>+ MIDI</option>{['piano','bass','drums','lead','pad','pluck','strings'].map(s=><option key={s}>{s}</option>)}</select></label>
      <ToolButton icon={FileInput} label='Importar MIDI' disabled={locked} onClick={()=>void importMidi()}/>
      <ToolButton icon={FileOutput} label='Exportar MIDI' disabled={locked||!music.midi.length} onClick={async()=>{try{const v=await api<{path:string}>('music_export_midi');setMessage('MIDI: '+v.path);}catch(e){setMessage(String(e));}}}/>
      <label className='tool-field' data-tip='Tempo do projeto em BPM'><Timer size={16}/><input aria-label='Tempo do projeto' type='number' min='30' max='240' step='.1' disabled={locked} key={music.bpm} defaultValue={music.bpm} onBlur={e=>{if(+e.target.value!==music.bpm)void onCall('music_config',{bpm:+e.target.value});}}/></label>
      <label className='tool-field' data-tip='Fórmula de compasso'><select aria-label='Fórmula de compasso' disabled={locked} value={music.meter} onChange={e=>void onCall('music_config',{meter:e.target.value})}>{['2/4','3/4','4/4','5/4','6/8','7/8'].map(s=><option key={s}>{s}</option>)}</select></label>
      <input ref={find} aria-label='Buscar pista' data-tip={shortcutTitle('track.find')} placeholder='Buscar pista…' value={query} onChange={e=>setQuery(e.target.value)}/>
    </div>
    <div className='daw-record-bar'>
      <ToolButton icon={SlidersHorizontal} label='Atualizar entradas de gravação' disabled={locked} onClick={()=>void devices()}/><select data-tip='Escolher entrada de gravação' aria-label='Entrada de gravação' disabled={locked} value={input} onChange={e=>setInput(e.target.value)}><option value=''>Entrada padrão</option>{inputs.map(s=><option key={s}>{s}</option>)}</select>
      <ToolButton icon={recording?Square:Circle} className={recording?'recording':''} aria-pressed={recording} label={recording?'Finalizar take':'Gravar take'} hint={shortcutTitle('transport.record')} disabled={busy||recordBusy} onClick={()=>void record()}/>
      {recording&&<span role='status'><Mic size={13}/> Gravando</span>}
      <ToolButton icon={Pencil} label='Abrir editor' hint={shortcutTitle('edit.open')} disabled={!track} onClick={()=>track&&onEditor(track.id)}/>
    </div>
    </div>
    <AudioArrangement tracks={visibleTracks} music={music} selectedTrack={selected} selectedIndex={index} onSelect={onSelect} onCommit={(id,clips)=>onCall('music_set_clips',{id,clips})} onOpenMidi={onEditor} onOpenEditor={onEditor} disabled={locked} position={status.position} onTransport={data=>{void onCall('transport',data);}} onToggle={(id,key)=>{const fx=session.project.mix.tracks[id];if(fx)void onCall('manual',{name:'Pista · '+key,actions:[action(id,'gain',key,fx[key]?0:1)]});}} processing={session.project.mix.tracks} filtering={!!query.trim()}/>
    {message&&<p role='status'>{message}</p>}
  </section>;
}
