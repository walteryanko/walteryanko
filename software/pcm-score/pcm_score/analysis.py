"""Evidence descriptors and work-balanced statistical grammar; no neural training.

All mode, phrase, form and transformation labels are explicitly heuristic.
Observed notes, spelling, ties, voices and rational time remain in the IR.
"""
from __future__ import annotations
from collections import Counter, defaultdict
from fractions import Fraction
from itertools import combinations
from statistics import mean, median
from math import log2
from .ir import Score, q, digest, primitive, melodic_lines
from . import ANALYSIS_VERSION

COLLECTIONS = {
    'IONIAN':(0,2,4,5,7,9,11), 'DORIAN':(0,2,3,5,7,9,10),
    'PHRYGIAN':(0,1,3,5,7,8,10), 'LYDIAN':(0,2,4,6,7,9,11),
    'MIXOLYDIAN':(0,2,4,5,7,9,10), 'AEOLIAN':(0,2,3,5,7,8,10),
    'LOCRIAN':(0,1,3,5,6,8,10), 'HARMONIC_MINOR':(0,2,3,5,7,8,11),
    'MELODIC_MINOR':(0,2,3,5,7,9,11), 'WHOLE_TONE':(0,2,4,6,8,10),
    'PENTATONIC_MINOR':(0,3,5,7,10), 'OCTATONIC':(0,2,3,5,6,8,9,11),
}
ANALYSIS_CONFIG = dict(motif_lengths=[4,5,6,7,8], max_phrase_bars=8,
                       rest_boundary_beats="3/4", transformation_pair_limit=12000,
                       modal_window_bars=4, smoothing_alpha=.25)


def distribution(values):
    counts=Counter(str(x) for x in values)
    total=sum(counts.values())
    return dict(counts=dict(sorted(counts.items())), frequency={k:v/total for k,v in sorted(counts.items())} if total else {},observations=total)


def normalized(counter):
    total=sum(counter.values())
    return {str(k):float(v)/total for k,v in sorted(counter.items(),key=lambda x:str(x[0]))} if total else {}


def descriptor(seq):
    pitches=[n['pitch'] for n in seq]
    intervals=[b-a for a,b in zip(pitches,pitches[1:])]
    onset=[q(n['onset']) for n in seq]
    durations=[q(n['duration']) for n in seq]
    iois=[b-a for a,b in zip(onset,onset[1:])]
    unit=next((i for i in iois if i>0),q(1))
    return dict(pitches=pitches,intervals=intervals,durations=[str(d) for d in durations],
                iois=[str(i) for i in iois],relative_rhythm=[str(i/unit) for i in iois],
                contour=[(i>0)-(i<0) for i in intervals],
                event_ids=[n['event'] for n in seq], start=str(onset[0]) if onset else '0',
                end=str(onset[-1]+durations[-1]) if onset else '0',
                first_measure=seq[0]['measure'] if seq else 0,last_measure=seq[-1]['measure'] if seq else 0)


def transformations(a,b):
    """Exact alignment relations, not claims of compositional intent."""
    ai,bi=a['intervals'],b['intervals'];out=[]
    if min(len(ai),len(bi))<2 or len(set(a['pitches']))<3 or len(set(b['pitches']))<3: return out
    if ai==bi:
        out.append(dict(operation='REPETITION' if a['pitches']==b['pitches'] else 'TRANSPOSITION',semitones=b['pitches'][0]-a['pitches'][0]))
    if len(ai)==len(bi) and [-i for i in ai]==bi: out.append(dict(operation='INVERSION'))
    if len(ai)==len(bi) and [-i for i in ai[::-1]]==bi: out.append(dict(operation='RETROGRADE'))
    if len(ai)==len(bi):
        ratios={Fraction(y,x) for x,y in zip(ai,bi) if x}
        if len(ratios)==1 and all(x or not y for x,y in zip(ai,bi)):
            ratio=next(iter(ratios))
            if ratio>1:out.append(dict(operation='INTERVAL_EXPANSION',factor=str(ratio)))
            elif 0<ratio<1:out.append(dict(operation='INTERVAL_CONTRACTION',factor=str(ratio)))
    if ai==bi and len(a['durations'])==len(b['durations']):
        ratios={q(y)/q(x) for x,y in zip(a['durations'],b['durations']) if q(x)>0}
        if len(ratios)==1:
            ratio=next(iter(ratios))
            if ratio>1:out.append(dict(operation='AUGMENTATION',factor=str(ratio)))
            elif 0<ratio<1:out.append(dict(operation='DIMINUTION',factor=str(ratio)))
        if a['iois']!=b['iois'] and a['relative_rhythm']!=b['relative_rhythm']:
            out.append(dict(operation='RHYTHMIC_VARIATION'))
    if len(ai)>len(bi) and any(ai[i:i+len(bi)]==bi for i in range(len(ai)-len(bi)+1)):
        out.append(dict(operation='FRAGMENTATION'))
    return out


