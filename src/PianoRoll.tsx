import {Magnet} from 'lucide-react';
import {ToolButton,editorIcon} from './StudioTools';
import {useEffect,useRef,useState} from 'react';
import {duplicate,quantize,scales,uid,type MidiNote} from './music-tools';
import {startNotes,updateNotes,endNotes,splitNotes,glueNotes,type NoteTransaction} from './pointer-engine';
import {useCommandScope,useCommandPreferences,shortcutTitle,runCommand} from './commands-react';
type Props={notes:MidiNote[];selection:string[];onSelection:(ids:string[])=>void;onPreview:(notes:MidiNote[])=>void;onCommit:(notes:MidiNote[])=>Promise<void>;disabled:boolean;grid:number;zoom:number;onZoom:(z:number)=>void;beats:number;center:number;collection:string;position:number;bpm:number;onTransport:(data:unknown)=>void};
const toolNames={select:'Selecionar',range:'Região',split:'Cortar',glue:'Unir',erase:'Apagar',zoom:'Zoom',draw:'Desenhar',play:'Reproduzir',drum:'Baqueta'};
type Tool=keyof typeof toolNames;
const tools=Object.keys(toolNames) as Tool[];
let clipboard:MidiNote[]=[];
export default function PianoRoll(p:Props){
  const preset=useCommandPreferences();const [tool,setTool]=useState<Tool>('select'),[snap,setSnap]=useState(true),[menu,setMenu]=useState<{x:number;y:number}|null>(null),[box,setBox]=useState<{x:number;y:number;w:number;h:number}|null>(null);
  const root=useRef<HTMLDivElement>(null),canvas=useRef<HTMLCanvasElement>(null),gesture=useRef<NoteTransaction|null>(null),initialSelection=useRef<string[]>([]),marquee=useRef<{x:number;y:number;add:boolean}|null>(null),pointer=useRef<number|null>(null),pan=useRef<{x:number;y:number;left:number;top:number}|null>(null);
  const latest=useRef(p);latest.current=p;const row=14,low=24,high=96,width=Math.min(32760,p.beats*p.zoom+60),height=(high-low+1)*row+24;
  function cancel(){const t=gesture.current,restore=!!t||!!marquee.current;gesture.current=null;marquee.current=null;pan.current=null;setBox(null);if(t)p.onPreview(endNotes(t,true).notes);if(restore)p.onSelection(initialSelection.current);const id=pointer.current;pointer.current=null;if(id!==null&&canvas.current?.hasPointerCapture(id))canvas.current.releasePointerCapture(id);}
  const cancelRef=useRef(cancel);cancelRef.current=cancel;
  useEffect(()=>{const blur=()=>{if(gesture.current||marquee.current)cancelRef.current();};window.addEventListener('blur',blur);return()=>{window.removeEventListener('blur',blur);gesture.current=null;};},[]);
  useEffect(()=>{if(p.disabled&&gesture.current)cancelRef.current();},[p.disabled]);
  useEffect(()=>{const c=canvas.current,g=c?.getContext('2d');if(!g)return;g.fillStyle='#0a1420';g.fillRect(0,0,width,height);
    for(let pitch=low;pitch<=high;pitch++){const y=24+(high-pitch)*row,inside=(scales[p.collection]??scales.AEOLIAN).includes((pitch-p.center+12)%12);g.fillStyle=inside?'#182839':'#0d1926';g.fillRect(52,y,width-52,row-1);g.fillStyle='#91a2b9';g.font='10px monospace';g.fillText(['C','C♯','D','E♭','E','F','F♯','G','A♭','A','B♭','B'][pitch%12]+(Math.floor(pitch/12)-1),2,y+11);}
    for(let beat=0;beat<=p.beats;beat+=p.grid){const x=52+beat*p.zoom;g.strokeStyle=beat%4===0?'#68778a':Number.isInteger(beat)?'#2b3a4e':'#1c2b3c';g.beginPath();g.moveTo(x,24);g.lineTo(x,height);g.stroke();if(beat%4===0){g.fillStyle='#c7d0dd';g.fillText(String(beat/4+1),x+3,15);}}
    for(const n of p.notes){const x=52+n.beat*p.zoom,y=24+(high-n.pitch)*row;g.fillStyle=p.selection.includes(n.id)?'#f2c279':'#5ec5bf';g.globalAlpha=.35+.65*n.velocity/127;g.fillRect(x,y+1,Math.max(3,n.length*p.zoom-1),row-2);}g.globalAlpha=1;
    const cursor=52+p.position*p.bpm/60*p.zoom;g.strokeStyle='#fff';g.beginPath();g.moveTo(cursor,0);g.lineTo(cursor,height);g.stroke();
    if(box){g.fillStyle='#a5cfed30';g.fillRect(box.x,box.y,box.w,box.h);g.strokeStyle='#e4c48b';g.strokeRect(box.x,box.y,box.w,box.h);}
  },[p.notes,p.selection,p.grid,p.zoom,p.beats,p.center,p.collection,p.position,p.bpm,width,height,box]);
  const selected=()=>p.notes.filter(n=>p.selection.includes(n.id));
  const edit=(f:(n:MidiNote[])=>MidiNote[])=>{if(p.disabled||gesture.current||!p.selection.length)return;void p.onCommit(f(p.notes));};
  const cycle=(d:number)=>setTool(tools[(tools.indexOf(tool)+d+tools.length)%tools.length]);
  useCommandScope({
    'edit.undo':gesture.current?()=>cancel():undefined,
    'edit.cancel':()=>{cancel();setMenu(null);},'edit.selectAll':()=>p.onSelection(p.notes.map(n=>n.id)),'edit.selectNone':()=>p.onSelection([]),
    'edit.delete':()=>edit(ns=>ns.filter(n=>!p.selection.includes(n.id))),
    'edit.duplicate':()=>edit(ns=>[...ns,...duplicate(selected())]),
    'edit.copy':()=>{clipboard=selected().map(n=>({...n}));},
    'edit.cut':()=>edit(ns=>{clipboard=selected().map(n=>({...n}));return ns.filter(n=>!p.selection.includes(n.id));}),
    'edit.paste':()=>{if(p.disabled||!clipboard.length||gesture.current)return;const anchor=Math.min(...clipboard.map(n=>n.beat)),at=p.position*p.bpm/60,copied=clipboard.map(n=>({...n,id:uid(),beat:n.beat-anchor+at}));void p.onCommit([...p.notes,...copied]);p.onSelection(copied.map(n=>n.id));},
    'edit.quantize':()=>edit(ns=>[...ns.filter(n=>!p.selection.includes(n.id)),...quantize(selected(),p.grid)]),
    'edit.split':()=>edit(ns=>splitNotes(ns,p.selection,p.position*p.bpm/60)),
    'edit.snap':()=>setSnap(s=>!s),'zoom.in':()=>p.onZoom(Math.min(160,p.zoom*1.25)),'zoom.out':()=>p.onZoom(Math.max(16,p.zoom/1.25)),
    'transport.locators':()=>{const ns=selected();if(ns.length)p.onTransport({action:'loop',enabled:true,start:Math.min(...ns.map(n=>n.beat))*60/p.bpm,end:Math.max(...ns.map(n=>n.beat+n.length))*60/p.bpm});},
    'tool.previous':()=>cycle(-1),'tool.next':()=>cycle(1),
    ...Object.fromEntries(tools.map(t=>['tool.'+t,()=>{if(gesture.current)cancel();setTool(t);}]))
  },()=>!!root.current?.contains(document.activeElement),30);
  function point(e:React.PointerEvent<HTMLCanvasElement>){const r=e.currentTarget.getBoundingClientRect();const x=(e.clientX-r.left)*width/r.width,y=(e.clientY-r.top)*height/r.height;return{x,y,beat:Math.max(0,(x-52)/p.zoom),pitch:Math.max(low,Math.min(high,high-Math.floor((y-24)/row)))};}
  function down(e:React.PointerEvent<HTMLCanvasElement>){setMenu(null);e.currentTarget.focus({preventScroll:true});initialSelection.current=[...p.selection];const q=point(e);if(e.button===1){e.preventDefault();const el=root.current?.querySelector('.music-roll');if(el)pan.current={x:e.clientX,y:e.clientY,left:el.scrollLeft,top:el.scrollTop};e.currentTarget.setPointerCapture(e.pointerId);pointer.current=e.pointerId;return;}
    if(q.x<52)return;if(q.y<24){p.onTransport({action:'seek',seconds:q.beat*60/p.bpm});return;}
    const hit=[...p.notes].reverse().find(n=>n.pitch===q.pitch&&q.beat>=n.beat&&q.beat<=n.beat+n.length);
    if(e.button===2){if(hit&&!p.selection.includes(hit.id))p.onSelection([hit.id]);if(preset.preset==='ycs'&&hit&&!p.disabled){const t=startNotes(p.notes,[hit.id],'replace',q.beat,q.pitch);t.working=p.notes.filter(n=>n.id!==hit.id);t.changed=true;gesture.current=t;p.onPreview(t.working);pointer.current=e.pointerId;e.currentTarget.setPointerCapture(e.pointerId);}else setMenu({x:e.clientX,y:e.clientY});return;}
    if(e.button!==0)return;
    if(tool==='zoom'){p.onZoom(Math.max(16,Math.min(160,p.zoom*(e.altKey?.8:1.25))));return;}
    if(tool==='play'){p.onTransport({action:'seek',seconds:q.beat*60/p.bpm});p.onTransport({action:'play'});return;}
    const ids=hit?(e.shiftKey?[...new Set([...p.selection,hit.id])]:p.selection.includes(hit.id)?p.selection:[hit.id]):[];
    if(tool==='range'||(!hit&&tool==='select'&&preset.preset!=='ycs')){marquee.current={x:q.x,y:q.y,add:e.shiftKey};if(!e.shiftKey)p.onSelection([]);pointer.current=e.pointerId;e.currentTarget.setPointerCapture(e.pointerId);return;}
    if(p.disabled)return;
    let t:NoteTransaction;
    if(hit&&(tool==='erase'||tool==='split'||tool==='glue')){
      t=startNotes(p.notes,ids,'replace',q.beat,q.pitch);const at=snap&&!e.ctrlKey?Math.round(q.beat/p.grid)*p.grid:q.beat;
      const glueIds=ids.length>1?ids:p.notes.filter(n=>n.pitch===hit.pitch&&n.beat>=hit.beat).sort((a,b)=>a.beat-b.beat).slice(0,2).map(n=>n.id);
      t.working=tool==='erase'?p.notes.filter(n=>!ids.includes(n.id)):tool==='split'?splitNotes(p.notes,ids,at):glueNotes(p.notes,glueIds);t.changed=true;
    }else if(hit){const right=52+(hit.beat+hit.length)*p.zoom,left=52+hit.beat*p.zoom;const op=e.altKey?'move':q.x>right-6?'resize-end':q.x<left+5?'resize-start':'move';t=startNotes(p.notes,ids,op,q.beat,q.pitch,e.altKey);}
    else if(tool==='draw'||tool==='drum'||preset.preset==='ycs'){
      const beat=snap&&!e.ctrlKey?Math.floor(q.beat/p.grid)*p.grid:q.beat,n={id:uid(),beat,length:p.grid,pitch:q.pitch,velocity:90};t=startNotes(p.notes,[n.id],'draw',q.beat,q.pitch);t.base=[...p.notes,n];t.working=t.base;t.changed=true;
    }else return;
    gesture.current=t;p.onSelection(t.ids);p.onPreview(t.working);pointer.current=e.pointerId;e.currentTarget.setPointerCapture(e.pointerId);
  }
  function move(e:React.PointerEvent<HTMLCanvasElement>){if(pointer.current!==e.pointerId)return;const q=point(e);
    if(pan.current){const el=root.current?.querySelector('.music-roll');if(el){el.scrollLeft=pan.current.left-(e.clientX-pan.current.x);el.scrollTop=pan.current.top-(e.clientY-pan.current.y);}return;}
    const m=marquee.current;if(m){const b={x:Math.min(m.x,q.x),y:Math.min(m.y,q.y),w:Math.abs(m.x-q.x),h:Math.abs(m.y-q.y)};setBox(b);const ids=p.notes.filter(n=>{const x=52+n.beat*p.zoom,y=24+(high-n.pitch)*row;return x+n.length*p.zoom>=b.x&&x<=b.x+b.w&&y+row>=b.y&&y<=b.y+b.h;}).map(n=>n.id);p.onSelection([...new Set([...(m.add?initialSelection.current:[]),...ids])]);return;}
    if(gesture.current)p.onPreview(updateNotes(gesture.current,q.beat,q.pitch,snap&&!e.ctrlKey?p.grid:0));
  }
  function up(e:React.PointerEvent<HTMLCanvasElement>){if(pointer.current!==e.pointerId)return;move(e);const t=gesture.current;gesture.current=null;marquee.current=null;pan.current=null;pointer.current=null;setBox(null);if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId);if(t){const done=endNotes(t);p.onPreview(done.notes);if(done.commit)void p.onCommit(done.notes);else p.onSelection(initialSelection.current);}}
  return <div ref={root}><div className='ycs-tools' role='toolbar' aria-label='Ferramentas MIDI'>{tools.map(t=><ToolButton key={t} icon={editorIcon(t)} label={toolNames[t]} aria-pressed={tool===t} hint={shortcutTitle('tool.'+t)} onClick={()=>{setTool(t);canvas.current?.focus({preventScroll:true});}}/>)}
    <ToolButton icon={Magnet} label='Ajustar notas à grade' hint={shortcutTitle('edit.snap')} aria-pressed={snap} onClick={()=>setSnap(s=>!s)}/></div>
  <div className='music-roll' onWheel={e=>{if(e.ctrlKey){e.preventDefault();p.onZoom(Math.min(160,Math.max(16,p.zoom*(e.deltaY<0?1.1:1/1.1))));}}}><canvas ref={canvas} className='ycs-roll-canvas' width={width} height={height} tabIndex={0} aria-label='Piano roll editável' data-tip='Alt duplica. As bordas ajustam a duração. Escape cancela o gesto.' onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={()=>cancel()} onLostPointerCapture={()=>{if(gesture.current||marquee.current)cancel();}} onContextMenu={e=>e.preventDefault()}/></div>

  {menu&&<div className='ycs-context' role='menu' style={{left:Math.min(menu.x,window.innerWidth-240),top:Math.min(menu.y,window.innerHeight-260)}}>{['edit.copy','edit.cut','edit.paste','edit.duplicate','edit.split','edit.quantize','edit.delete'].map(id=><button role='menuitem' key={id} disabled={p.disabled} onClick={()=>{canvas.current?.focus();runCommand(id);setMenu(null);}}>{shortcutTitle(id)}</button>)}<button onClick={()=>setMenu(null)}>Fechar</button></div>}
  </div>;
}
