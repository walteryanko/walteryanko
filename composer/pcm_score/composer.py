"""Plan first, then realize constrained voices. Every choice has a recorded basis."""
from __future__ import annotations
from collections import Counter
from dataclasses import dataclass, asdict
from copy import deepcopy
from fractions import Fraction
from statistics import median
import random
from .ir import Score,Part,Measure,Event,Pitch,q,digest,meter_length,melodic_lines,validate
from .analysis import COLLECTIONS,descriptor,ANALYSIS_CONFIG
from .originality import check
from .instruments import resolve_instruments, validate_instruments
from . import ENGINE_VERSION

CONTROL_MEANING = {
    'fidelity':'mixture weight of per-work learned distributions versus explicit priors',
    'novelty':'flattens empirical sampling and increases bounded interval mutation',
    'motif_coherence':'probability of reusing the current motif family',
    'harmonic_mobility':'probability of changing bass degree and number of harmonic cells',
    'modal_freedom':'bounded section-level center changes plus chromatic neighbors on weak attacks',
    'contrapuntal_density':'countervoice subdivision and imitation versus sustained notes',
    'structural_development':'section contrast, register arc and transformation probability',
}


@dataclass
class Intent:
    mode: str = 'piece'
    bars: int = 16
    ensemble: str = 'counterpoint'
    meter: str = '4/4'
    bpm: float = 96
    center: int = 2
    collection: tuple = COLLECTIONS['DORIAN']
    collection_label: str = 'DORIAN'
    seed: int = 42
    register_low: int = 60
    register_high: int = 84
    density: float = .5
    complexity: float = .4
    fidelity: float = .75
    novelty: float = .3
    motif_coherence: float = .8
    harmonic_mobility: float = .45
    modal_freedom: float = 0
    contrapuntal_density: float = .4
    structural_development: float = .65
    strict_counterpoint: bool = False
    instrument_ids: tuple = ()
    part_registers: tuple = ()

    def validate(self):
        if self.mode not in ('motif','develop','continue','piece'):raise ValueError('Modo de composição inválido')
        if self.ensemble not in ('solo','accompaniment','counterpoint','polyphony'):raise ValueError('Formação inválida')
        if not 1<=self.bars<=64:raise ValueError('Use 1 a 64 compassos')
        if not 30<=self.bpm<=240:raise ValueError('Andamento permitido: 30 a 240 BPM')
        if not 0<=self.center<=11:raise ValueError('Centro deve ser classe 0–11')
        if len(set(self.collection))<3 or any(not isinstance(x,int) or not 0<=x<=11 for x in self.collection):raise ValueError('Coleção deve conter ao menos 3 classes entre 0 e 11')
        if not 24<=self.register_low<self.register_high<=108:raise ValueError('Registro inválido')
        if self.register_high-self.register_low<7:raise ValueError('Use ao menos 7 semitons de extensão')
        if meter_length(self.meter)<=0:raise ValueError('Compasso inválido')
        for k in ['density','complexity',*CONTROL_MEANING]:
            if not 0<=getattr(self,k)<=1:raise ValueError(k+' deve estar entre 0 e 1')
        resolve_instruments(self)
        if self.mode=='continue' and self.instrument_ids:
            raise ValueError('A continuação instrumental ainda não está disponível. Use Compor peça, Gerar motivo ou Desenvolver motivo.')


def choose(weights, prior, rng, intent):
    keys=sorted(set(weights)|set(prior))
    if not keys:raise ValueError('Distribuição vazia')
    ws=sum(weights.values());ps=sum(prior.values())
    prior_prob={k:prior.get(k,0)/max(ps,1) for k in keys}
    alpha=ANALYSIS_CONFIG['smoothing_alpha']
    empirical=[]
    for k in keys:
        smoothed=(weights.get(k,0)+alpha*prior_prob[k])/(ws+alpha)
        empirical.append(smoothed**(1-.7*intent.novelty))
    total=sum(empirical)
    scores=[intent.fidelity*w/total+(1-intent.fidelity)*prior_prob[k] for k,w in zip(keys,empirical)]
    return rng.choices(keys,weights=scores,k=1)[0]