def infer_modal(score, start=0, end=None, manual=None):
    start=q(start);end=q(end) if end is not None else score.duration
    weights=Counter();first_last=[]
    for e in score.events:
        overlap=max(q(0),min(e.end,end)-max(e.onset,start))
        if overlap<=0:continue
        for p in e.pitches:
            pc=(p.pc+e.provenance.get('sounding_transposition',0))%12
            weights[pc]+=float(overlap)
            first_last.append((e.onset,pc))
    total=sum(weights.values());observed=sorted(weights)
    result=dict(source='inferred',evidence='duration-weighted sounding pitch classes + endpoints',
                observed_pitch_classes=observed,histogram={str(k):v for k,v in sorted(weights.items())},
                center=None,collection=observed,label='UNKNOWN',evidence_level='insufficient',candidates=[])
    if manual:
        center=manual.get('center')
        result.update(center=center,collection=manual.get('collection',observed),label=manual.get('label','CUSTOM'),
                      source='composer_annotation',evidence_level='manual',annotation=manual)
        return result
    if total==0 or len(observed)<3:return result
    endpoints=[]
    for key,seq in melodic_lines(score).items():
        local=[n for n in seq if start<=q(n['onset'])<end]
        if local:endpoints.extend([local[0]['pitch']%12,local[-1]['pitch']%12])
    endpoint_counts=Counter(endpoints)
    for center in range(12):
        for name,steps in COLLECTIONS.items():
            pcs={(center+i)%12 for i in steps}
            coverage=sum(v for k,v in weights.items() if k in pcs)/total
            occupancy=len(set(observed)&pcs)/len(pcs)
            center_weight=weights[center]/total
            endpoint_weight=endpoint_counts[center]/max(1,len(endpoints))
            heuristic=.7*coverage+.1*occupancy+.1*center_weight+.1*endpoint_weight
            result['candidates'].append(dict(center=center,label=name,collection=sorted(pcs),
                coverage=round(coverage,6),occupancy=round(occupancy,6),heuristic_score=round(heuristic,6)))
    result['candidates'].sort(key=lambda x:(-x['heuristic_score'],x['center'],x['label']))
    top=result['candidates'][0];second=result['candidates'][1]
    margin=top['heuristic_score']-second['heuristic_score']
    best_centers=[x['center'] for x in result['candidates'] if top['heuristic_score']-x['heuristic_score']<.025]
    result.update(center=top['center'] if len(set(best_centers))==1 else None,
                  label=top['label'] if margin>=.025 and top['coverage']>=.96 else 'AMBIGUOUS',
                  evidence_level='heuristic',candidate_margin=round(margin,6),
                  score_is_probability=False,candidates=result['candidates'][:8])
    if top['coverage']<.9:result['label']='MIXED' if len(observed)>7 else 'CUSTOM'
    result['chromatic_candidates']=[dict(pc=pc,duration_weight=weights[pc]/total,
                                       interpretation='expressive_or_import_error_requires_review')
                                      for pc in observed if pc not in top['collection']]
    return result


def harmonic_slices(score):
    changes=defaultdict(list)
    for e in score.events:
        if e.duration<=0:continue
        pitches=[int(p.midi)+e.provenance.get('sounding_transposition',0) for p in e.pitches]
        if pitches:
            changes[e.onset].append((1,e.id,pitches));changes[e.end].append((-1,e.id,pitches))
    active={};slices=[];times=sorted(changes)
    for i,t in enumerate(times[:-1]):
        for sign,eid,pitches in sorted(changes[t]):
            if sign<0: active.pop(eid,None)
            else:active[eid]=pitches
        pitches=sorted(set(p for ps in active.values() for p in ps))
        if not pitches:continue
        bass=pitches[0];pcs=sorted({p%12 for p in pitches})
        intervals=sorted({(p-bass)%12 for p in pitches})
        item=dict(onset=str(t),duration=str(times[i+1]-t),bass=bass,pcs=pcs,
                  bass_relative=intervals,voicing=pitches,event_ids=sorted(active))
        if slices and slices[-1]['voicing']==pitches and q(slices[-1]['onset'])+q(slices[-1]['duration'])==t:
            slices[-1]['duration']=str(q(slices[-1]['duration'])+q(item['duration']))
        else:slices.append(item)
    return slices


