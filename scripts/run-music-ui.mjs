// Optional browser regression suite. Requires Playwright and an installed Chromium.
import {spawn} from 'node:child_process';
import {setTimeout as delay} from 'node:timers/promises';
const server=spawn(process.execPath,['node_modules/vite/bin/vite.js','--host','127.0.0.1','--port','1420','--strictPort'],{stdio:'pipe'});
let output='';server.stderr.on('data',d=>output+=d);server.stdout.on('data',d=>output+=d);
try{
 let ready=false;for(let n=0;n<80;n++){try{if((await fetch('http://127.0.0.1:1420/scripts/ux-harness.html')).ok){ready=true;break;}}catch{}if(server.exitCode!==null)throw new Error(output);await delay(100);}
 if(!ready)throw new Error('UI fixture server did not start: '+output);
 for(const script of ['scripts/verify-music-ui.mjs','scripts/verify-daw-workflow.mjs','scripts/verify-studio-tools.mjs']){
 const test=spawn(process.execPath,[script],{stdio:'inherit',env:process.env});
 const code=await new Promise((resolve,reject)=>{test.on('error',reject);test.on('exit',resolve);});if(code!==0){process.exitCode=code??1;break;}
 }

}finally{server.kill();}
