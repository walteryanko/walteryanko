// Test-only IPC adapter. Exercises the production App, not a second UI.
// No audio is synthesized/rendered by this adapter; Rust/native suites own that proof.
import seed from './workflow-project.json';
let project=structuredClone(seed),history=[structuredClone(project)],at=0,position=2,playing=false;
const calls:{op:string;data:unknown}[]=[];let saved=structuredClone(project);
let settings={version:'1.0.0-dev.9 UI test',audio_local:true,model:'local',enabled:false,key_configured:false,analyzer_fps:12,visual_quality:'medium',reduced_motion:false};
const session=()=>({project:structuredClone({...project,version_index:at,versions:history.map((_,i)=>({name:'Test version '+i,id:String(i),at:0}))}),path:'UI fixture / project.json',comparison:'current',proposal:null,suggestions:[],warnings:[]});
const commit=()=>{history=history.slice(0,at+1);history.push(structuredClone(project));at++;};
Object.assign(window,{isTauri:true,__TAURI_INTERNALS__:{metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>1,unregisterCallback:()=>{},invoke:async(cmd:string,args:{op?:string;data?:any})=>{
 if(cmd.startsWith('plugin:event|'))return 1;
 if(cmd!=='api')throw Error('Unsupported test IPC '+cmd);
 const op=args.op!,data=args.data??{};if(!['status','job_status','ui_state'].includes(op))calls.push({op,data});
 if(op==='settings')return settings;
 if(op==='configure_settings'){settings={...settings,...data};return settings;}
 if(op==='status')return {playing,position,peak:-12,rms:-18,headroom:12,clipping:false,dsp_load:4,tracks:{},reduction:{},sample_rate:48000,device:'UI fixture · no audio',loop_enabled:project.loop_enabled};
 if(op==='job_status')return {active:false};
 if(op==='ui_state')return null;
 if(op==='session')return session();
 if(op==='save'){saved=structuredClone(project);return session();}
 if(op==='transport'){if(data.action==='seek')position=data.seconds;if(data.action==='play')playing=true;if(data.action==='pause'||data.action==='stop')playing=false;if(data.action==='loop'){project.loop_start=data.start;project.loop_end=data.end;project.loop_enabled=data.enabled;}return session();}
 if(op==='music_set_clips'){project.music.clips[data.id]=data.clips;commit();return session();}
 if(op==='music_set_track'){Object.assign(project.music.midi.find(t=>t.id===data.id)!,data);commit();return session();}
 if(op==='music_config'){Object.assign(project.music,data);commit();return session();}
 if(op==='manual'){for(const action of data.actions){project.mix.tracks[action.track_id][action.parameter]=action.value;}commit();return session();}
 if(op==='console_update'){project.mix.console=data.console;commit();return session();}
 if(op==='undo'||op==='redo'){at=Math.max(0,Math.min(history.length-1,at+(op==='undo'?-1:1)));project=structuredClone(history[at]);return session();}
 throw Error('Unsupported UI test operation '+op);
}},__workflow:{evidence:()=>({project,calls,at,position,playing,settings}),reopen:()=>{project=structuredClone(saved);return session();}}});
await import('../src/main');
