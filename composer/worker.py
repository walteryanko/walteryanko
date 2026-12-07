"""Fixed JSON tool protocol. Reuses Score dev2 without retraining the Golden.
Only the Python standard library is required. No network or shell operations.
"""
import sys, json, hashlib
from pathlib import Path
from fractions import Fraction

sys.path.insert(0,str(Path(__file__).resolve().parent))
from pcm_score.composer import Intent, compose
from pcm_score.analysis import COLLECTIONS
from pcm_score.ir import Score, Part, Measure, Event, Pitch, q, primitive

GOLDEN='caf4c9c72bdfcbaa50fc26b19c977b07a5b4e56a7894a87eb3be3915f6c89d39'

def run(request):
    # Independent composition is an explicit user choice, even when a Golden
    # remains selected in the session. Never open it for this mode.
    path=None if request.get('independent') is True else request.get('dna_path')
    dna=None;sha=None
    if path:
        data=Path(path).read_bytes()
        if len(data)>24*1024*1024:raise ValueError('Modelo excede 24 MiB')
        sha=hashlib.sha256(data).hexdigest()
        if sha!=GOLDEN:raise ValueError('Hash diferente do Golden aprovado; carregamento recusado')
        dna=json.loads(data)
        if dna.get('schema')!='symbolic-composer-dna-v1':raise ValueError('Este modelo não é PCM Score')
    if request.get('op')=='verify':
        if dna is None:raise ValueError('Selecione o Golden aprovado')
        return {'sha256':sha,'frozen':True,'work_count':dna.get('work_count'),'name':dna.get('name')}
    opts=request.get('intent',{})
    allowed={'mode','bars','ensemble','meter','bpm','center','seed','density','complexity','fidelity','novelty','motif_coherence','harmonic_mobility','modal_freedom','contrapuntal_density','structural_development'}
    if set(opts)-allowed:raise ValueError('Parâmetros de composição não reconhecidos')
    label=request.get('collection','AEOLIAN')
    if label not in COLLECTIONS:raise ValueError('Coleção não reconhecida')
    intent=Intent(**opts,collection=COLLECTIONS[label],collection_label=label)
    source=None
    if request.get('source'):
        notes=request['source'];barlen=q(intent.meter.split('/')[0])*4/q(intent.meter.split('/')[1]);end=max(q(n['beat'])+q(n['length']) for n in notes)
        measures=[Measure(i,str(i+1),barlen*i,barlen,intent.meter) for i in range(max(1,int((end+barlen-1)//barlen)))]
        source=Score(title='Região editável da DAW',parts=[Part('P1','Melodia',measures)],events=[],tempo_map=[{'onset':'0','bpm':intent.bpm}])
        for i,n in enumerate(notes):
            at=q(n['beat']);length=q(n['length'])
            # Split on bar boundaries; retain the exact audible note sequence.
            while length>0:
                index=int(at//barlen);d=min(length,barlen*(index+1)-at)
                source.events.append(Event(f'n{i}-{at}','P1','1',index,at,d,[Pitch.from_midi(n['pitch'])],velocity=n.get('velocity',80)))
                at+=d;length-=d
    result=compose(intent,dna,source=source)
    score=result['score'];tracks=[]
    for part in score.parts:
        notes=[]
        for e in score.events:
            if e.part!=part.id:continue
            for pi,p in enumerate(e.pitches):
                notes.append({'id':f'{e.id}-{pi}','beat':float(e.onset),'length':float(e.duration),'pitch':int(p.midi),'velocity':e.velocity})
        instrument='lead' if not tracks else 'piano' if len(tracks)==1 else 'bass'
        tracks.append({'id':part.id,'name':part.name,'instrument':instrument,'notes':notes,'controllers':[],'frozen':False,'locked':False})
    if path and hashlib.sha256(Path(path).read_bytes()).hexdigest()!=sha:raise ValueError('Golden mudou durante a operação')
    return {'tracks':tracks,'receipt':{'source':'PCM Score dev2 legacy composer','dna_sha256':sha,'personal_model':bool(dna),'seed':intent.seed,'plan':primitive(result['plan']),'guard':primitive(result['guard'])}}

if __name__=='__main__':
    try:
        raw=sys.stdin.buffer.read(4*1024*1024+1)
        if len(raw)>4*1024*1024:raise ValueError('Solicitação grande demais')
        result={'ok':True,'result':run(json.loads(raw))}
    except Exception as e:result={'ok':False,'error':str(e)}
    sys.stdout.buffer.write((json.dumps(result,ensure_ascii=False,allow_nan=False)+'\n').encode('utf-8'))
