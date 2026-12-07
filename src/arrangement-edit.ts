import type {AudioClip} from './music-tools';
/** A common delta preserves timing inside a selection at both timeline boundaries. */
export function moveEvents(clips:AudioClip[],ids:string[],delta:number){
  const chosen=clips.filter(c=>ids.includes(c.id));if(!chosen.length||!Number.isFinite(delta))return clips;
  const d=Math.max(-Math.min(...chosen.map(c=>c.start)),Math.min(1800-Math.max(...chosen.map(c=>c.start+c.length)),delta));
  return clips.map(c=>ids.includes(c.id)?{...c,start:c.start+d}:c);
}
export function duplicateEvents(clips:AudioClip[],ids:string[],newId=()=>crypto.randomUUID()){
  const chosen=clips.filter(c=>ids.includes(c.id));if(!chosen.length)return clips;
  const span=Math.max(...chosen.map(c=>c.start+c.length))-Math.min(...chosen.map(c=>c.start));
  if(Math.max(...chosen.map(c=>c.start+c.length))+span>1800)return clips;
  return [...clips,...chosen.map(c=>({...c,id:newId(),start:c.start+span}))];
}
/** Draw an overview from immutable, precomputed source bins. No PCM reads in UI. */
export function eventWaveform(bins:[number,number][],duration:number,offset:number,length:number,points=240){
  if(!bins.length||duration<=0)return '';
  const count=Math.max(2,Math.min(1200,Math.round(points))),path:string[]=[];
  for(let x=0;x<count;x++){const start=Math.max(0,Math.floor((offset+x/count*length)/duration*bins.length)),end=Math.min(bins.length,Math.max(start+1,Math.ceil((offset+(x+1)/count*length)/duration*bins.length)));let lo=0,hi=0;for(let i=start;i<end;i++){lo=Math.min(lo,bins[i][0]);hi=Math.max(hi,bins[i][1]);}path.push(`M${(x/(count-1)*1000).toFixed(2)} ${(30-hi*28).toFixed(2)}V${(30-lo*28).toFixed(2)}`);}
  return path.join('');
}
