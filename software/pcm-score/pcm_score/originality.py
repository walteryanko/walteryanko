"""Engineering copy-screen thresholds, not a legal/artistic plagiarism verdict."""
from __future__ import annotations
from collections import Counter
from difflib import SequenceMatcher
from .ir import melodic_lines, q
from .analysis import descriptor,harmonic_slices

POLICY = dict(version='symbolic-originality-1.0',exact_note_threshold=12,near_window=16,
              near_interval_agreement=.875,near_rhythm_agreement=.875,minimum_span='4',
              minimum_pitch_classes=4,polyphonic_slices=12)


def _grams(seq,n):
    return {tuple(seq[i:i+n]) for i in range(max(0,len(seq)-n+1))}


def _jaccard(a,b):
    return len(a&b)/len(a|b) if a or b else 0


def _distinctive(seq):
    if len(seq)<POLICY['exact_note_threshold']:return False
    pitches=[n['pitch'] for n in seq]
    iv=[b-a for a,b in zip(pitches,pitches[1:])]
    span=q(seq[-1]['onset'])+q(seq[-1]['duration'])-q(seq[0]['onset'])
    # Short scales/arpeggios are allowed; long repetitive cells with <=3 intervals
    # and <=3 pitch classes are generic. Irregular large excerpts are not exempted.
    simple_scale=all(0<x<=2 for x in iv) or all(-2<=x<0 for x in iv)
    return len({p%12 for p in pitches})>=4 and span>=4 and not simple_scale


def check(score,dna,*,exclude_prefix_end=0):
    sources=dna.get('originality_sources',[]) if dna else []
    lines=melodic_lines(score)
    # Continue Score's source prefix is user-provided, not claimed generated.
    if exclude_prefix_end:
        lines={k:[n for n in v if q(n['onset'])>=q(exclude_prefix_end)] for k,v in lines.items()}
    findings=[];nearest=None;best=0;compared=0
    for gkey,seq in lines.items():
        if len(seq)<2:continue
        gd=descriptor(seq)
        gt=list(zip(gd['intervals'],gd['iois']))
        for source in sources:
            for skey,sseq in source['lines'].items():
                if len(sseq)<2:continue
                compared+=1;sd=descriptor(sseq);st=list(zip(sd['intervals'],sd['iois']))
                representations=[('absolute_pitch',gd['pitches'],sd['pitches']),
                                 ('relative_interval',gd['intervals'],sd['intervals']),
                                 ('interval_and_rhythm',gt,st)]
                for name,aa,bb in representations:
                    match=SequenceMatcher(None,aa,bb,autojunk=False).find_longest_match()
                    count=match.size+(0 if name=='absolute_pitch' else 1)
                    passage=seq[match.a:match.a+count]
                    if count>=POLICY['exact_note_threshold'] and _distinctive(passage):
                        findings.append(dict(kind=name,score_id=source['score_id'],title=source['title'],
                            generated_line=gkey,source_line=skey,matched_notes=count,
                            generated_start=match.a,source_start=match.b,blocked=True))
                # Sliding aligned windows, not just comparison at phrase starts.
                width=POLICY['near_window']
                if len(seq)>=width and len(sseq)>=width:
                    index={}
                    for j in range(len(sseq)-width+1):
                        key=tuple(sd['contour'][j:j+4]);index.setdefault(key,[]).append(j)
                    for i in range(len(seq)-width+1):
                        if not _distinctive(seq[i:i+width]):continue
                        for j in index.get(tuple(gd['contour'][i:i+4]),[]):
                            ia=sum(a==b for a,b in zip(gd['intervals'][i:i+width-1],sd['intervals'][j:j+width-1]))/(width-1)
                            ra=sum(a==b for a,b in zip(gd['iois'][i:i+width-1],sd['iois'][j:j+width-1]))/(width-1)
                            if ia>=POLICY['near_interval_agreement'] and ra>=POLICY['near_rhythm_agreement']:
                                findings.append(dict(kind='near_phrase',score_id=source['score_id'],title=source['title'],
                                    generated_line=gkey,source_line=skey,matched_notes=width,generated_start=i,source_start=j,
                                    interval_agreement=ia,rhythm_agreement=ra,blocked=True))
                                break
                dims={k:_jaccard(_grams(gd[k],4),_grams(sd[k],4)) for k in ('intervals','iois','contour')}
                similarity=.5*dims['intervals']+.3*dims['iois']+.2*dims['contour']
                if similarity>best:
                    best=similarity;nearest=dict(score_id=source['score_id'],title=source['title'],dimensions=dims,descriptor_similarity=similarity)
    gs=[h for h in harmonic_slices(score) if len(h['pcs'])>=3 and q(h['onset'])>=q(exclude_prefix_end)]
    gtok=[(tuple(h['bass_relative']),h['duration']) for h in gs]
    for source in sources:
        ss=[h for h in source.get('polyphony',[]) if len(h['pcs'])>=3]
        stok=[(tuple(h['bass_relative']),h['duration']) for h in ss]
        match=SequenceMatcher(None,gtok,stok,autojunk=False).find_longest_match()
        # Require varied sonorities; a repeating common triad is not distinctive.
        if match.size>=12 and len({x[0] for x in gtok[match.a:match.a+match.size]})>=4:
            findings.append(dict(kind='polyphonic_sonority_sequence',score_id=source['score_id'],
                                  title=source['title'],matched_slices=match.size,blocked=True))
    blocked=any(x['blocked'] for x in findings)
    return dict(schema='symbolic-originality-report-v1',policy=POLICY,blocked=blocked,
                status='BLOCKED' if blocked else 'SCREENED' if sources else 'NO_CORPUS_COVERAGE',
                corpus_works=len(sources),line_comparisons=compared,findings=findings[:100],
                nearest=nearest,user_prefix_excluded=str(exclude_prefix_end),
                limitations=['Only the loaded authorized corpus is screened.',
                             'Thresholds are engineering rules, not calibrated plagiarism probabilities.',
                             'Polyphony comparison covers ordered sonorities, not full contrapuntal equivalence.',
                             'Generic short scales, chords and arpeggios are not distinctive copy evidence.'])