def counterpoint(lines):
    result=dict(pairs=[],source='inferred_from_voice_streams',vertical_intervals={},movements={})
    overall=Counter();vertical=Counter()
    # At most 24 streams; otherwise explicitly report the analysis coverage limit.
    keys=sorted(lines)[:24]
    result['covered_lines']=len(keys);result['total_lines']=len(lines)
    for ka,kb in combinations(keys,2):
        a,b=lines[ka],lines[kb];j=0;motions=Counter();ints=Counter();previous=None;count=0
        for na in a:
            t=q(na['onset'])
            while j+1<len(b) and q(b[j+1]['onset'])<=t:j+=1
            nb=b[j]
            if not q(nb['onset'])<=t<q(nb['onset'])+q(nb['duration']):continue
            pair=(na['pitch'],nb['pitch']);interval=abs(pair[0]-pair[1])%12
            ints[str(interval)]+=1;count+=1
            if previous:
                da,db=pair[0]-previous[0],pair[1]-previous[1]
                kind='STATIC' if da==db==0 else 'OBLIQUE' if not da or not db else 'CONTRARY' if da*db<0 else 'PARALLEL' if da==db else 'SIMILAR'
                motions[kind]+=1
            previous=pair
        if count:
            result['pairs'].append(dict(voices=[ka,kb],observations=count,movements=dict(motions),vertical_intervals=dict(ints)))
            overall.update(motions);vertical.update(ints)
    result.update(movements=dict(overall),vertical_intervals=dict(vertical))
    result['limitations']=['Vertical intervals sampled at attacks of first stream; chord ranks are not guaranteed independent voices.',
                          'Parallel motion is descriptive, never automatically an error.']
    return result


