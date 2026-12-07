import {ArrowDown, ArrowUp, Grid2X2, Lock, Unlock, Snowflake, VolumeX, Scissors, Layers3} from 'lucide-react';
import {ToolButton} from './StudioTools';
import {chordsAt} from './midi-chord';
import {useEffect,useMemo,useRef,useState} from 'react';
import PianoRoll from './PianoRoll';
import StemStudioPanel from './StemStudioPanel';
import {Waveform} from './components';
import {type AudioClip,type MusicState,type MidiNote,quantize,transpose,splitClip} from './music-tools';
import {editClip} from './pointer-engine';
import type {Session,Status} from './types';
import type {DawCall} from './DawWorkspace';
import './daw-workflow.css';
export default function EventEditor({session,status,selected,index,busy,onCall}:{session:Session;status:Status;selected:string;index:number;busy:boolean;onCall:DawCall}) {
  const music=(session.project as typeof session.project&{music:MusicState}).music;
  const track=session.project.tracks.find(t=>t.id===selected),midi=music.midi.find(t=>t.id===selected);
  const [notes,setNotes]=useState<MidiNote[]>(midi?.notes??[]),[selection,setSelection]=useState<string[]>([]),[zoom,setZoom]=useState(36),[grid,setGrid]=useState(.25),[stems,showStems]=useState(false);
  const clips=track?(music.clips[track.id]??[{id:'source-'+track.id,start:0,offset:0,length:track.duration,gain:0,fade_in:0,fade_out:0}]):[];
  const clip=clips[index];
  useEffect(()=>{setNotes(midi?.notes??[]);setSelection([]);},[midi?.id,midi?.notes]);
  useEffect(()=>{showStems(false);},[selected]);
  // Native session updates own the canonical state; discard speculative edits on failure.
  async function save(next:MidiNote[]){if(!midi||busy||midi.locked||midi.frozen)return;setNotes(next);if(!await onCall('music_set_track',{id:midi.id,notes:next}))setNotes(midi.notes);}
  const changeNotes=(fn:(n:MidiNote[])=>MidiNote[])=>{const selected=selection.length?notes.filter(n=>selection.includes(n.id)):notes;void save([...notes.filter(n=>!selected.includes(n)),...fn(selected)]);};
  async function setClip(key:keyof AudioClip,value:number){if(!track||!clip||!Number.isFinite(value))return;let next={...clip,[key]:value};if(key==='length')next=editClip(clip,'resize-end',value-clip.length,track.duration);if(key==='offset')next=editClip(clip,'slip',value-clip.offset,track.duration);await onCall('music_set_clips',{id:track.id,clips:clips.map((c,i)=>i===index?next:c)});}
  const chords = useMemo(() => midi ? chordsAt(notes, status.position * music.bpm / 60) : [], [midi, notes, status.position, music.bpm]);
  if(!track)return <p className='daw-editor-empty'>Selecione um evento no projeto para editar áudio ou MIDI.</p>;
  const disabled=busy||!!midi?.locked||!!midi?.frozen;
  return <section className='daw-event-editor' aria-label='Editor inferior'>
    <header><strong>{midi?'Piano Roll':'Editor de áudio'} · {track.name}</strong><span>{midi?`${notes.length} notas`:`Evento ${index+1}`}</span>{chords.length>0&&<output className='chord-name' tabIndex={0} aria-label='Acorde no cursor' data-tip={'Acorde no cursor · '+chords.join(' / ')}>{chords[0]}</output>}</header>
    {midi?<>
      <div className='daw-project-toolbar'><label>Instrumento<select value={midi.instrument} disabled={disabled} onChange={e=>void onCall('music_set_track',{id:midi.id,instrument:e.target.value})}>{['piano','bass','drums','lead','pad','pluck','strings'].map(s=><option key={s}>{s}</option>)}</select></label><label>Grade<select value={grid} onChange={e=>setGrid(+e.target.value)}>{[.125,.25,.5,1].map(s=><option key={s} value={s}>1/{4/s}</option>)}</select></label>
      <ToolButton icon={Grid2X2} label='Quantizar notas' disabled={disabled} onClick={()=>changeNotes(n=>quantize(n,grid))}/><ToolButton icon={ArrowDown} label='Descer um semitom' disabled={disabled} onClick={()=>changeNotes(n=>transpose(n,-1))}/><ToolButton icon={ArrowUp} label='Subir um semitom' disabled={disabled} onClick={()=>changeNotes(n=>transpose(n,1))}/>
      <label>Velocity<input aria-label='Velocity da seleção' type='number' min='1' max='127' disabled={disabled||!selection.length} key={selection.join()+notes.find(n=>n.id===selection[0])?.velocity} defaultValue={notes.find(n=>n.id===selection[0])?.velocity??100} onBlur={e=>{const v=+e.target.value;if(v>=1&&v<=127)changeNotes(n=>n.map(x=>({...x,velocity:Math.round(v)})));}}/></label>
      <ToolButton icon={midi.locked?Unlock:Lock} label={midi.locked?'Desbloquear notas':'Bloquear notas'} disabled={busy} aria-pressed={midi.locked} onClick={()=>void onCall('music_set_track',{id:midi.id,locked:!midi.locked})}/><ToolButton icon={Snowflake} label={midi.frozen?'Descongelar pista':'Congelar pista'} disabled={busy} aria-pressed={midi.frozen} onClick={()=>void onCall('music_set_track',{id:midi.id,frozen:!midi.frozen})}/></div>
      <PianoRoll key={track.id} notes={notes} selection={selection} onSelection={setSelection} onPreview={setNotes} onCommit={save} disabled={disabled} grid={grid} zoom={zoom} onZoom={setZoom} beats={Math.max(64,...notes.map(n=>Math.ceil((n.beat+n.length)/4)*4+4))} center={music.center} collection={music.collection} position={status.position} bpm={music.bpm} onTransport={data=>void onCall('transport',data)}/>
      <VelocityLane notes={notes} selection={selection} disabled={disabled} onSelect={setSelection} onCommit={save}/>
    </>:clip?<><div className='daw-info-line'>{([['start','Início (s)',0,1800],['offset','Origem (s)',0,track.duration],['length','Duração (s)',.01,track.duration],['gain','Ganho (dB)',-60,24],['fade_in','Fade in (s)',0,clip.length],['fade_out','Fade out (s)',0,clip.length]] as const).map(([key,label,min,max])=><label key={key}>{label}<input type='number' step='.01' min={min} max={max} disabled={busy} key={`${clip.id}:${clip[key]}`} defaultValue={clip[key]} onBlur={e=>{if(+e.target.value!==clip[key])void setClip(key,+e.target.value);}}/></label>)}<ToolButton icon={VolumeX} label='Silenciar evento' disabled={busy} aria-pressed={!!clip.muted} onClick={()=>void onCall('music_set_clips',{id:track.id,clips:clips.map((c,i)=>i===index?{...c,muted:!c.muted}:c)})}/><ToolButton icon={Scissors} label='Dividir no cursor' disabled={busy||status.position<=clip.start||status.position>=clip.start+clip.length} onClick={()=>void onCall('music_set_clips',{id:track.id,clips:clips.flatMap((c,i)=>i===index?splitClip(c,status.position):[c])})}/></div>
    <div className='daw-source-wave' data-tip='Fonte completa e trecho usado no evento'><Waveform track={track}/><span style={{left:`${clip.offset/track.duration*100}%`,width:`${clip.length/track.duration*100}%`}}/></div>
    <ToolButton icon={Layers3} label='Separar o evento em stems' aria-expanded={stems} onClick={()=>showStems(v=>!v)}/>{stems&&<StemStudioPanel trackId={track.id} clipId={clip.id} disabled={busy} onCall={onCall}/>}</>:<p>Nenhum evento nesta pista. Cole um evento da mesma fonte ou desfaça a exclusão.</p>}
  </section>;
}
function VelocityLane({notes,selection,disabled,onSelect,onCommit}:{notes:MidiNote[];selection:string[];disabled:boolean;onSelect:(ids:string[])=>void;onCommit:(notes:MidiNote[])=>Promise<void>}) {
  const canvas=useRef<HTMLCanvasElement>(null),gesture=useRef<{id:string;before:MidiNote[];next:MidiNote[];pointer:number}|null>(null),[preview,setPreview]=useState<MidiNote[]|null>(null);
  const extent=Math.max(16,...notes.map(n=>n.beat+n.length));
  useEffect(()=>{const c=canvas.current;if(!c)return;const draw=()=>{const w=Math.max(1,c.clientWidth),h=76;c.width=w*devicePixelRatio;c.height=h*devicePixelRatio;const g=c.getContext('2d')!;g.scale(devicePixelRatio,devicePixelRatio);g.fillStyle='#101a27';g.fillRect(0,0,w,h);g.fillStyle='#9fadc1';g.font='10px sans-serif';g.fillText('Velocity',8,12);for(const n of preview??notes){g.fillStyle=selection.includes(n.id)?'#f3c079':'#5ec5bf';g.fillRect(8+n.beat/extent*(w-16),72-n.velocity/127*52,Math.max(3,Math.min(12,n.length/extent*(w-16))),n.velocity/127*52);}};const o=new ResizeObserver(draw);o.observe(c);draw();return()=>o.disconnect();},[notes,preview,selection,extent]);
  const cancel=()=>{gesture.current=null;setPreview(null);};
  useEffect(()=>{window.addEventListener('blur',cancel);return()=>window.removeEventListener('blur',cancel);},[]);
  return <canvas ref={canvas} tabIndex={0} className='daw-velocity' aria-label='Lane de velocity' data-tip='Arraste a haste para ajustar a intensidade da nota.' onKeyDown={e=>{if(e.key==='Escape'&&gesture.current){e.preventDefault();cancel();}}} onPointerDown={e=>{if(disabled||e.button!==0||!notes.length)return;const r=e.currentTarget.getBoundingClientRect(),x=e.clientX-r.left;const hit=notes.reduce((a,b)=>Math.abs(8+b.beat/extent*(r.width-16)-x)<Math.abs(8+a.beat/extent*(r.width-16)-x)?b:a);if(Math.abs(8+hit.beat/extent*(r.width-16)-x)>16)return;e.currentTarget.focus();e.currentTarget.setPointerCapture(e.pointerId);onSelect([hit.id]);gesture.current={id:hit.id,before:notes,next:notes,pointer:e.pointerId};}} onPointerMove={e=>{const g=gesture.current;if(!g||g.pointer!==e.pointerId)return;const r=e.currentTarget.getBoundingClientRect(),velocity=Math.max(1,Math.min(127,Math.round((72-(e.clientY-r.top))/52*127)));g.next=g.before.map(n=>n.id===g.id?{...n,velocity}:n);setPreview(g.next);}} onPointerUp={e=>{const g=gesture.current;cancel();if(g&&g.pointer===e.pointerId&&JSON.stringify(g.before)!==JSON.stringify(g.next))void onCommit(g.next);}} onPointerCancel={cancel} onLostPointerCapture={cancel}/>;
}
