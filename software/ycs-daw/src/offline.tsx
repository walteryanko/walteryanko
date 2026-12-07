import {useState,useRef} from 'react';
import {createRoot} from 'react-dom/client';
import PatternComposer from './PatternComposer';
import type {MidiNote} from './music-tools';
type Batch={notes:MidiNote[],drums:boolean};
function midi(batches:Batch[],bpm:number){
  const events=batches.flatMap(({notes,drums})=>notes.flatMap(n=>[[Math.round(n.beat*480),drums?153:144,n.pitch,n.velocity],[Math.round((n.beat+n.length)*480),drums?137:128,n.pitch,0]])).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
  const tempo=Math.round(60000000/bpm),bytes=[0,255,81,3,tempo>>>16,(tempo>>>8)&255,tempo&255];let last=0;
  for(const [tick,op,p,v] of events){let n=tick-last;const d=[n&127];while((n>>>=7)>0)d.unshift((n&127)|128);bytes.push(...d,op,p,v);last=tick;}
  bytes.push(0,255,47,0);const k=bytes.length;
  return new Uint8Array([77,84,104,100,0,0,0,6,0,0,0,1,1,224,77,84,114,107,k>>>24,(k>>>16)&255,(k>>>8)&255,k&255,...bytes]);
}
function Editor(){
 const [batches,set]=useState<Batch[]>([]),[drums,D]=useState(true),[bpm,B]=useState(120),[cursor,C]=useState(0),[message,M]=useState('Nenhuma nota inserida.');const audio=useRef<AudioContext|null>(null);
 const count=batches.reduce((sum,b)=>sum+b.notes.length,0);
 async function stop(){if(audio.current){const a=audio.current;audio.current=null;await a.close();}}
 async function play(){await stop();const a=new AudioContext();audio.current=a;await a.resume();const t=a.currentTime+.04;let end=t;for(const b of batches)for(const n of b.notes){const osc=a.createOscillator(),gain=a.createGain(),at=t+n.beat*60/bpm,len=n.length*60/bpm;osc.type=b.drums?'triangle':'sine';osc.frequency.value=440*Math.pow(2,(n.pitch-69)/12);gain.gain.setValueAtTime(.0001,at);gain.gain.exponentialRampToValueAtTime(Math.max(.002,n.velocity/1800),at+.007);gain.gain.exponentialRampToValueAtTime(.0001,at+Math.max(.02,len));osc.connect(gain).connect(a.destination);osc.start(at);osc.stop(at+Math.max(.03,len+.01));end=Math.max(end,at+len);}setTimeout(()=>{if(audio.current===a)void stop()},(end-a.currentTime+.2)*1000);}
 function save(){const u=URL.createObjectURL(new Blob([midi(batches,bpm)],{type:'audio/midi'})),a=document.createElement('a');a.href=u;a.download='ycs-padrao.mid';a.click();setTimeout(()=>URL.revokeObjectURL(u),3000);}
 return <main><header><small>YANKO CREATIVE STUDIO / EDIÇÃO PÚBLICA</small><h1>YCS DAW <span>· Editor MIDI</span></h1><p>Monte um padrão ou acorde, insira as notas e exporte a sequência. Tudo funciona neste computador.</p></header><section><div className="music-settings"><label>Pista<select aria-label="Pista" value={drums?'drums':'notes'} onChange={e=>D(e.target.value==='drums')}><option value="drums">Percussão</option><option value="notes">Notas e acordes</option></select></label><label>Tempo (BPM)<input type="number" min="40" max="240" value={bpm} onChange={e=>B(Math.max(40,Math.min(240,Number(e.target.value))))}/></label><label>Cursor (beats)<input type="number" min="0" max="256" value={cursor} onChange={e=>C(Math.max(0,Math.min(256,Number(e.target.value))))}/></label></div><PatternComposer key={String(drums)} drums={drums} disabled={false} seed={42} center={0} collection="DORIAN" cursor={cursor} onInsert={async notes=>{set(a=>[...a,{notes,drums}]);M(notes.length+' notas inseridas.')}}/></section><section><h2>Sequência · {count} {count===1?'nota':'notas'}</h2><p>Ouça uma referência sintetizada ou abra o MIDI no instrumento da sua preferência.</p><button disabled={!count} onClick={play}>Ouvir</button><button onClick={stop}>Parar</button><button disabled={!count} onClick={()=>{set(x=>x.slice(0,-1));M('Última inserção desfeita.')}}>Desfazer inserção</button><button disabled={!count} onClick={save}>Baixar MIDI</button><p role="status">{message}</p></section></main>
}
createRoot(document.getElementById('app')!).render(<Editor/>)
