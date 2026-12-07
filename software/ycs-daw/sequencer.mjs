import {renderPattern} from './src/pattern-engine.ts';
import {writeFileSync} from 'node:fs';
const rows = process.argv.slice(3);
if (!process.argv[2] || !rows.length || rows.length > 4 || rows.some(s => !/^[x.]{1,64}$/.test(s))) {
  console.error('Uso: node sequencer.mjs saida.mid x...x... ..x...x. (até quatro linhas de x e .)'); process.exit(2);
}
const notes=renderPattern(rows.map(line=>Array.from(line,c=>({active:c==='x',velocity:90,probability:1,ratchets:1}))),[36,38,42,46].slice(0,rows.length),42,0,0);
const events=notes.flatMap(n=>[[Math.round(n.beat*480),0x99,n.pitch,n.velocity],[Math.round((n.beat+n.length)*480),0x89,n.pitch,0]]).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
function delta(n){const b=[n&127];while((n>>>=7)>0)b.unshift((n&127)|128);return b;}
let last=0;const data=[0,255,81,3,7,161,32];
for(const [tick,op,p,v] of events){data.push(...delta(tick-last),op,p,v);last=tick;}
data.push(0,255,47,0);const size=Buffer.alloc(4);size.writeUInt32BE(data.length);
writeFileSync(process.argv[2],Buffer.concat([Buffer.from('4d546864000000060000000101e04d54726b','hex'),size,Buffer.from(data)]),{flag:'wx'});
