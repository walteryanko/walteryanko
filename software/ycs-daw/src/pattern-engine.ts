import type {MidiNote} from './music-tools';
export type Step={active:boolean;velocity:number;probability:number;ratchets:number};
export function renderPattern(rows:Step[][],pitches:number[],seed:number,swing:number,start:number):MidiNote[]{
  if(!Number.isFinite(start)||start<0||!Number.isFinite(swing)||swing<0||swing>.75||rows.length!==pitches.length||rows.length>16)throw new Error('Padrão inválido');
  let state=seed>>>0;const random=()=>{state=(Math.imul(state,1664525)+1013904223)>>>0;return state/4294967296;};const notes:MidiNote[]=[];
  rows.forEach((row,r)=>{if(row.length>64||!Number.isInteger(pitches[r])||pitches[r]<0||pitches[r]>127)throw new Error('Linha inválida');row.forEach((step,i)=>{
    if(!Number.isFinite(step.velocity)||step.velocity<1||step.velocity>127||!Number.isInteger(step.ratchets)||step.ratchets<1||step.ratchets>8||step.probability<0||step.probability>1||!Number.isFinite(step.probability))throw new Error('Passo inválido');
    if(!step.active||random()>=step.probability)return;
    for(let j=0;j<step.ratchets;j++){const beat=start+i*.25+(i%2?swing*.25:0)+j*.25/step.ratchets;notes.push({id:`pattern-${seed}-${r}-${i}-${j}`,beat,length:.22/step.ratchets,pitch:pitches[r],velocity:Math.round(step.velocity)});}
  });});return notes;
}
export function chordNotes(root:number,intervals:number[],inversion:number,beat:number,length:number):MidiNote[]{
  if(!Number.isInteger(inversion)||inversion<0||inversion>=intervals.length||!Number.isInteger(root)||!intervals.length||intervals.length>8||length<=0||length>256||beat<0||!Number.isFinite(beat)||!Number.isFinite(length))throw new Error('Acorde inválido');
  let pitches=intervals.map(i=>root+i).sort((a,b)=>a-b);for(let i=0;i<inversion;i++)pitches=[...pitches.slice(1),pitches[0]+12];
  if(pitches.some(p=>!Number.isInteger(p)||p<0||p>127))throw new Error('Acorde fora do MIDI');
  return pitches.map((pitch,i)=>({id:`chord-${beat}-${pitch}-${i}`,beat,length,pitch,velocity:85}));
}
