import {Focus, Frame, Magnet, Pencil, ScanLine, ZoomIn, Grid2X2, CircleHelp} from 'lucide-react';
import {ToolButton,editorIcon} from './StudioTools';
import {memo,useEffect,useRef,useState} from 'react';
import {type AudioClip,type MusicState,splitClip,uid} from './music-tools';
import {editClip,type ClipOperation} from './pointer-engine';
import {moveEvents,duplicateEvents,eventWaveform} from './arrangement-edit';
import {useCommandScope,useCommandPreferences,shortcutTitle,runCommand} from './commands-react';
import {trackColor} from './color-engine';
import type {Track,Processing} from './types';
import './daw-workflow.css';
type Props={filtering?:boolean;tracks:Track[];music:MusicState;selectedTrack:string;selectedIndex:number;onSelect:(id:string,index:number)=>void;onCommit:(id:string,clips:AudioClip[])=>Promise<unknown>;onOpenMidi:(id:string)=>void;onOpenEditor?:(id:string)=>void;disabled:boolean;position:number;onTransport:(data:unknown)=>void;onToggle?:(id:string,key:'mute'|'solo')=>void;processing?:Record<string,Processing>};
type Drag={id:string;ids:string[];before:AudioClip[];base:AudioClip[];result:AudioClip[];x:number;op:ClipOperation;pointer:number;source:number;changed:boolean};
let clipClipboard:{trackId:string;clips:AudioClip[]}|null=null;
const tools=[['select','Selecionar'],['split','Cortar'],['erase','Apagar'],['zoom','Zoom'],['mute','Mute'],['play','Reproduzir']];
const EventWave=memo(function EventWave({track,clip}:{track:Track;clip:AudioClip}){return <svg className='daw-event-wave' viewBox='0 0 1000 60' preserveAspectRatio='none' aria-label={`Forma de onda de ${track.name}`}><path d={eventWaveform(track.waveform??[],track.duration,clip.offset,clip.length)} fill='none' stroke='currentColor' strokeWidth='2'/></svg>;},(a,b)=>a.track.waveform===b.track.waveform&&a.track.duration===b.track.duration&&a.track.name===b.track.name&&a.clip.offset===b.clip.offset&&a.clip.length===b.clip.length);
export default function AudioArrangement(p:Props){
  useCommandPreferences();
  const root=useRef<HTMLDivElement>(null),scroller=useRef<HTMLDivElement>(null),drag=useRef<Drag|null>(null),capture=useRef<HTMLElement|null>(null);
  const [preview,setPreview]=useState<{id:string;clips:AudioClip[]}|null>(null),[scale,setScale]=useState(40),[snap,setSnap]=useState(true),[division,setDivision]=useState(.25),[tool,setTool]=useState('select'),[menu,setMenu]=useState<{x:number;y:number}|null>(null),[extras,setExtras]=useState<string[]>([]),[follow,setFollow]=useState(false),[info,setInfo]=useState(true),[notice,setNotice]=useState('');
  const grid=60/p.music.bpm*division;
  const canonical=(t:Track):AudioClip[]=>p.music.clips[t.id]??[{id:'source-'+t.id,start:0,offset:0,length:t.duration,gain:0,fade_in:0,fade_out:0}];
  const displayed=(t:Track)=>preview?.id===t.id?preview.clips:canonical(t);
  const track=p.tracks.find(t=>t.id===p.selectedTrack),clips=track?canonical(track):[],clip=clips[p.selectedIndex],isMidi=(id:string)=>p.music.midi.some(t=>t.id===id);
  const selected=[...new Set([...extras,...(clip?[clip.id]:[])])],chosen=clips.filter(c=>selected.includes(c.id));
  const editable=!!track&&!isMidi(track.id)&&!p.disabled&&!drag.current;
  const extent=Math.min(1800,Math.max(16,...p.tracks.flatMap(t=>displayed(t).map(c=>c.start+c.length+8)))),width=Math.max(600,extent*scale);
  const meter=(p.music.meter??'4/4').split('/').map(Number),bar=60/p.music.bpm*(meter[0]||4)*4/(meter[1]||4);
  useEffect(()=>{setExtras([]);},[p.selectedTrack]);
  useEffect(()=>{const el=scroller.current;if(follow&&el){const x=p.position*scale;if(x<el.scrollLeft||x>el.scrollLeft+el.clientWidth-230)el.scrollLeft=Math.max(0,x-80);}},[p.position,follow,scale]);
  function cancel(){const d=drag.current;drag.current=null;setPreview(null);if(d&&capture.current?.hasPointerCapture(d.pointer))capture.current.releasePointerCapture(d.pointer);capture.current=null;}
  useEffect(()=>{window.addEventListener('blur',cancel);return()=>{window.removeEventListener('blur',cancel);drag.current=null;};},[]);
  useEffect(()=>{if(p.disabled)cancel();},[p.disabled]);
  const commit=(cs:AudioClip[])=>{if(editable&&track&&JSON.stringify(cs)!==JSON.stringify(clips))void p.onCommit(track.id,cs);};
  function openEditor(){if(track)(p.onOpenEditor??p.onOpenMidi)(track.id);}
  function copy(){if(track&&chosen.length)clipClipboard={trackId:track.id,clips:chosen.map(c=>({...c}))};}
  function paste(origin=false){if(!track||isMidi(track.id)||!clipClipboard||p.disabled)return;if(clipClipboard.trackId!==track.id){setNotice('Cole na pista de origem: transferência de áudio entre pistas ainda não é suportada.');return;}const delta=origin?0:p.position-Math.min(...clipClipboard.clips.map(c=>c.start));const added=clipClipboard.clips.map(c=>({...c,id:uid(),start:c.start+delta}));if(added.some(c=>c.start<0||c.start+c.length>1800||c.offset+c.length>track.duration)){setNotice('A seleção excede os limites do projeto ou da fonte.');return;}setNotice('');commit([...clips,...added]);}
  function fit(selection=false){const start=selection&&chosen.length?Math.min(...chosen.map(c=>c.start)):0,end=selection&&chosen.length?Math.max(...chosen.map(c=>c.start+c.length)):extent;const z=Math.max(.5,Math.min(200,((scroller.current?.clientWidth??900)-220)/Math.max(.1,end-start)));setScale(z);requestAnimationFrame(()=>{if(scroller.current)scroller.current.scrollLeft=Math.max(0,start*z-15);});}
  function locate(direction:number){const starts=p.tracks.flatMap(t=>canonical(t).map(c=>c.start)).filter(t=>direction>0?t>p.position+.001:t<p.position-.001).sort((a,b)=>a-b);const at=direction>0?starts[0]:starts.at(-1);if(at!==undefined)p.onTransport({action:'seek',seconds:at});}
  const setToolFocus=(s:string)=>{cancel();setTool(s);root.current?.focus({preventScroll:true});};
  useCommandScope({
    'edit.undo':drag.current?()=>cancel():undefined,
    'edit.cancel':()=>{cancel();setMenu(null);},'edit.snap':()=>setSnap(s=>!s),
    'edit.copy':copy,'edit.cut':()=>{if(editable){copy();commit(clips.filter(c=>!selected.includes(c.id)));}},'edit.paste':()=>paste(),'edit.pasteOrigin':()=>paste(true),
    'edit.duplicate':()=>commit(duplicateEvents(clips,selected)),
    'edit.delete':()=>commit(clips.filter(c=>!selected.includes(c.id))),
    'edit.selectAll':()=>setExtras(clips.map(c=>c.id)),'edit.selectNone':()=>{setExtras([]);p.onSelect(p.selectedTrack,-1);},
    'edit.split':()=>commit(clips.flatMap(c=>selected.includes(c.id)?splitClip(c,p.position):[c])),
    'edit.quantize':()=>commit(clips.map(c=>selected.includes(c.id)?{...c,start:Math.min(1800-c.length,Math.max(0,Math.round(c.start/grid)*grid))}:c)),
    'edit.moveToCursor':()=>{if(chosen.length)commit(moveEvents(clips,selected,p.position-Math.min(...chosen.map(c=>c.start))));},
    'edit.muteEvents':()=>commit(clips.map(c=>selected.includes(c.id)?{...c,muted:!c.muted}:c)),
    'edit.open':openEditor,
    'nudge.left':()=>commit(moveEvents(clips,selected,-grid)),'nudge.right':()=>commit(moveEvents(clips,selected,grid)),
    'transport.locators':()=>{if(chosen.length)p.onTransport({action:'loop',enabled:true,start:Math.min(...chosen.map(c=>c.start)),end:Math.max(...chosen.map(c=>c.start+c.length))});},
    'transport.selection':()=>{if(chosen.length)p.onTransport({action:'seek',seconds:Math.min(...chosen.map(c=>c.start))});},
    'transport.nextEvent':()=>locate(1),'transport.previousEvent':()=>locate(-1),
    'view.follow':()=>setFollow(v=>!v),'view.info':()=>setInfo(v=>!v),
    'zoom.in':()=>setScale(s=>Math.min(200,s*1.25)),'zoom.out':()=>setScale(s=>Math.max(.5,s/1.25)),
    'zoom.full':()=>fit(),'zoom.selection':()=>fit(true),
    'tool.previous':()=>setToolFocus(tools[(tools.findIndex(t=>t[0]===tool)+tools.length-1)%tools.length][0]),'tool.next':()=>setToolFocus(tools[(tools.findIndex(t=>t[0]===tool)+1)%tools.length][0]),
    ...Object.fromEntries(tools.map(([id])=>['tool.'+id,()=>setToolFocus(id)])),
  },()=>!!root.current?.contains(document.activeElement),20);
  function start(e:React.PointerEvent<HTMLElement>,t:Track,c:AudioClip,index:number){
    e.preventDefault();e.stopPropagation();setMenu(null);root.current?.focus({preventScroll:true});
    const add=e.shiftKey||e.ctrlKey&&!e.altKey;let ids=selected;
    if(t.id!==p.selectedTrack||!selected.includes(c.id)){ids=add&&t.id===p.selectedTrack?[...selected,c.id]:[c.id];setExtras(ids.filter(id=>id!==c.id));}
    p.onSelect(t.id,index);
    if(e.button===2){setMenu({x:e.clientX,y:e.clientY});return;}if(e.button!==0||p.disabled||isMidi(t.id))return;
    if(tool==='zoom'){fit(true);return;}if(tool==='play'){p.onTransport({action:'seek',seconds:c.start});p.onTransport({action:'play'});return;}
    const before=canonical(t).map(c=>({...c}));let base=before.map(c=>({...c}));const target=e.target as HTMLElement;
    const op=(target.dataset.operation??(e.ctrlKey&&e.altKey?'slip':'move')) as ClipOperation;
    if(e.altKey&&!e.ctrlKey&&op==='move'){const copies=base.filter(c=>ids.includes(c.id)).map(c=>({...c,id:uid()}));base.push(...copies);ids=copies.map(c=>c.id);}
    const lane=e.currentTarget.closest('.ycs-event-lane')!.getBoundingClientRect(),at=(e.clientX-lane.left)/scale;
    let result=base,changed=false;
    if(tool==='mute'){result=before.map(x=>ids.includes(x.id)?{...x,muted:!x.muted}:x);changed=true;}
    if(tool==='erase'){result=before.filter(x=>!ids.includes(x.id));changed=true;}
    if(tool==='split'){const pos=snap&&!e.ctrlKey?Math.round(at/grid)*grid:at;result=before.flatMap(x=>ids.includes(x.id)?splitClip(x,pos):[x]);changed=JSON.stringify(result)!==JSON.stringify(before);}
    drag.current={id:t.id,ids:op==='move'?ids:[c.id],before,base,result,x:e.clientX,op,pointer:e.pointerId,source:t.duration,changed};capture.current=e.currentTarget;e.currentTarget.setPointerCapture(e.pointerId);setPreview({id:t.id,clips:result});
  }
  function move(e:React.PointerEvent<HTMLElement>){const d=drag.current;if(!d||e.pointerId!==d.pointer||tool!=='select')return;let delta=(e.clientX-d.x)/scale;if(snap&&!e.ctrlKey)delta=Math.round(delta/grid)*grid;d.changed=delta!==0;d.result=d.op==='move'?moveEvents(d.base,d.ids,delta):d.base.map(c=>d.ids.includes(c.id)?editClip(c,d.op,delta,d.source):c);setPreview({id:d.id,clips:d.result});}
  function end(e:React.PointerEvent<HTMLElement>){const d=drag.current;if(!d||e.pointerId!==d.pointer)return;move(e);const should=d.changed&&JSON.stringify(d.before)!==JSON.stringify(d.result);drag.current=null;capture.current=null;if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId);setPreview(null);if(should)void p.onCommit(d.id,d.result);}
  const barStep=Math.max(1,Math.ceil(56/(bar*scale)));
  return <div ref={root} className='daw-arrangement' tabIndex={0} aria-label='Editor de eventos de áudio'>
    <div className='ycs-tools' role='toolbar' aria-label='Ferramentas de arranjo'>{tools.map(([id,label])=><ToolButton key={id} icon={editorIcon(id)} label={label} aria-pressed={tool===id} hint={shortcutTitle('tool.'+id)} onClick={()=>setToolFocus(id)}/>)}
      <ToolButton icon={Magnet} label='Ajustar à grade' aria-pressed={snap} hint={shortcutTitle('edit.snap')} onClick={()=>setSnap(s=>!s)}/>
      <label className='tool-field' data-tip='Grade do arranjo'><Grid2X2 size={15}/><select aria-label='Grade do arranjo' value={division} onChange={e=>setDivision(+e.target.value)}>{[.125,.25,.5,1,2,4].map(v=><option key={v} value={v}>{v===4?'1 comp.':`1/${4/v}`}</option>)}</select></label>
      <ToolButton icon={ScanLine} label='Seguir cursor' aria-pressed={follow} hint={shortcutTitle('view.follow')} onClick={()=>setFollow(v=>!v)}/>
      <ToolButton icon={Frame} label='Projeto inteiro' hint={shortcutTitle('zoom.full')} onClick={()=>fit()}/>
      <ToolButton icon={Focus} label='Zoom da seleção' disabled={!chosen.length} hint={shortcutTitle('zoom.selection')} onClick={()=>fit(true)}/>
      <label className='tool-field' data-tip='Zoom do arranjo'><ZoomIn size={15}/><input aria-label='Zoom do arranjo' type='range' min='.5' max='200' step='.5' value={scale} onChange={e=>setScale(+e.target.value)}/></label>
      <span tabIndex={0} aria-label='Gestos de edição' data-tip='Arraste para mover. Alt duplica. As bordas recortam. Escape cancela.'><CircleHelp size={15}/></span></div>
    {info&&<div className='daw-info-summary' aria-label='Linha de informação'>{clip?<><strong>{track?.name}</strong><span>{chosen.length} evento(s)</span><span>Início {clip.start.toFixed(3)} s</span><span>Duração {clip.length.toFixed(3)} s</span><span>Origem {clip.offset.toFixed(3)} s</span><span>{clip.gain.toFixed(1)} dB</span><ToolButton icon={Pencil} label='Editar valores do evento' onClick={openEditor}/></>:<span>Selecione um evento</span>}</div>}
    <div ref={scroller} className='daw-arrangement-scroll' onWheel={e=>{if(e.ctrlKey){e.preventDefault();setScale(s=>Math.max(.5,Math.min(200,s*(e.deltaY<0?1.15:1/1.15))));}}}>
      <div className='daw-ruler-row' style={{width:width+200}}><div className='daw-track-header'>Pistas</div><div className='daw-ruler' style={{width}} onPointerDown={e=>{if(e.button===0){const r=e.currentTarget.getBoundingClientRect();p.onTransport({action:'seek',seconds:Math.max(0,(e.clientX-r.left)/scale)});root.current?.focus();}}}>{Array.from({length:Math.ceil(extent/bar/barStep)+1},(_,i)=><span key={i} style={{left:i*bar*barStep*scale}}>{i*barStep+1}</span>)}</div></div>
      {p.tracks.map((t,trackIndex)=><div className='daw-track-row' key={t.id} style={{width:width+200}}>
        <div className='daw-track-header' data-selected={p.selectedTrack===t.id} style={{borderLeftColor:trackColor(t)}} onClick={()=>{p.onSelect(t.id,0);root.current?.focus();}}><small>{String(trackIndex+1).padStart(2,'0')} · {isMidi(t.id)?'MIDI':t.channels===1?'MONO':'STEREO'}</small><strong title={t.name}>{t.name}</strong>{p.onToggle&&<div>{(['mute','solo'] as const).map(key=><button key={key} disabled={p.disabled} aria-label={`${key==='mute'?'Mute':'Solo'} ${t.name}`} aria-pressed={!!p.processing?.[t.id]?.[key]} data-tip={`${key==='mute'?'Silenciar':'Ouvir solo'} · ${t.name}`} onClick={e=>{e.stopPropagation();p.onSelect(t.id,0);p.onToggle?.(t.id,key);}}>{key==='mute'?'M':'S'}</button>)}<button onClick={e=>{e.stopPropagation();p.onSelect(t.id,0);(p.onOpenEditor??p.onOpenMidi)(t.id);}} aria-label={`Editar ${t.name}`} data-tip={`Editar ${t.name}`}><Pencil size={12}/></button></div>}</div>
        <div className='ycs-event-lane' style={{width,backgroundSize:`${Math.max(1,bar*scale)}px 100%`}} onDoubleClick={e=>{if(e.target===e.currentTarget){const r=e.currentTarget.getBoundingClientRect();p.onTransport({action:'seek',seconds:(e.clientX-r.left)/scale});}}}>
          <span className='daw-playhead' style={{left:p.position*scale}}/>
          {displayed(t).map((c,index)=><div key={c.id} className='ycs-event' role='button' tabIndex={0} aria-label={`Evento ${t.name} ${index+1}`} aria-pressed={p.selectedTrack===t.id&&selected.includes(c.id)} style={{opacity:c.muted?.35:1,left:c.start*scale,width:Math.max(7,c.length*scale),borderColor:trackColor(t)}} onFocus={()=>p.onSelect(t.id,index)} onPointerDown={e=>start(e,t,c,index)} onPointerMove={move} onPointerUp={end} onPointerCancel={cancel} onLostPointerCapture={()=>{if(drag.current)cancel();}} onContextMenu={e=>e.preventDefault()} onDoubleClick={()=>{p.onSelect(t.id,index);(p.onOpenEditor??p.onOpenMidi)(t.id);}}>
            <span className='daw-event-caption'>{t.name}</span>
            {isMidi(t.id)?<svg className='daw-event-wave' viewBox='0 0 1000 60' preserveAspectRatio='none' aria-label='Notas MIDI'>{p.music.midi.find(m=>m.id===t.id)?.notes.map(n=><rect key={n.id} x={n.beat*60/p.music.bpm/Math.max(.01,c.length)*1000} y={58-(n.pitch-24)/72*56} width={Math.max(2,n.length*60/p.music.bpm/Math.max(.01,c.length)*1000)} height='2' fill='currentColor'/>)}</svg>:<EventWave track={t} clip={c}/>}
            {!isMidi(t.id)&&<><svg className='daw-fade-overlay' viewBox='0 0 100 100' preserveAspectRatio='none'><path d={`M0 100 L${c.fade_in/c.length*100} 0 M${100-c.fade_out/c.length*100} 0 L100 100`} stroke='#f3c079' fill='none' vectorEffect='non-scaling-stroke'/></svg><i className='ycs-event-handle left' data-operation='resize-start'/><i className='ycs-event-handle right' data-operation='resize-end'/><i className='ycs-event-fade in' data-operation='fade-in'/><i className='ycs-event-fade out' data-operation='fade-out'/></>}
          </div>)}
        </div></div>)}
      {!p.tracks.length&&<p className='daw-editor-empty'>{p.filtering?'Nenhuma pista encontrada.':'Importe áudio ou adicione um instrumento.'}</p>}
    </div>
    {menu&&<div className='ycs-context' style={{left:Math.min(menu.x,window.innerWidth-230),top:Math.min(menu.y,window.innerHeight-280)}}>{['edit.open','edit.copy','edit.cut','edit.paste','edit.duplicate','edit.split','edit.muteEvents','edit.delete'].map(id=><button key={id} disabled={p.disabled} onClick={()=>{root.current?.focus();runCommand(id);setMenu(null);}}>{shortcutTitle(id)}</button>)}<button onClick={()=>setMenu(null)}>Fechar</button></div>}{notice&&<p role='status'>{notice}</p>}
  </div>;
}
