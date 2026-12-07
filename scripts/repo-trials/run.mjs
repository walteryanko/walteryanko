import {readFile,writeFile,mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {build} from 'esbuild';
import {createServer} from 'vite';
import {browserForTest} from './measure-ui.mjs';

const directory = resolve(process.argv[2] || 'qa-output/native-trials');
const song = join(directory,'YCS Synthetic Song.ycsmusic','exports');
const evidence=JSON.parse(await readFile(join(directory,'MUSICAL-EVIDENCE.json'),'utf8'));
const scratch=await mkdtemp(join(tmpdir(),'ycs-trials-'));
const script=join(scratch,'trials.js');
await build({entryPoints:['scripts/repo-trials/browser-trials.tsx'],outfile:script,bundle:true,platform:'browser',format:'iife',jsx:'automatic',define:{'process.env.NODE_ENV':'"production"'},logLevel:'error'});
const server=await createServer({logLevel:'error',server:{host:'127.0.0.1',port:1436,strictPort:true}});
await server.listen();
const browser=await browserForTest();
try {
  const page=await browser.newPage({locale:'pt-BR',viewport:{width:1366,height:768}});
  page.on('pageerror', error => console.error('Browser error:', error.message));
  await page.goto('http://127.0.0.1:1436/scripts/workflow-app.html');
  await page.getByLabel('Janela de projeto',{exact:true}).waitFor();
  await page.addScriptTag({path:script});
  // Use the opening second of the real native PCM24 render; retain a well-formed WAV header.
  const wav=await readFile(join(song,'master.wav'));
  const data=wav.indexOf(Buffer.from('data'));
  if(data<0) throw Error('WAV data chunk missing');
  const prefix=Buffer.from(wav.subarray(0,data+8+48000*6));
  prefix.writeUInt32LE(prefix.length-8,4);prefix.writeUInt32LE(prefix.length-data-8,data+4);
  const result=await page.evaluate(args=>window.runRepoTrials(args), {audio:prefix.toString('base64'),midi:(await readFile(join(song,'song.mid'))).toString('base64'),expectedNotes:evidence.notes});
  const output=process.argv[3] || 'qa-output/repo-trials.json';
  await writeFile(output,JSON.stringify(result,null,2)+'\n');
  for(const [repo,r] of Object.entries(result)) console.log(repo,r.ok?'executed':'failed: '+r.error);
} finally {await browser.close();await server.close();await rm(scratch,{recursive:true,force:true});}
