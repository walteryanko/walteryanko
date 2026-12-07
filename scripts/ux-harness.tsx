// Test harness only. This entry is excluded from the packaged frontend.
import React,{useState} from 'react';
import {createRoot} from 'react-dom/client';
import PianoRoll from '../src/PianoRoll';
import ConsolePanel,{emptyConsole} from '../src/ConsolePanel';
import MusicWorkspace from '../src/MusicWorkspace';
import type {Session,Status} from '../src/types';
import AudioArrangement from '../src/AudioArrangement';
import {CommandCenter,useCommandHost,useCommandScope} from '../src/commands-react';
import type {MidiNote,MusicState,AudioClip} from '../src/music-tools';
import type {Track} from '../src/types';
import '../src/music.css';
function Harness(){
  const [notes,setNotes]=useState<MidiNote[]>([{id:'a',beat:1,length:1,pitch:84,velocity:90}]),[ids,setIds]=useState<string[]>([]),[zoom,setZoom]=useState(50),[commits,setCommits]=useState(0),[save,setSave]=useState(0),[undo,setUndo]=useState(0),[disabled,setDisabled]=useState(false);
  useCommandHost();useCommandScope({'file.save':()=>setSave(n=>n+1),'edit.undo':()=>setUndo(n=>n+1)},()=>true,0);
  return <main style={{background:'#0b1422',color:'white',padding:20}}><h1>UI test fixture · no audio engine</h1><CommandCenter/><input aria-label='Nome do projeto'/><button onClick={()=>setDisabled(d=>!d)}>Lock</button><output id='evidence' hidden>{JSON.stringify({notes,ids,commits,save,undo,disabled})}</output><PianoRoll notes={notes} selection={ids} onSelection={setIds} onPreview={setNotes} onCommit={async ns=>{setNotes(ns);setCommits(n=>n+1);}} disabled={disabled} grid={.25} zoom={zoom} onZoom={setZoom} beats={16} center={2} collection='AEOLIAN' position={0} bpm={120} onTransport={()=>{}}/><AudioHarness/><WorkspaceHarness/><ConsoleHarness/></main>;
}
function AudioHarness(){
 const [clips,setClips]=useState<Record<string,AudioClip[]>>({a:[{id:'ca',start:1,offset:0,length:2,gain:0,fade_in:0,fade_out:0}],b:[{id:'cb',start:0,offset:0,length:2,gain:0,fade_in:0,fade_out:0}]}),[selection,select]=useState({id:'a',index:0}),[commits,setCommits]=useState(0);
 const tracks=[{id:'a',name:'Fonte A',duration:8},{id:'b',name:'Fonte B',duration:8}] as Track[];
 const music={bpm:120,midi:[],clips} as unknown as MusicState;
 return <><output hidden id='audio-evidence'>{JSON.stringify({clips,commits})}</output><AudioArrangement tracks={tracks} music={music} selectedTrack={selection.id} selectedIndex={selection.index} onSelect={(id,index)=>select({id,index})} onCommit={async(id,cs)=>{setClips(c=>({...c,[id]:cs}));setCommits(n=>n+1);}} onOpenMidi={()=>{}} disabled={false} position={4} onTransport={()=>{}}/></>;
}
function WorkspaceHarness(){
 const [calls,setCalls]=useState<unknown[]>([]);
 const tracks=[{id:'wa',name:'Origem 1',duration:8},{id:'wb',name:'Origem 2',duration:8},{id:'wm',name:'Instrumento MIDI',duration:8}] as Track[];
 const clip=(id:string,start:number)=>({id,start,offset:0,length:2,gain:0,fade_in:0,fade_out:0});
 const music={schema:1,profile:'UI fixture',bpm:120,meter:'4/4',center:0,collection:'IONIAN',seed:42,neural_mode:'Disabled',neural_server:'',midi:[{id:'wm',name:'MIDI',notes:[],controllers:[],instrument:'piano',frozen:false,locked:false}],clips:{wa:[clip('wa1',0)],wb:[clip('wb1',0),clip('wb2',3)]}} as unknown as MusicState;
 const session={project:{music,tracks,sample_rate:48000,mix:{tracks:{}}}} as unknown as Session;
 return <section aria-label='Integrated workspace fixture'><output hidden id='workspace-evidence'>{JSON.stringify(calls)}</output><MusicWorkspace session={session} status={{position:0} as Status} mode='arrange' busy={false} onCall={async(op,data)=>{setCalls(c=>[...c,{op,data}]);return session;}} onImport={()=>{}} onOpenMidi={()=>{}} focusMidi=''/></section>;
}
createRoot(document.getElementById('root')!).render(<Harness/>);

function ConsoleHarness(){
 const [session,setSession]=useState<Session>(()=>({project:{id:'ui-console',tracks:[{id:'t1',name:'Console Track 1',duration:10},{id:'t2',name:'Console Track 2',duration:10}],mix:{tracks:{},console:emptyConsole()}}} as unknown as Session));
 const [calls,setCalls]=useState<unknown[]>([]);
 return <section className="console-layout-fixture" aria-label="Console fixture"><style>{`.console-layout-fixture .mixer{height:260px;display:flex;flex-direction:column;overflow:hidden}.console-layout-fixture .mixer-strips{flex:1;min-height:0;overflow:auto}`}</style><button onClick={()=>setSession(s=>structuredClone(s))}>Atualizar sessão console</button><output id="console-evidence" hidden>{JSON.stringify(calls)}</output><div className="mixer"><ConsolePanel session={session} status={{position:2,tracks:{}} as Status} busy={false} onCall={async(op,data)=>{setCalls(c=>[...c,{op,data}]);const console=(data as {console:ReturnType<typeof emptyConsole>}).console;const next={...session,project:{...session.project,mix:{...session.project.mix,console}}};setSession(next);return next;}}/><div className="mixer-strips">Existing channel strips fixture</div></div></section>;
}