def analyze(score: Score):
    lines=melodic_lines(score)
    all_notes=[n for seq in lines.values() for n in seq]
    if not all_notes: raise ValueError('Partitura sem alturas analisáveis')
    phrases=[];motifs={};intervals=[];contexts=defaultdict(Counter)
    for line,seq in sorted(lines.items()):
        chunk=[]
        for i,n in enumerate(seq):
            previous=seq[i-1] if i else None
            boundary=bool(chunk and (q(n['onset'])-(q(previous['onset'])+q(previous['duration']))>=q('3/4')
                                     or (q(previous['duration'])>=2 and n['measure']>previous['measure'] and len(chunk)>=4)
                                     or n['measure']-chunk[0]['measure']>=8))
            if boundary:
                phrases.append(dict(id=f"ph{len(phrases)}",line=line,content=descriptor(chunk),source='inferred',
                                    basis='rest, sustained endpoint or eight-bar safety window'));chunk=[]
            chunk.append(n)
        if chunk:phrases.append(dict(id=f"ph{len(phrases)}",line=line,content=descriptor(chunk),source='inferred',basis='end of stream'))
        ds=descriptor(seq)
        intervals+=ds['intervals']
        for i,iv in enumerate(ds['intervals']):
            prior=ds['intervals'][i-1] if i else 'START'
            phase='strong' if q(seq[i]['onset']).denominator==1 else 'weak'
            contexts[f"{prior}|{phase}"][str(iv)]+=1
        for length in ANALYSIS_CONFIG['motif_lengths']:
            for i in range(max(0,len(seq)-length+1)):
                window=seq[i:i+length];d=descriptor(window)
                if len(set(d['pitches']))<3:continue
                key=digest([d['intervals'],d['relative_rhythm']])[:20]
                if key not in motifs:motifs[key]=dict(id=key,intervals=d['intervals'],rhythm=d['relative_rhythm'],occurrences=[],count=0)
                motifs[key]['count']+=1
                # Retain up to 64 concrete locations without losing total count.
                if len(motifs[key]['occurrences'])<64:
                    motifs[key]['occurrences'].append(dict(line=line,measure=window[0]['measure'],last_measure=window[-1]['measure'],
                        onset=str(window[0]['onset']),event_ids=d['event_ids']))
    recurring=sorted([m for m in motifs.values() if m['count']>1],key=lambda m:(-m['count'],-len(m['intervals']),m['id']))
    slices=harmonic_slices(score)
    sonorities=Counter(','.join(map(str,h['bass_relative'])) for h in slices)
    # music21 supplies optional conventional names; interval sets remain primary.
    from music21 import chord as m21chord
    named_sonorities={}
    for h in slices:
        key=','.join(map(str,h['bass_relative']))
        if key not in named_sonorities and len(named_sonorities)<128:
            ch=m21chord.Chord(h['voicing'])
            named_sonorities[key]=dict(candidate_name=ch.commonName,source='music21',
                                       interpretation='optional conventional descriptor',functional_claim=False)
    bass_steps=[b['bass']-a['bass'] for a,b in zip(slices,slices[1:])]
    voice_steps=[abs(i) for i in intervals]
    relation_counts=Counter();relations=[];pairs=0
    for a,b in combinations(phrases,2):
        pairs+=1
        if pairs>ANALYSIS_CONFIG['transformation_pair_limit']:break
        for r in transformations(a['content'],b['content']):
            relation_counts[r['operation']]+=1
            relations.append(dict(source_phrase=a['id'],target_phrase=b['id'],**r))
    windows=[]
    measures=score.parts[0].measures
    manual=score.annotations.get('modal',{})
    for offset in range(0,len(measures),4):
        group=measures[offset:offset+4]
        modal=infer_modal(score,group[0].onset,group[-1].onset+group[-1].duration,manual or None)
        windows.append(dict(first_measure=group[0].index,last_measure=group[-1].index,analysis=modal))
    # Empirical bar signatures, no compulsory sonata/ABA interpretation.
    signatures={};bar_labels=[];density=[]
    for m in measures:
        notes=[e for e in score.events if m.onset<=e.onset<m.onset+m.duration and e.pitches]
        pattern=sorted((str(e.onset-m.onset),str(e.duration),tuple(p.pc for p in e.pitches)) for e in notes)
        sig=digest(pattern)
        if sig not in signatures:signatures[sig]=f"B{len(signatures)+1}"
        bar_labels.append(signatures[sig]);density.append(len(notes))
    sections=[]
    for i,window in enumerate(windows):
        sections.append(dict(label=f"W{i+1}",first_measure=window['first_measure'],last_measure=window['last_measure'],
                             source='analysis_window',basis='four-bar window, not an asserted formal section'))
    durations=[str(n['duration']) for n in all_notes]
    offbeats=sum(q(n['onset']).denominator>1 for n in all_notes)
    pitches=[n['pitch'] for n in all_notes]
    result=dict(schema='song-dna-v1',algorithm=ANALYSIS_VERSION,config=ANALYSIS_CONFIG,score_id=score.content_id,title=score.title,
        evidence=dict(notes=len(all_notes),events=len(score.events),parts=len(score.parts),lines=len(lines),measures=len(measures),
                      warnings=score.warnings,source_format=score.provenance.get('format'),artistic_validation=False),
        melodic=dict(intervals=distribution(intervals),interval_contexts={k:dict(v) for k,v in sorted(contexts.items())},
                     range=[min(pitches),max(pitches)],median_pitch=median(pitches),
                     stepwise_fraction=mean(abs(i)<=2 for i in intervals) if intervals else None,
                     phrase_endings=distribution(p['content']['pitches'][-1]%12 for p in phrases),
                     climax_events=[n['event'] for n in all_notes if n['pitch']==max(pitches)]),
        rhythmic=dict(durations=distribution(durations),offbeat_attack_fraction=offbeats/len(all_notes),
                      rests=sum(e.kind=='rest' for e in score.events),measure_density=density,
                      source='observed durations; offbeat is a descriptor, not a syncopation judgment'),
        harmonic=dict(sonorities=dict(sonorities),slices=slices,named_candidates=named_sonorities,bass_intervals=distribution(bass_steps),
                      harmonic_durations=distribution(h['duration'] for h in slices),
                      mean_melodic_motion=mean(voice_steps) if voice_steps else None,
                      source='sounding interval sets; no functional chord label required'),
        modal=dict(global_analysis=infer_modal(score,manual=manual or None),regions=windows),
        contrapuntal=counterpoint(lines),
        structural=dict(phrases=phrases,sections=sections,bar_signatures=bar_labels,
                        phrase_lengths=distribution(p['content']['last_measure']-p['content']['first_measure']+1 for p in phrases),
                        density=density,source='inferred'),
        transformation=dict(counts=dict(relation_counts),relations=relations,pairs_examined=min(pairs,12000),
                            truncated=pairs>12000,source='exact descriptor alignments'),
        motifs=dict(recurring=recurring,candidates=list(motifs.values()),identity='interval sequence + rhythm ratios'),
        lines=primitive(lines), limitations=[
            'Phrase segmentation and center/mode estimates are heuristics requiring composer review.',
            'Written repeats are not unfolded for analysis. Ornament realization is not inferred.',
            'Suspensions, cadences, reharmonization and non-aligned imitation are not reliably classified in v0.1.',
            'Technical descriptors do not establish personal-style fidelity.'])
    result['hash']=digest(result)
    return result


