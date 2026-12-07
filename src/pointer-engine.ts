import type {MidiNote,AudioClip} from './music-tools';
export type NoteOperation='move'|'resize-end'|'resize-start'|'draw'|'replace';
export type NoteTransaction={before:MidiNote[];base:MidiNote[];ids:string[];operation:NoteOperation;beat:number;pitch:number;working:MidiNote[];changed:boolean};
const clone=(notes:MidiNote[])=>notes.map(n=>({...n}));
export function startNotes(notes:MidiNote[],ids:string[],operation:NoteOperation,beat:number,pitch:number,duplicate=false,newId=()=>crypto.randomUUID()):NoteTransaction {
  const before=clone(notes);let base=clone(notes),selected=[...ids];
  if(duplicate){const copies=notes.filter(n=>ids.includes(n.id)).map(n=>({...n,id:newId()}));base.push(...copies);selected=copies.map(n=>n.id);}
  return {before,base,ids:selected,operation,beat,pitch,working:base,changed:false};
}
export function updateNotes(t:NoteTransaction,beat:number,pitch:number,grid:number):MidiNote[] {
  if(t.operation==='replace')return t.working;
  const selected=t.base.filter(n=>t.ids.includes(n.id));if(!selected.length)return t.working;
  let dx=beat-t.beat;dx=grid>0?Math.round(dx/grid)*grid:dx;
  let dy=Math.round(pitch-t.pitch);
  if(t.operation==='move'){
    dx=Math.max(-Math.min(...selected.map(n=>n.beat)),Math.min(4096-Math.max(...selected.map(n=>n.beat)),dx));
    dy=Math.max(-Math.min(...selected.map(n=>n.pitch)),Math.min(127-Math.max(...selected.map(n=>n.pitch)),dy));
  } else if(t.operation==='resize-end') {
    dx=Math.max(1/64-Math.min(...selected.map(n=>n.length)),Math.min(256-Math.max(...selected.map(n=>n.length)),dx));
  } else if(t.operation==='resize-start') {
    dx=Math.max(-Math.min(...selected.map(n=>n.beat)),Math.max(Math.max(...selected.map(n=>n.length))-256,Math.min(Math.min(...selected.map(n=>n.length))-1/64,dx)));
  }
  t.working=t.base.map(n=>!t.ids.includes(n.id)?n:t.operation==='move'?{...n,beat:n.beat+dx,pitch:n.pitch+dy}:t.operation==='resize-start'?{...n,beat:n.beat+dx,length:n.length-dx}:t.operation==='draw'?{...n,length:Math.min(256,Math.max(grid||1/64,grid>0?(Math.floor((beat-n.beat)/grid)+1)*grid:beat-n.beat+1/64))}:{...n,length:n.length+dx});
  t.changed=t.operation==='draw'||dx!==0||dy!==0;
  return t.working;
}
export function endNotes(t:NoteTransaction,cancel=false):{notes:MidiNote[];commit:boolean} {
  const commit=!cancel&&t.changed&&JSON.stringify(t.before)!==JSON.stringify(t.working);
  return {notes:clone(commit?t.working:t.before),commit};
}
export function splitNotes(notes:MidiNote[],ids:string[],beat:number,newId=()=>crypto.randomUUID()):MidiNote[] {
  return notes.flatMap(n=>ids.includes(n.id)&&beat>n.beat&&beat<n.beat+n.length?[{...n,length:beat-n.beat},{...n,id:newId(),beat,length:n.beat+n.length-beat}]:[{...n}]);
}
export function glueNotes(notes:MidiNote[],ids:string[]):MidiNote[] {
  const chosen=notes.filter(n=>ids.includes(n.id)).sort((a,b)=>a.pitch-b.pitch||a.beat-b.beat),merged:MidiNote[]=[];
  for(const n of chosen){const last=merged.at(-1);if(last&&last.pitch===n.pitch&&n.beat<=last.beat+last.length+1e-7&&Math.max(last.beat+last.length,n.beat+n.length)-last.beat<=256)last.length=Math.max(last.beat+last.length,n.beat+n.length)-last.beat;else merged.push({...n});}
  return [...notes.filter(n=>!ids.includes(n.id)),...merged];
}
export type ClipOperation='move'|'resize-start'|'resize-end'|'slip'|'fade-in'|'fade-out';
export function editClip(c:AudioClip,op:ClipOperation,delta:number,sourceDuration:number):AudioClip {
  const n={...c};
  if(op==='move')n.start=Math.max(0,Math.min(1800-c.length,c.start+delta));
  if(op==='slip')n.offset=Math.max(0,Math.min(sourceDuration-c.length,c.offset+delta));
  if(op==='resize-end')n.length=Math.max(.01,Math.min(sourceDuration-c.offset,1800-c.start,c.length+delta));
  if(op==='resize-start'){const d=Math.max(-c.start,-c.offset,Math.min(c.length-.01,delta));n.start+=d;n.offset+=d;n.length-=d;}
  if(op==='fade-in')n.fade_in=Math.max(0,Math.min(c.length,c.fade_in+delta));
  if(op==='fade-out')n.fade_out=Math.max(0,Math.min(c.length,c.fade_out-delta));
  n.fade_in=Math.min(n.fade_in,n.length);n.fade_out=Math.min(n.fade_out,n.length);return n;
}