def _weights(dna,name):
    return dna.get('rules',{}).get(name,{}).get('weights',{}) if dna else {}


def _allowed(intent,low=None,high=None):
    pcs={(intent.center+s)%12 for s in intent.collection}
    return [n for n in range(low if low is not None else intent.register_low,(high if high is not None else intent.register_high)+1) if n%12 in pcs]


def _nearest(value,allowed):
    return min(allowed,key=lambda x:(abs(x-value),x))


def new_motif(intent,dna,rng,initial=None):
    n=4+round(4*intent.density+2*intent.complexity)
    allowed=_allowed(intent)
    pitch=_nearest(initial if initial is not None else intent.register_low+5,allowed)
    notes=[pitch];durations=[];decisions=[];prev='START'
    for i in range(n):
        dw=_weights(dna,'durations');prior={'1':4,'1/2':1+4*intent.density,'2':3*(1-intent.density),'1/4':2*intent.complexity}
        duration=q(choose(dw,prior,rng,intent))
        # v0.1 generation uses supported notated durations, not performance jitter.
        allowed_durations=[q('1/4'),q('1/2'),q(1),q(2)]
        duration=min(allowed_durations,key=lambda x:abs(x-duration))
        durations.append(duration)
        if i==n-1:break
        ctx=f'{prev}|'+('strong' if i%2==0 else 'weak')
        iw=(dna or {}).get('interval_contexts',{}).get(ctx) or _weights(dna,'intervals')
        prior={'-2':4,'-1':3,'0':1,'1':3,'2':4,'3':1+intent.complexity*2,'-3':2,'5':intent.complexity,'-5':intent.complexity}
        iv=int(choose(iw,prior,rng,intent))
        # Explicit recovery after large leap; does not impose classical harmony.
        if len(notes)>1 and abs(notes[-1]-notes[-2])>7:
            iv=-2 if notes[-1]>notes[-2] else 2
        mutate=rng.random()<intent.novelty*.35
        if mutate:iv+=rng.choice([-2,2])
        pitch=_nearest(pitch+max(-12,min(12,iv)),allowed);notes.append(pitch);prev=iv
        decisions.append(dict(step=i,interval_requested=iv,pitch_realized=pitch,context=ctx,
                              basis='work-balanced interval context' if iw else 'explicit stepwise prior',mutation=mutate))
    return dict(pitches=notes,durations=[str(d) for d in durations],decisions=decisions,origin='new_sample')