def learn(song_analyses, *, validation_ids=(), name='Composer DNA'):
    """Equal work contribution, strict holdout and no automatic feedback training."""
    unique={s['score_id']:s for s in song_analyses if s['score_id'] not in validation_ids}
    songs=[unique[k] for k in sorted(unique)]
    if not songs:raise ValueError('Corpus de treino vazio após reserva para validação')
    aggregate=defaultdict(Counter);supports=defaultdict(lambda:defaultdict(set));contexts=defaultdict(Counter)
    motif_support=defaultdict(list);evidence={};sources=[]
    for s in songs:
        sid=s['score_id']
        vectors={'intervals':s['melodic']['intervals']['counts'], 'durations':s['rhythmic']['durations']['counts'],
                 'sonorities':s['harmonic']['sonorities'], 'phrase_lengths':s['structural']['phrase_lengths']['counts'],
                 'transformations':s['transformation']['counts'], 'bass_intervals':s['harmonic']['bass_intervals']['counts'],
                 'harmonic_durations':s['harmonic']['harmonic_durations']['counts'],
                 'counterpoint_movements':s['contrapuntal']['movements']}
        for dimension,counts in vectors.items():
            for k,v in normalized(counts).items():
                aggregate[dimension][k]+=v/len(songs);supports[dimension][k].add(sid)
        for ctx,counts in s['melodic']['interval_contexts'].items():
            for k,v in normalized(counts).items():contexts[ctx][k]+=v/len(songs)
        for motif in s['motifs']['candidates']:
            motif_support[motif['id']].append(dict(score_id=sid,count=motif['count'],locations=motif['occurrences'],
                                                  intervals=motif['intervals'],rhythm=motif['rhythm']))
        evidence[sid]=dict(title=s['title'],analysis_hash=s['hash'],measures=s['evidence']['measures'],
                          modal=s['modal']['global_analysis'],phrases=s['structural']['phrases'],
                          transformations=s['transformation']['relations'])
        sources.append(dict(score_id=sid,title=s['title'],lines=s['lines'],
                            polyphony=s['harmonic']['slices']))
    rules={d:dict(weights=dict(sorted(v.items())),work_support={k:len(ids) for k,ids in sorted(supports[d].items())},
                  evidence={k:sorted(ids) for k,ids in sorted(supports[d].items())}) for d,v in aggregate.items()}
    recurrent=[dict(id=k,cross_song_support=len(v),within_song_counts={r['score_id']:r['count'] for r in v},evidence=v)
               for k,v in motif_support.items() if len(v)>1]
    recurrent.sort(key=lambda m:(-m['cross_song_support'],m['id']))
    dna=dict(schema='symbolic-composer-dna-v1',algorithm=ANALYSIS_VERSION,name=name,
             config=ANALYSIS_CONFIG,training_ids=sorted(unique),validation_ids=sorted(validation_ids),
             work_count=len(songs),normalization='each work contributes one normalized distribution',
             smoothing=dict(method='explicit Dirichlet prior mixed with empirical weights',alpha=.25),
             rules=rules,interval_contexts={k:dict(v) for k,v in sorted(contexts.items())},
             motifs=recurrent,evidence=evidence,originality_sources=sources,
             uncertainty=dict(corpus_status='PILOT' if len(songs)<10 else 'EXPANDED_UNVALIDATED',
                              calibrated_probabilities=False,artistic_validation=False),
             feedback_policy='stored separately; no automatic updates',
             limitations=['Cross-song support is distinct-work support, not repeat count.',
                          'Few works permit experiments, not definitive identification of a composer.',
                          'Learned weights are empirical, not calibrated confidence probabilities.'])
    dna['hash']=digest(dna)
    return dna
