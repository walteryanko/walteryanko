import {commands,parsePreferences,conflicts,type Preferences} from './command-registry';
/** Schema adapter inferred from the user's KeyCommandsPreset XML, not vendor code. */
const map:Record<string,string>={
 'File/New':'file.new','File/Open':'file.open','File/Save':'file.save','File/Import Audio File':'file.importAudio',
 'Edit/Undo':'edit.undo','Edit/Redo':'edit.redo','Edit/Copy':'edit.copy','Edit/Cut':'edit.cut','Edit/Paste':'edit.paste','Edit/Paste at Origin':'edit.pasteOrigin','Edit/Delete':'edit.delete','Edit/Duplicate':'edit.duplicate','Edit/Select All':'edit.selectAll','Edit/Select None':'edit.selectNone','Edit/Open':'edit.open','Edit/Split at Cursor':'edit.split','Edit/Move to Cursor':'edit.moveToCursor','Edit/Snap On/Off':'edit.snap','Edit/Mute/Unmute Objects':'edit.muteEvents','Edit/Mute':'track.mute','Edit/Solo':'track.solo','Edit/Find Track/Channel':'track.find',
 'Transport/StartStop':'transport.toggle','Transport/Start':'transport.play','Transport/Stop':'transport.stop','Transport/Return to Zero':'transport.start','Transport/Cycle':'transport.cycle','Transport/Record':'transport.record','Transport/Locate Selection':'transport.selection','Transport/Locators to Selection':'transport.locators','Transport/Locate Next Event':'transport.nextEvent','Transport/Locate Previous Event':'transport.previousEvent','Transport/Panel':'view.transport',
 'Devices/Mixer':'view.mixer','Zoom/Zoom In':'zoom.in','Zoom/Zoom Out':'zoom.out','Zoom/Zoom Full':'zoom.full','Zoom/Zoom to Selection':'zoom.selection','Zoom/Zoom to Event':'zoom.selection','Nudge/Left':'nudge.left','Nudge/Right':'nudge.right',
 'Tool/Select Tool':'tool.select','Tool/Range Tool':'tool.range','Tool/Split Tool':'tool.split','Tool/Glue Tool':'tool.glue','Tool/Delete Tool':'tool.erase','Tool/Zoom Tool':'tool.zoom','Tool/Mute Tool':'tool.mute','Tool/Draw Tool':'tool.draw','Tool/Play Tool':'tool.play','Tool/Drumstick Tool':'tool.drum','Tool/Next Tool':'tool.next','Tool/Previous Tool':'tool.previous',
};
export function cubaseChord(value:string):string|null {
 const mods=new Set<string>();let key=value.trim();
 for(let i=0;i<4;i++){const match=/^(Ctrl|Alt|Shift|Meta)\+/.exec(key);if(!match)break;mods.add(match[1]);key=key.slice(match[0].length);}
 const named:Record<string,string>={'Del':'Delete','Return':'Enter','Enter':'NumpadEnter','Space':'Space','Esc':'Escape','Escape':'Escape','Backspace':'Backspace','Left Arrow':'ArrowLeft','Right Arrow':'ArrowRight','Up Arrow':'ArrowUp','Down Arrow':'ArrowDown','Home':'Home','End':'End','Page Up':'PageUp','Page Down':'PageDown'};
 let code=named[key];
 if(!code&&/^[A-Za-z]$/.test(key))code='Key'+key.toUpperCase();
 if(!code&&/^\d$/.test(key))code='Digit'+key;
 if(!code&&/^F([1-9]|1[0-2])$/.test(key))code=key;
 const pad=/^Pad\s*([0-9.+*/-])$/.exec(key);if(pad)code='Numpad'+({'*':'Multiply','+':'Add','-':'Subtract','/':'Divide','.':'Decimal'}[pad[1]]??pad[1]);
 if(!code&&key.length===1&&!/[<>\s]/.test(key))code='key:'+key.toLocaleLowerCase();
 return code?[...['Ctrl','Alt','Shift','Meta'].filter(m=>mods.has(m)),code].join('+'):null;
}
export function importCubaseKeys(text:string):{preferences:Preferences;bound:number;unsupported:number;unreadable:number} {
 if(text.length>512000||/<!DOCTYPE|<!ENTITY/i.test(text))throw Error('XML excede o limite ou contém declarações externas.');
 const xml=new DOMParser().parseFromString(text,'application/xml');
 if(xml.querySelector('parsererror')||xml.documentElement.nodeName!=='KeyCommandsPreset')throw Error('Esperado um preset KeyCommandsPreset válido.');
 const bindings:Record<string,string[]>=Object.fromEntries(commands.map(c=>[c.id,[]]));let unsupported=0,unreadable=0;
 const value=(element:Element,name:string)=>Array.from(element.children).find(c=>c.tagName==='string'&&c.getAttribute('name')===name)?.getAttribute('value')??'';
 const categories=xml.querySelector('list[name="Categories"]');if(!categories)throw Error('Categorias de comandos ausentes.');
 for(const category of Array.from(categories.children)){
  const group=value(category,'Name'),items=Array.from(category.children).find(c=>c.tagName==='list'&&c.getAttribute('name')==='Commands');
  for(const item of Array.from(items?.children??[])){
   const raw=[...Array.from(item.children).filter(c=>c.tagName==='string'&&c.getAttribute('name')==='Key').map(c=>c.getAttribute('value')??''),...Array.from(item.querySelectorAll(':scope > list[name="Key"] > item')).map(c=>c.getAttribute('value')??'')];
   if(!raw.length)continue;const id=map[group+'/'+value(item,'Name')];if(!id){unsupported++;continue;}
   for(const key of raw){const parsed=cubaseChord(key);if(parsed){if(!bindings[id].includes(parsed))bindings[id].push(parsed);}else unreadable++;}
  }
 }
 if(!Object.values(bindings).some(keys=>keys.length))throw Error('Nenhum comando compatível com tecla reconhecida.');
 if(!Object.values(bindings).some(keys=>keys.includes('Escape')))bindings['edit.cancel']=['Escape'];
 const preferences=parsePreferences(JSON.stringify({version:1,preset:'custom',bindings}));
 const collision=Object.keys(conflicts(preferences));if(collision.length)throw Error('Conflitos no XML: '+collision.join(', ')+'. Ajuste o preset antes de importar.');
 return {preferences,bound:Object.values(bindings).filter(keys=>keys.length).length,unsupported,unreadable};
}