def transform(motif,operation,allowed,amount=2):
    out=deepcopy(motif);notes=out['pitches'];durations=[q(d) for d in out['durations']]
    if operation=='TRANSPOSITION':notes=[_nearest(p+amount,allowed) for p in notes]
    elif operation=='INVERSION':notes=[_nearest(2*notes[0]-p,allowed) for p in notes]
    elif operation=='RETROGRADE':notes=notes[::-1];durations=durations[::-1]
    elif operation=='AUGMENTATION':durations=[d*2 for d in durations]
    elif operation=='DIMINUTION':durations=[max(q('1/4'),d/2) for d in durations]
    elif operation=='FRAGMENTATION':
        n=max(3,len(notes)//2);notes=notes[:n];durations=durations[:n]
    elif operation=='INTERVAL_EXPANSION':notes=[_nearest(notes[0]+round((p-notes[0])*1.5),allowed) for p in notes]
    elif operation=='INTERVAL_CONTRACTION':notes=[_nearest(notes[0]+round((p-notes[0])*.6),allowed) for p in notes]
    elif operation=='RHYTHMIC_VARIATION':durations=durations[1:]+durations[:1]
    elif operation!='REPETITION':raise ValueError('Transformação não implementada: '+operation)
    out.update(pitches=notes,durations=[str(d) for d in durations],operation=operation)
    return out


def _source_motif(source):
    lines=melodic_lines(source)
    if not lines:raise ValueError('Seleção sem notas para desenvolver')
    key=max(lines,key=lambda k:(len(lines[k]),median(n['pitch'] for n in lines[k])))
    seq=lines[key]
    seq=seq[-12:]
    return dict(pitches=[n['pitch'] for n in seq],durations=[str(n['duration']) for n in seq],
                origin='user_selected_passage',source_line=key,source_events=[n['event'] for n in seq])


def make_plan(intent,dna,rng,source=None):
    beat=meter_length(intent.meter)
    # Measured phrase duration informs chunk size; fallback is explicitly a prior.
    learned=_weights(dna,'phrase_lengths')
    phrase_len=int(choose(learned,{'2':2,'4':5,'8':1},rng,intent))
    phrase_len=max(1,min(8,phrase_len))
    if intent.mode=='motif':phrase_len=intent.bars
    sections=[];phrases=[];motifs={};bar=0;family=None;index=0
    if source is not None and intent.mode in ('develop','continue'):
        motifs['M0']=_source_motif(source);family='M0'
    while bar<intent.bars:
        length=min(phrase_len,intent.bars-bar)
        new=(family is None or (rng.random()>intent.motif_coherence and intent.mode!='develop'))
        if new:
            family=f'M{len(motifs)+1}'
            motifs[family]=new_motif(intent,dna,rng)
        if index==0 and intent.mode not in ('develop','continue'):operation='REPETITION'
        elif intent.mode=='develop' or rng.random()<intent.structural_development:
            learned_t={k:v for k,v in _weights(dna,'transformations').items() if k in ['REPETITION','TRANSPOSITION','INVERSION','RETROGRADE','AUGMENTATION','DIMINUTION','FRAGMENTATION','RHYTHMIC_VARIATION','INTERVAL_EXPANSION','INTERVAL_CONTRACTION']}
            operation=choose(learned_t,{'TRANSPOSITION':3,'INVERSION':2,'RHYTHMIC_VARIATION':3,'FRAGMENTATION':1,'AUGMENTATION':1},rng,intent)
        else:operation='REPETITION'
        if intent.mode=='develop' and index==0 and operation=='REPETITION':operation='INVERSION'
        local_intent=deepcopy(intent)
        if index>0 and bar+length<intent.bars and rng.random()<intent.modal_freedom*.45:
            local_intent.center=(intent.center+rng.choice([-2,2,5,7]))%12
        local_allowed=_allowed(local_intent)
        amount=rng.choice([-5,-3,2,3,5]);variant=transform(motifs[family],operation,local_allowed,amount)
        # Register climax near 65% of the piece; recorded before realization.
        arch=max(0,1-abs((bar+length/2)/intent.bars-.65)/.65)
        shift=round(7*arch*intent.structural_development)
        variants=[_nearest(n+shift,local_allowed) for n in variant['pitches']]
        variant['pitches']=variants
        phrases.append(dict(id=f'PH{index+1}',start_bar=bar,bars=length,motif_id=family,
                            transformation=operation,transposition_requested=amount if operation=='TRANSPOSITION' else 0,
                            register_shift_requested=shift,material=variant,final_phrase=bar+length==intent.bars,
                            local_center=local_intent.center,allowed_pitch_classes=sorted({(local_intent.center+i)%12 for i in intent.collection}),
                            basis='measured phrase-length distribution' if learned else 'explicit phrase-length prior',
                            evidence=list((dna or {}).get('rules',{}).get('phrase_lengths',{}).get('evidence',{}).get(str(phrase_len),[]))))
        sections.append(dict(label=f'{family}.{index+1}',transformation=operation,start_bar=bar,bars=length,
                             purpose='closure' if bar+length==intent.bars else 'introduction' if index==0 else 'development'))
        bar+=length;index+=1
    harmony=[];degree=0
    collection=sorted(set(intent.collection))
    previous=None
    for bar in range(intent.bars):
        phrase=next(p for p in phrases if p['start_bar']<=bar<p['start_bar']+p['bars'])
        local_intent=deepcopy(intent);local_intent.center=phrase['local_center']
        bass_allowed=_allowed(local_intent,36,60)
        cells=2 if intent.harmonic_mobility>.7 else 1
        for cell in range(cells):
            change=rng.random()<intent.harmonic_mobility
            if change:
                learned_b=_weights(dna,'bass_intervals')
                step=int(choose(learned_b,{'0':1,'-2':3,'2':3,'5':2,'-5':2},rng,intent))
                target=(previous if previous is not None else 48+intent.center)+step
                bass=_nearest(target,bass_allowed)
            else:bass=_nearest(previous,bass_allowed) if previous is not None else _nearest(48+local_intent.center,bass_allowed)
            if bar==intent.bars-1:bass=_nearest(48+intent.center,bass_allowed)
            intervals=choose(_weights(dna,'sonorities'),{'0,3,7':3,'0,4,7':2,'0,5,10':1,'0,7':1},rng,intent)
            raw=[int(x) for x in intervals.split(',') if x]
            tones=sorted({_nearest(bass+i,_allowed(local_intent,36,84)) for i in raw})
            if len(tones)<2:tones=sorted({bass,_nearest(bass+7,_allowed(local_intent,36,84))})
            harmony.append(dict(bar=bar,onset=str(bar*beat+cell*beat/cells),duration=str(beat/cells),
                bass=bass,tones=tones,local_center=local_intent.center,allowed_pitch_classes=phrase['allowed_pitch_classes'],changed=previous!=bass,requested_sonority=intervals,
                basis='learned bass-relative sonority' if _weights(dna,'sonorities') else 'explicit interval-set prior'))
            previous=bass
    return dict(schema='symbolic-composition-plan-v1',engine=ENGINE_VERSION,intent=asdict(intent),
                seed=intent.seed,model_hash=(dna or {}).get('hash'),model_evidence=list((dna or {}).get('training_ids',[])),sections=sections,phrases=phrases,motifs=motifs,
                harmony=harmony,tonal_contract=dict(center=intent.center,relative_collection=list(intent.collection),
                    allowed_pitch_classes=sorted({(intent.center+i)%12 for i in intent.collection}),
                    label=intent.collection_label,source='composer_selected',chromatic_weak_probability=intent.modal_freedom*.2),
                control_semantics=CONTROL_MEANING,form_basis='phrase-length grammar + explicit thematic-development planner',
                limitations=['No claim that the form is a learned personal long-form grammar.',
                             'Harmony uses sounding interval sets and bass-motion tendencies; functional analysis is optional.'])


def realize(intent,plan,rng):
    beat=meter_length(intent.meter);measures=[Measure(i,str(i+1),i*beat,beat,intent.meter) for i in range(intent.bars)]
    names=['Melodia'] if intent.ensemble=='solo' else ['Melodia','Harmonia'] if intent.ensemble=='accompaniment' else ['Voz I','Voz II'] if intent.ensemble=='counterpoint' else ['Melodia','Voz interior','Baixo']
    parts=[Part(f'P{i+1}',n,deepcopy(measures),0,i,role='COMPOSED_VOICE',role_source='intent') for i,n in enumerate(names)]
    profiles=resolve_instruments(intent)
    for part,profile in zip(parts,profiles):
        part.name=profile['name'];part.program=profile['program']
        part.metadata['instrument_profile']=deepcopy(profile)
        part.metadata['pitch_representation']='concert'
    if profiles:plan['instrumentation']=deepcopy(profiles)
    score=Score('PCM Score · '+intent.collection_label,parts,[],tempo_map=[dict(onset='0',bpm=intent.bpm,source='intent')],
                provenance=dict(format='generated',engine=ENGINE_VERSION,seed=intent.seed),
                annotations=dict(formal_sections=plan['sections']))
    eid=0
    def emit(part,onset,duration,pitches,phrase=None,reason=None):
        nonlocal eid
        if duration<=0:return
        score.events.append(Event(f'g{eid}',part,'1',int(onset//beat),onset,duration,
            [Pitch.from_midi(p,flats=(p%12 in (3,10))) for p in pitches],
            provenance=dict(phrase=phrase,reason=reason),confidence='generated'))
        eid+=1
    for phrase in plan['phrases']:
        local_intent=deepcopy(intent);local_intent.center=phrase['local_center'];local_allowed=_allowed(local_intent)
        at=phrase['start_bar']*beat;end=(phrase['start_bar']+phrase['bars'])*beat
        material=phrase['material'];notes=material['pitches'];ds=[q(d) for d in material['durations']]
        i=0;decisions=[]
        while at<end:
            remaining=end-at
            duration=min(ds[i%len(ds)],remaining,beat-at%beat if at%beat else beat)
            pitch=notes[i%len(notes)];h=next(h for h in plan['harmony'] if q(h['onset'])<=at<q(h['onset'])+q(h['duration']))
            strong=at%beat==0
            # Strong entries are aligned to local sonority, with minimal motion.
            if strong and intent.ensemble!='solo':
                candidates=[p for p in local_allowed if p%12 in {t%12 for t in h['tones']}]
                if candidates:pitch=_nearest(pitch,candidates)
            chromatic=False
            if not strong and rng.random()<intent.modal_freedom*.2:
                pitch=max(intent.register_low,min(intent.register_high,pitch+rng.choice([-1,1])));chromatic=True
            is_rest=(not strong and rng.random()<.08*(1-intent.density))
            if remaining<=max(q(1),beat/2):
                duration=remaining
                target_pcs={intent.center} if phrase['final_phrase'] else {t%12 for t in h['tones']} if intent.ensemble!='solo' else {notes[-1]%12}
                targets=[p for p in local_allowed if p%12 in target_pcs]
                if targets:pitch=_nearest(pitch,targets)
                is_rest=False
            emit('P1',at,duration,[] if is_rest else [pitch],phrase['id'],
                 'phrase_cadence' if duration==remaining else 'harmonic_anchor' if strong else 'chromatic_neighbor' if chromatic else 'motif_realization')
            decisions.append(dict(event=score.events[-1].id,pitch=None if is_rest else pitch,onset=str(at),duration=str(duration),
                                  motif_step=i%len(notes),chromatic=chromatic,harmony_bass=h['bass'],strong=strong))
            at+=duration;i+=1
        phrase['realization']=decisions
    if intent.ensemble=='accompaniment':
        for h in plan['harmony']:
            tones=h['tones']
            if profiles:
                bounds=profiles[1]
                allowed=[p for p in range(bounds['register_low'],bounds['register_high']+1) if p%12 in h['allowed_pitch_classes']]
                tones=sorted({_nearest(t,[p for p in allowed if p%12==t%12] or allowed) for t in tones})
            emit('P2',q(h['onset']),q(h['duration']),tones,reason='planned_sonority')
    elif intent.ensemble in ('counterpoint','polyphony'):
        last=50;last_lead=None;last_interval=None;at=q(0)
        if profiles:last=(profiles[1]['register_low']+profiles[1]['register_high'])//2
        unit=beat if intent.contrapuntal_density<.25 else beat/2 if intent.contrapuntal_density<.7 else beat/4
        constraints=[]
        lead=[e for e in score.events if e.part=='P1' and e.pitches]
        while at<intent.bars*beat:
            duration=min(unit,intent.bars*beat-at)
            current=[e for e in lead if e.onset<=at<e.end]
            mel=int(current[-1].pitches[0].midi) if current else (last_lead or 67)
            h=next(h for h in plan['harmony'] if q(h['onset'])<=at<q(h['onset'])+q(h['duration']))
            low_range=range(profiles[1]['register_low'],profiles[1]['register_high']+1) if profiles else range(40,68)
            low_allowed=[p for p in low_range if p%12 in h['allowed_pitch_classes']]
            strong=at%beat==0
            candidates=[p for p in low_allowed if p<mel-2 and (not strong or (mel-p)%12 in (0,3,4,7,8,9))]
            if not candidates:candidates=[p for p in low_allowed if p<mel] or low_allowed
            movement=mel-(last_lead if last_lead is not None else mel)
            def cost(p):
                parallel=(last_interval in (0,7) and (mel-p)%12==last_interval and (p-last)*movement>0)
                contrary_bonus=-1.8 if (p-last)*movement<0 else 0
                return abs(p-last)*.35+abs(p-h['bass'])*.15+contrary_bonus+(100 if intent.strict_counterpoint and parallel else 3 if parallel else 0)
            chosen=min(candidates,key=lambda p:(cost(p),p))
            emit('P2',at,duration,[chosen],reason='constrained_voice_leading')
            constraints.append(dict(event=score.events[-1].id,lead_pitch=mel,selected=chosen,candidate_count=len(candidates),cost=cost(chosen),strong=strong))
            last,last_lead,last_interval=chosen,mel,(mel-chosen)%12;at+=duration
        plan['counterpoint_decisions']=constraints
        if intent.ensemble=='polyphony':
            for h in plan['harmony']:
                bass=h['bass']-12 if h['bass']>=48 else h['bass']
                if profiles:
                    bounds=profiles[2]
                    allowed=[p for p in range(bounds['register_low'],bounds['register_high']+1) if p%12 in h['allowed_pitch_classes']]
                    same_pc=[p for p in allowed if p%12==bass%12]
                    bass=_nearest(bass,same_pc or allowed)
                emit('P3',q(h['onset']),q(h['duration']),[bass],reason='planned_bass')
    return score


def compose(intent: Intent,dna=None,source=None,max_attempts=5,guard_dna=None):
    intent.validate()
    profiles=resolve_instruments(intent)
    if profiles:
        intent=deepcopy(intent)
        intent.register_low=profiles[0]['register_low'];intent.register_high=profiles[0]['register_high']
    if intent.mode in ('develop','continue') and source is None:raise ValueError('Selecione uma passagem primeiro')
    attempts=[]
    for attempt in range(max_attempts):
        rng=random.Random(intent.seed+attempt*104729)
        plan=make_plan(intent,dna,rng,source)
        score=realize(intent,plan,rng);prefix=q(0)
        if intent.mode=='continue':
            # Keep the entire supplied context intact and append planned material.
            prefix=source.duration;count=len(source.parts[0].measures)
            original=deepcopy(source);original.source_xml=None
            # Map generated voices by part order. Unmatched original voices rest.
            mapping={p.id:(original.parts[i].id if i<len(original.parts) else f'CONT{i+1}') for i,p in enumerate(score.parts)}
            for i,p in enumerate(score.parts):
                if i>=len(original.parts):
                    new=deepcopy(p);new.id=mapping[p.id];new.measures=deepcopy(original.parts[0].measures);original.parts.append(new)
            new_measures=deepcopy(score.parts[0].measures)
            for m in new_measures:m.onset+=prefix;m.index+=count;m.number=str(m.index+1)
            for p in original.parts:p.measures.extend(deepcopy(new_measures))
            for e in score.events:
                e.id='continuation-'+e.id;e.part=mapping[e.part];e.onset+=prefix;e.measure+=count
                original.events.append(e)
            original.tempo_map.append(dict(onset=str(prefix),bpm=intent.bpm,source='continuation_intent'))
            original.title=source.title+' · Continuação'
            original.provenance=dict(format='generated',context_source=source.content_id,engine=ENGINE_VERSION,seed=intent.seed)
            score=original
            plan['context']=dict(source_score=source.content_id,prefix_end=str(prefix),generated_start_bar=count,
                                 source_motif=plan['motifs'].get('M0'),preserved_prefix=True)
        issues=validate(score)
        issues.extend(validate_instruments(score))
        if issues:raise ValueError('Falha de validade musical: '+str(issues[:3]))
        guard=check(score,guard_dna if guard_dna is not None else dna,exclude_prefix_end=prefix)
        attempts.append(dict(attempt=attempt,seed=intent.seed+attempt*104729,guard=guard))
        if not guard['blocked']:
            plan.update(attempt=attempt,effective_seed=intent.seed+attempt*104729,originality=guard,
                        attempts=attempts,score_hash=digest(score.musical_signature()))
            plan['hash']=digest(plan)
            return dict(score=score,plan=plan,guard=guard)
    raise OriginalityRejected(attempts)


class OriginalityRejected(ValueError):
    def __init__(self,attempts):
        self.attempts=attempts
        super().__init__('Originality Guard reprovou todas as tentativas; nenhuma composição aprovada foi salva.')
