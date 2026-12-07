/** Independent implementation from documented Cubase 15 workflows. No vendor code. */
export type Preset = 'ycs' | 'cubase15' | 'custom';
export type Command = {id:string; label:string; group:string; cubase:string[]; ycs:string[]; repeat?:boolean};
const command=(id:string,label:string,group:string,cubase:string[]=[],ycs:string[]=[],repeat=false):Command=>({id,label,group,cubase,ycs,repeat});
export const commands:Command[] = [
  command('file.new','Novo projeto','Projeto',['Ctrl+KeyN'],['Ctrl+KeyN']),
  command('file.open','Abrir projeto','Projeto',['Ctrl+KeyO'],['Ctrl+KeyO']),
  command('file.importAudio','Importar áudio','Projeto'),
  command('file.save','Salvar projeto','Projeto',['Ctrl+KeyS'],['Ctrl+KeyS']),
  command('edit.undo','Desfazer','Edição',['Ctrl+KeyZ'],['Ctrl+KeyZ']),
  command('edit.redo','Refazer','Edição',['Ctrl+Shift+KeyZ'],['Ctrl+Shift+KeyZ']),
  command('edit.copy','Copiar seleção','Edição',['Ctrl+KeyC']),
  command('edit.cut','Recortar seleção','Edição',['Ctrl+KeyX']),
  command('edit.paste','Colar no cursor','Edição',['Ctrl+KeyV']),
  command('edit.pasteOrigin','Colar na posição original','Edição',['Alt+KeyV']),
  command('edit.moveToCursor','Mover seleção para o cursor','Edição',['Ctrl+KeyL']),
  command('edit.muteEvents','Silenciar/reativar eventos','Edição',['Alt+KeyM']),
  command('edit.duplicate','Duplicar seleção','Edição',['Ctrl+KeyD']),
  command('edit.delete','Excluir seleção','Edição',['Delete','Backspace'],['Delete']),
  command('edit.selectAll','Selecionar tudo','Edição',['Ctrl+KeyA'],['Ctrl+KeyA']),
  command('edit.selectNone','Limpar seleção','Edição',['Ctrl+Shift+KeyA']),
  command('edit.open','Abrir editor','Edição',['Ctrl+KeyE']),
  command('edit.split','Dividir no cursor','Edição',['Alt+KeyX']),
  command('edit.quantize','Quantizar seleção','Edição',['KeyQ']),
  command('edit.snap','Ativar/desativar Snap','Edição',['KeyJ']),
  command('edit.cancel','Cancelar gesto','Edição',['Escape'],['Escape']),
  command('track.mute','Mute da pista selecionada','Pista',['KeyM']),
  command('track.solo','Solo da pista selecionada','Pista',['KeyS']),
  command('track.find','Buscar pista','Pista',['Ctrl+KeyF']),
  command('transport.toggle','Reproduzir / pausar','Transporte',['Space'],['Space']),
  command('transport.play','Reproduzir','Transporte',['Enter','NumpadEnter']),
  command('transport.stop','Parar','Transporte',['Numpad0']),
  command('transport.start','Ir ao início','Transporte',['NumpadDecimal']),
  command('transport.cycle','Ativar/desativar ciclo','Transporte',['NumpadDivide']),
  command('transport.left','Ir ao localizador esquerdo','Transporte',['Numpad1']),
  command('transport.right','Ir ao localizador direito','Transporte',['Numpad2']),
  command('transport.locators','Localizadores na seleção','Transporte',['KeyP']),
  command('transport.record','Iniciar/finalizar take','Transporte',['NumpadMultiply']),
  command('transport.selection','Ir ao início da seleção','Transporte',['KeyL']),
  command('transport.nextEvent','Ir ao próximo evento','Transporte',['KeyN']),
  command('transport.previousEvent','Ir ao evento anterior','Transporte',['KeyB']),
  command('transport.forward','Avançar um segundo','Transporte',['NumpadAdd'],[],true),
  command('transport.rewind','Recuar um segundo','Transporte',['NumpadSubtract'],[],true),
  command('view.mixer','Mostrar/ocultar mixer','Janelas',['F3'],['F3']),
  command('view.engineer','Mostrar/ocultar agente','Janelas',[],['F4']),
  command('view.plan','Mostrar/ocultar plano','Janelas',[],['F6']),
  command('view.transport','Mostrar/ocultar transporte','Janelas',['F2','Ctrl+Alt+KeyT']),
  command('view.left','Mostrar/ocultar zona esquerda','Janelas',['Ctrl+Alt+KeyL','Alt+KeyI']),
  command('view.right','Mostrar/ocultar zona direita','Janelas',['Ctrl+Alt+KeyR']),
  command('view.lower','Mostrar/ocultar zona inferior','Janelas',['Ctrl+Alt+KeyE','Ctrl+Alt+KeyB']),
  command('view.nextTab','Próxima aba inferior','Janelas',['Ctrl+Alt+ArrowRight']),
  command('view.previousTab','Aba inferior anterior','Janelas',['Ctrl+Alt+ArrowLeft']),
  command('view.info','Mostrar/ocultar linha de informação','Editor',['Ctrl+KeyI']),
  command('view.follow','Seguir cursor','Editor',['KeyF']),
  command('zoom.in','Aproximar','Editor',['KeyH'],[],true),
  command('zoom.out','Afastar','Editor',['KeyG'],[],true),
  command('zoom.full','Mostrar projeto inteiro','Editor',['Shift+KeyF']),
  command('zoom.selection','Zoom na seleção','Editor',['Alt+KeyS','Shift+KeyE']),
  command('nudge.left','Mover uma divisão à esquerda','Editor',['Ctrl+ArrowLeft'],[],true),
  command('nudge.right','Mover uma divisão à direita','Editor',['Ctrl+ArrowRight'],[],true),
  ...(['select','range','split','glue','erase','zoom','mute','draw','play','drum'] as const).map((tool,i)=>command('tool.'+tool,
    ['Selecionar','Selecionar região','Cortar','Unir','Apagar','Zoom','Silenciar evento','Desenhar','Reproduzir','Baqueta'][i],'Ferramentas',['Digit'+((i+1)%10)])),
  command('tool.previous','Ferramenta anterior','Ferramentas',['F9']),
  command('tool.next','Próxima ferramenta','Ferramentas',['F10']),
];
export type Preferences = {version:1; preset:Preset; bindings:Record<string,string[]>};
export const defaults=():Preferences=>({version:1,preset:'cubase15',bindings:{}});
const known = new Set(commands.map(c=>c.id));
const keyPattern=/^(?:(?:Ctrl|Alt|Shift|Meta)\+)*(?:Key[A-Z]|Digit[0-9]|Numpad(?:[0-9]|Enter|Decimal|Divide|Multiply|Add|Subtract)|F(?:[1-9]|1[0-2])|Space|Enter|Escape|Delete|Backspace|Arrow(?:Left|Right|Up|Down)|Home|End|PageUp|PageDown|key:.{1,20})$/u;
export function parsePreferences(text:string):Preferences {
  if(text.length>64000)throw new Error('Preset grande demais.');
  const p=JSON.parse(text);
  if(p?.version!==1||!['ycs','cubase15','custom'].includes(p.preset)||!p.bindings||Array.isArray(p.bindings))throw new Error('Preset YCS inválido.');
  const bindings:Record<string,string[]>={};
  for(const [id,value] of Object.entries(p.bindings)) {
    if(!known.has(id)||!Array.isArray(value)||value.length>4||value.some(k=>typeof k!=='string'||!keyPattern.test(k)))throw new Error('Comando ou tecla inválida: '+id);
    bindings[id]=[...new Set(value)] as string[];
  }
  return {version:1,preset:p.preset,bindings};
}
export function bindingsFor(c:Command,p:Preferences):string[] {
  return p.preset==='custom'&&Object.hasOwn(p.bindings,c.id)?p.bindings[c.id]:p.preset==='ycs'?c.ycs:c.cubase;
}
export interface KeyInput {key:string;code:string;ctrlKey:boolean;altKey:boolean;shiftKey:boolean;metaKey:boolean;repeat?:boolean;isComposing?:boolean;getModifierState?:(key:string)=>boolean}
export function keyChord(e:KeyInput,logical=false):string {
  const mods=[e.ctrlKey?'Ctrl':'',e.altKey?'Alt':'',e.shiftKey?'Shift':'',e.metaKey?'Meta':''].filter(Boolean);
  return [...mods,logical?'key:'+e.key.toLowerCase():e.code].join('+');
}
export function matchCommands(e:KeyInput,p:Preferences):Command[] {
  if(e.isComposing||e.key==='Dead'||e.getModifierState?.('AltGraph'))return [];
  const physical=keyChord(e),logical=keyChord(e,true);
  return commands.filter(c=>(!e.repeat||c.repeat)&&bindingsFor(c,p).some(k=>k===physical||k===logical));
}
export function conflicts(p:Preferences):Record<string,string[]> {
  const keys:Record<string,string[]>={};
  for(const c of commands)for(const k of bindingsFor(c,p))(keys[k]??=[]).push(c.id);
  return Object.fromEntries(Object.entries(keys).filter(([,ids])=>ids.length>1));
}
export function customize(p:Preferences,id:string,key:string):Preferences {
  const bindings=Object.fromEntries(commands.map(c=>[c.id,[...bindingsFor(c,p)]]));
  bindings[id]=key?[key]:[];
  const next=parsePreferences(JSON.stringify({version:1,preset:'custom',bindings}));
  if(Object.keys(conflicts(next)).length)throw new Error('Tecla já atribuída. Remova a atribuição conflitante antes.');
  return next;
}
export function formatKey(key:string){return key.replace(/Key|Digit/g,'').replace('Numpad','Num ').replace('key:','').replace('Space','Espaço');}
export function editableTarget(target:EventTarget|null):boolean {
  return typeof Element!=='undefined'&&target instanceof Element&&!!target.closest('input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"],[role="dialog"],dialog[open]');
}
