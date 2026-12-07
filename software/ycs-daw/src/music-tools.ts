export interface MidiNote { id:string; beat:number; length:number; pitch:number; velocity:number }
export interface MidiTrack { id:string; name:string; instrument:string; notes:MidiNote[]; controllers:unknown[]; frozen:boolean; locked:boolean }
export interface AudioClip { id:string; start:number; offset:number; length:number; gain:number; fade_in:number; fade_out:number; muted?:boolean }
export interface MusicState { schema:number;profile:string;bpm:number;meter:string;center:number;collection:string;seed:number;midi:MidiTrack[];clips:Record<string,AudioClip[]>;dna_path:string|null;dna_sha256:string|null;generation_receipt:unknown;neural_mode:string;neural_server:string;neural_history:unknown[];metronome:boolean }
export const uid=()=>crypto.randomUUID();
export function quantize(notes:MidiNote[],snap:number){return notes.map(n=>({...n,beat:Math.max(0,Math.round(n.beat/snap)*snap),length:Math.max(snap,Math.round(n.length/snap)*snap)}));}
export function transpose(notes:MidiNote[],amount:number){return notes.map(n=>({...n,pitch:Math.max(0,Math.min(127,n.pitch+amount))}));}
export function duplicate(notes:MidiNote[]){const start=Math.min(...notes.map(n=>n.beat));const end=Math.max(...notes.map(n=>n.beat+n.length));return notes.map(n=>({...n,id:uid(),beat:n.beat+end-start}));}
export function humanize(notes:MidiNote[],seed:number){let x=seed>>>0;const random=()=>{x=(Math.imul(x,1664525)+1013904223)>>>0;return x/4294967296;};return notes.map(n=>({...n,beat:Math.max(0,n.beat+(random()-.5)*.04),velocity:Math.max(1,Math.min(127,n.velocity+Math.round((random()-.5)*12)))}));}
export function legato(notes:MidiNote[]){const sorted=[...notes].sort((a,b)=>a.beat-b.beat);return sorted.map((n,i)=>({...n,length:i+1<sorted.length?Math.max(.0625,sorted[i+1].beat-n.beat):n.length}));}
export function splitClip(clip:AudioClip,at:number){const n=at-clip.start;if(n<=0||n>=clip.length)return [clip];return [{...clip,length:n,fade_in:Math.min(clip.fade_in,n),fade_out:0},{...clip,id:uid(),start:at,offset:clip.offset+n,length:clip.length-n,fade_in:0,fade_out:Math.min(clip.fade_out,clip.length-n)}];}
export const scales:Record<string,number[]>={AEOLIAN:[0,2,3,5,7,8,10],DORIAN:[0,2,3,5,7,9,10],PHRYGIAN:[0,1,3,5,7,8,10],HARMONIC_MINOR:[0,2,3,5,7,8,11],IONIAN:[0,2,4,5,7,9,11]};
