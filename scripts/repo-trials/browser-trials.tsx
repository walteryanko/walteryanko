// Opt-in research bundle. The release entry point never imports this module.
import Fuse from 'fuse.js';
import fuzzysort from 'fuzzysort';
import {computePosition,flip,shift,offset} from '@floating-ui/dom';
import RBush from 'rbush';
import uPlot from 'uplot';
import WaveSurfer from 'wavesurfer.js';
import {Midi} from '@tonejs/midi';
import Meyda from 'meyda';
import {PitchDetector} from 'pitchy';
import hotkeys from 'hotkeys-js';
import * as Radix from '@radix-ui/react-tooltip';
import React from 'react';
import {createRoot} from 'react-dom/client';
import {MousePointer2} from 'lucide-react';
import axe from 'axe-core';
import {indexTracks,matchingTracks} from '../../src/studio-search';
import {chordsAt} from '../../src/midi-chord';
import {eventWaveform} from '../../src/arrangement-edit';

const pause = (ms:number) => new Promise(resolve=>setTimeout(resolve,ms));
const bytes=(b64:string)=>Uint8Array.from(atob(b64),char=>char.charCodeAt(0));
const check=(ok:unknown,message:string)=>{if(!ok)throw Error(message);};
const median=(values:number[])=>values.sort((a,b)=>a-b)[Math.floor(values.length/2)];
async function trials({audio,midi,expectedNotes}:{audio:string;midi:string;expectedNotes:number}) {
  const project=(window as any).__workflow.evidence().project;
  const host=document.querySelector<HTMLElement>('.daw-project')!;
  const mount=document.createElement('div');
  Object.assign(mount.style,{position:'fixed',top:'40px',right:'12px',width:'250px',height:'115px',zIndex:'10',background:'#101f27'});
  host.append(mount);
  const results: Record<string,unknown> = {};
  const run=async(name:string,fn:()=>unknown)=>{mount.replaceChildren();try{results[name]={ok:true,...await fn() as object};}catch(e){results[name]={ok:false,error:String(e)};}};
  const samples=async()=>{
    const context=new OfflineAudioContext(2,1,48000);
    const decoded=await context.decodeAudioData(bytes(audio).buffer);
    return decoded.getChannelData(0);
  };
  const pcm=await samples();
  const names=[...project.tracks.map((t:any)=>t.name),'Violão aço','Voz principal','Guitarra base','Sintetizador','Percussão','Backing vocal','Bumbo eletrônico','Órgão'];
  const queries=[['batera','Bateria'],['baterria','Bateria'],['baio','Baixo'],['tecldo','Teclado'],['violao','Violão aço'],['percusao','Percussão'],['orgao','Órgão'],['sintetisador','Sintetizador'],['guitara','Guitarra base'],['vozz principal','Voz principal'],['backing','Backing vocal'],['bumbo','Bumbo eletrônico']];
  const irrelevant=['zxqvv','777777','pqrstuv','zzzzzz'];
  const baseline=(query:string)=>names.filter(n=>n.toLowerCase().includes(query.toLowerCase()));
  function retrieval(search:(q:string)=>string[]) {
    const hits=queries.filter(([q,t])=>search(q)[0]===t).length;
    const empty=irrelevant.filter(q=>!search(q).length).length;
    const times=[];
    for(let repeat=0;repeat<11;repeat++){const t=performance.now();for(let i=0;i<15;i++)for(const [q] of queries)search(q);times.push((performance.now()-t)/(15*queries.length));}
    return {first_hits:hits,total:queries.length,negative_correct:empty,negatives:irrelevant.length,median_ms_per_query:median(times)};
  }
  await run('krisk/Fuse',()=>{const index=new Fuse(names,{threshold:.32,ignoreLocation:true,ignoreDiacritics:true});const score=retrieval(q=>index.search(q).map(r=>r.item));const tracks=names.map((name,id)=>({id:String(id),name}));const appIndex=indexTracks(tracks);return {...score,ui_order:retrieval(q=>matchingTracks(tracks,q,appIndex).map(t=>t.name)),baseline:retrieval(baseline)};});
  await run('farzher/fuzzysort',()=>retrieval(q=>fuzzysort.go(q,names).map(x=>x.target)));
  await run('lucide-icons/lucide',async()=>{const root=createRoot(mount);try{root.render(<button aria-label="Selecionar"><MousePointer2 aria-hidden="true"/></button>);await pause(40);check(mount.querySelector('button svg'),'missing SVG');return {svg:true,text:mount.innerText,app_icon_controls:host.querySelectorAll('button.studio-tool').length};}finally{root.unmount();}});
  await run('floating-ui/floating-ui',async()=>{const ref=document.createElement('button'),tip=document.createElement('span');ref.style.cssText='position:fixed;right:0;bottom:0';tip.textContent='Dividir no cursor';tip.style.cssText='position:fixed;background:black';mount.append(ref,tip);const pos=await computePosition(ref,tip,{strategy:'fixed',placement:'bottom',middleware:[offset(4),flip(),shift({padding:5})]});const r=tip.getBoundingClientRect();check(pos.x>=0&&pos.y>=0&&pos.x+r.width<=innerWidth&&pos.y+r.height<=innerHeight,'clipped');return {flipped:pos.placement,width:r.width,within_viewport:true};});
  await run('radix-ui/primitives',async()=>{
    const root=createRoot(mount);
    try{root.render(<Radix.Provider delayDuration={0}><Radix.Root><Radix.Trigger>Teste Radix</Radix.Trigger><Radix.Portal><Radix.Content>Ajustar o ganho</Radix.Content></Radix.Portal></Radix.Root></Radix.Provider>);
      await pause(60);mount.querySelector('button')!.focus();await pause(110);const opened=[...document.querySelectorAll('[role=tooltip]')].some(n=>n.textContent==='Ajustar o ganho');document.activeElement?.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await pause(30);
      check(opened,'focus did not open');return {focus_opened:opened,escape_closed:![...document.querySelectorAll('[role=tooltip]')].some(n=>n.textContent==='Ajustar o ganho')};}finally{root.unmount();}
  });
  await run('tonaljs/tonal',()=>{
    const cases:[number[],string[]][]=[[[60,64,67],['CM','Cmaj','C']],[[57,60,64],['Am']],[[55,59,62,65],['G7']],[[52,55,60],['CM/E','C/E','Cmaj/E']],[[60,72],[]],[[60,64],[]]];
    const outputs=cases.map(([pitches,accepted])=>{const notes=pitches.map((pitch,i)=>({id:String(i),beat:0,length:1,pitch,velocity:100}));const symbols=chordsAt(notes,0);return {pitches,symbols,pass:accepted.length?accepted.includes(symbols[0]):!symbols.length,after_end:chordsAt(notes,1).length};});
    check(outputs.every(o=>o.pass&&!o.after_end),JSON.stringify(outputs));return {cases:outputs};
  });
  await run('Tonejs/Midi',()=>{const original=new Midi(bytes(midi));const again=new Midi(original.toArray());const events=(m:Midi)=>m.tracks.flatMap(t=>t.notes.map(n=>[n.midi,n.ticks,n.durationTicks,Math.round(n.velocity*127)]));const data=events(original);check(data.length===expectedNotes&&JSON.stringify(events(again))===JSON.stringify(data),'notes changed');return {notes:data.length,tracks:original.tracks.length,round_trip:true,first_tempo:original.header.tempos[0]?.bpm};});
  await run('mourner/rbush',()=>{
    const seed=project.music.midi[0].notes;
    const records=Array.from({length:2048},(_,i)=>({minX:i*.25,maxX:i*.25+seed[i%seed.length].length,minY:seed[i%seed.length].pitch,maxY:seed[i%seed.length].pitch,id:i}));
    const point=records[1000];const query={minX:point.minX,maxX:point.minX,minY:point.minY,maxY:point.minY};
    const plain=()=>records.filter(r=>r.minX<=query.maxX&&r.maxX>=query.minX&&r.minY===query.minY);
    const linear=[],rebuilt=[],indexed=[];let tree=new RBush();
    for(let i=0;i<41;i++){let t=performance.now();for(let j=0;j<20;j++)plain();linear.push((performance.now()-t)/20);t=performance.now();tree=new RBush().load(records.slice());tree.search(query);rebuilt.push(performance.now()-t);t=performance.now();for(let j=0;j<20;j++)tree.search(query);indexed.push((performance.now()-t)/20);}
    check(JSON.stringify(tree.search(query).map(x=>x.id).sort())===JSON.stringify(plain().map(x=>x.id).sort()),'hit test mismatch');return {notes:records.length,one_edit_linear_ms:median(linear),rebuild_and_hit_ms:median(rebuilt),warm_hit_ms:median(indexed)};
  });
  const track=project.tracks[0],bins=track.waveform;
  await run('leeoniya/uPlot',()=>{const data=[bins.map((_:unknown,i:number)=>i),bins.map((x:number[])=>x[0]),bins.map((x:number[])=>x[1])];const chart=new uPlot({width:220,height:90,legend:{show:false},axes:[{show:false},{show:false}],series:[{},{stroke:'cyan'},{stroke:'white'}]},data,mount);try{check(chart.data[0].length===bins.length&&!!mount.querySelector('canvas'),'no chart');return {source_bins:bins.length,canvases:mount.querySelectorAll('canvas').length,existing_svg_chars:eventWaveform(bins,track.duration,0,track.duration).length};}finally{chart.destroy();}});
  await run('katspaugh/wavesurfer.js',async()=>{const ws=WaveSurfer.create({container:mount,height:65,interact:false,normalize:false});try{await ws.load('',[Float32Array.from(bins.flat())],track.duration);check(ws.getDuration()===track.duration,'duration changed');return {precomputed_points:bins.length*2,duration:ws.getDuration(),shadow_canvas:!!mount.firstElementChild?.shadowRoot?.querySelector('canvas')};}finally{ws.destroy();}});
  const pure=Float32Array.from({length:2048},(_,i)=>.25*Math.sin(2*Math.PI*440*i/48000));
  await run('meyda/meyda',()=>{Meyda.bufferSize=2048;Meyda.sampleRate=48000;Meyda.windowingFunction='rect';const rms=Meyda.extract('rms',pure) as number;const onMix=Meyda.extract('rms',pcm.slice(10000,12048));check(Math.abs(rms-.25/Math.sqrt(2))<.002&&Number.isFinite(onMix),'RMS');return {rms_440:rms,rms_rendered_mix:onMix,project_already_has_rms:Number.isFinite(track.metrics.rms_dbfs)};});
  await run('ianprime0509/pitchy',()=>{const p=PitchDetector.forFloat32Array(2048);const [hz,clarity]=p.findPitch(pure,48000);const mix=p.findPitch(pcm.slice(10000,12048),48000);const silence=p.findPitch(new Float32Array(2048),48000);check(Math.abs(hz-440)<1,'monophonic A4');return {tone_hz:hz,tone_clarity:clarity,mixed_window:mix,silent_window:silence};});
  await run('jaywcjlove/hotkeys-js',()=>{let n=0;const button=document.createElement('button'),input=document.createElement('input');mount.append(button,input);const binding='alt+shift+u';hotkeys(binding,{element:mount},()=>{n++;});try{const send=(el:HTMLElement)=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'u',code:'KeyU',keyCode:85,which:85,altKey:true,shiftKey:true,bubbles:true}));button.focus();send(button);const fromButton=n;input.focus();send(input);return {from_button:fromButton,typing_ignored:n===fromButton,existing_command_binding_count:67};}finally{hotkeys.unbind(binding);}});
  mount.remove();
  await run('dequelabs/axe-core',async()=>{const audit=await axe.run({include:[['.topbar'],['.transport'],['.workspace-modes'],['.daw-project-toolbar'],['.daw-record-bar'],['.ycs-tools']]},{runOnly:{type:'rule',values:['button-name','aria-valid-attr-value','label','select-name','aria-allowed-attr']}});return {scope:'command bars',rule_count:5,violations:audit.violations.map(v=>({id:v.id,nodes:v.nodes.length})),passed:audit.passes.map(r=>r.id)};});
  return results;
}
Object.assign(window,{runRepoTrials:trials});
