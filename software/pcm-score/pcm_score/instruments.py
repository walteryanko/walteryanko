"""Conservative profiles in *sounding* MIDI units; never performer certification.

The six approved pilot profiles retain their ranges and tessituras verbatim.
Added limits are documented editorial constraints. Strings default to one voice:
double stops, harp pedal changes, fingering and breathing need human review.
"""
from dataclasses import dataclass, asdict
from .ir import sounding_pitch, q


@dataclass(frozen=True)
class Instrument:
    id: str
    name: str
    program: int
    low: int
    high: int
    default_low: int
    default_high: int
    clef_sign: str
    clef_line: int
    monophonic: bool = True
    sounding_transposition: int = 0
    diatonic_transposition: int = 0
    max_polyphony: int = 1
    articulations: tuple = ('legato', 'staccato', 'tenuto', 'accent')
    dynamic_range: tuple = (24, 112)
    family: str = 'other'
    is_percussion: bool = False
    max_chord_span: int | None = None
    open_strings: tuple = ()
    max_fret: int = 19
    max_fret_span: int = 4
    limitations: tuple = ('Perfil conservador; requer revisão por instrumentista.',)


INSTRUMENTS = {
    'piano': Instrument('piano', 'Piano', 0, 21, 108, 48, 84, 'G', 2, False, max_polyphony=10, family='keyboard', max_chord_span=36),
    'flute': Instrument('flute', 'Flauta', 73, 60, 96, 67, 88, 'G', 2, family='woodwind'),
    'clarinet_bb': Instrument('clarinet_bb', 'Clarinete em Si bemol', 71, 50, 94, 55, 82, 'G', 2, True, -2, -1, family='woodwind'),
    'violin': Instrument('violin', 'Violino', 40, 55, 103, 62, 88, 'G', 2, family='strings', articulations=('legato','staccato','tenuto','accent','pizzicato','arco')),
    'viola': Instrument('viola', 'Viola', 41, 48, 93, 48, 74, 'C', 3, family='strings', articulations=('legato','staccato','tenuto','accent','pizzicato','arco')),
    'cello': Instrument('cello', 'Violoncelo', 42, 36, 81, 36, 60, 'F', 4, family='strings', articulations=('legato','staccato','tenuto','accent','pizzicato','arco')),
    'double_bass': Instrument('double_bass', 'Contrabaixo (4 cordas)', 43, 28, 67, 28, 52, 'F', 4, True, -12, -7, family='strings', articulations=('legato','staccato','tenuto','accent','pizzicato','arco')),
    'oboe': Instrument('oboe', 'Oboé', 68, 58, 91, 62, 84, 'G', 2, family='woodwind'),
    'bassoon': Instrument('bassoon', 'Fagote', 70, 34, 75, 41, 65, 'F', 4, family='woodwind'),
    'trumpet_bb': Instrument('trumpet_bb', 'Trompete em Si bemol', 56, 52, 82, 58, 77, 'G', 2, True, -2, -1, family='brass'),
    'horn_f': Instrument('horn_f', 'Trompa em Fá', 60, 35, 77, 43, 70, 'G', 2, True, -7, -4, family='brass'),
    'trombone': Instrument('trombone', 'Trombone tenor', 57, 40, 77, 46, 70, 'F', 4, family='brass'),
    'nylon_guitar': Instrument('nylon_guitar', 'Violão (nylon)', 24, 40, 83, 45, 72, 'G', 2, False, -12, -7, 6, family='plucked', max_chord_span=28, open_strings=(40,45,50,55,59,64)),
    'acoustic_guitar': Instrument('acoustic_guitar', 'Guitarra acústica (aço)', 25, 40, 83, 45, 72, 'G', 2, False, -12, -7, 6, family='plucked', max_chord_span=28, open_strings=(40,45,50,55,59,64)),
    'electric_guitar': Instrument('electric_guitar', 'Guitarra elétrica', 27, 40, 88, 45, 76, 'G', 2, False, -12, -7, 6, family='plucked', max_chord_span=28, open_strings=(40,45,50,55,59,64), max_fret=24),
    'harp': Instrument('harp', 'Harpa', 46, 23, 104, 36, 84, 'G', 2, False, max_polyphony=8, family='plucked', max_chord_span=36, limitations=('Pedais e enarmonia devem ser revisados por harpista.',)),
    'organ': Instrument('organ', 'Órgão', 19, 24, 96, 36, 84, 'G', 2, False, max_polyphony=10, family='keyboard', limitations=('Perfil de dois manuais/pedal simplificado; disposição real varia.',)),
    'synth_mono': Instrument('synth_mono', 'Sintetizador monofônico', 80, 0, 127, 48, 84, 'G', 2, family='electronic'),
    'synth_poly': Instrument('synth_poly', 'Sintetizador polifônico', 89, 0, 127, 36, 96, 'G', 2, False, max_polyphony=32, family='electronic'),
    'percussion': Instrument('percussion', 'Percussão (mapa GM)', 0, 35, 81, 35, 51, 'percussion', 2, False, max_polyphony=4, articulations=('accent','strong-accent','staccato','tenuto'), family='percussion', is_percussion=True, limitations=('Números MIDI identificam sons de bateria GM, não alturas tonais.', 'Disponibilidade de membros/baquetas não modelada.')),
}

ALIASES = {'clarinet':'clarinet_bb', 'trumpet':'trumpet_bb', 'horn':'horn_f',
           'bass':'double_bass', 'contrabass':'double_bass', 'guitar':'nylon_guitar',
           'classical_guitar':'nylon_guitar', 'violao':'nylon_guitar'}
PART_COUNTS = {'solo':1, 'accompaniment':2, 'counterpoint':2, 'polyphony':3,
               'string_quartet':4, 'quartet':4, 'four_voices':4}
ENSEMBLES = {'string_quartet':('violin','violin','viola','cello'),
             'wind_quartet':('flute','oboe','clarinet_bb','bassoon'),
             'piano_trio':('violin','cello','piano'), 'flute_cello':('flute','cello')}


def resolve_instruments(intent, *, expected_parts=None):
    """Resolve legacy intents or a v10 intent with an explicit number of parts.

    All returned register bounds are sounding pitches. This function never mutates
    the caller or rewrites its musical choices.
    """
    ids = getattr(intent, 'instrument_ids', ())
    registers = getattr(intent, 'part_registers', ())
    if not ids:
        if registers:
            raise ValueError('Escolha instrumentos antes de definir registros por parte.')
        return []
    ensemble = getattr(intent, 'ensemble', 'custom')
    expected = expected_parts if expected_parts is not None else PART_COUNTS.get(ensemble)
    if expected is None:
        raise ValueError('Formação personalizada requer expected_parts explícito.')
    if type(expected) is not int or expected < 1 or len(ids) != expected:
        raise ValueError('Escolha um instrumento para cada voz da formação.')
    if registers and len(registers) != len(ids):
        raise ValueError('Defina um registro de concerto para cada instrumento.')
    result = []
    for i, instrument_id in enumerate(ids):
        instrument_id = ALIASES.get(instrument_id, instrument_id)
        if instrument_id not in INSTRUMENTS:
            raise ValueError('Instrumento desconhecido: ' + str(instrument_id))
        profile = INSTRUMENTS[instrument_id]
        bounds = registers[i] if registers else (profile.default_low, profile.default_high)
        if len(bounds) != 2 or any(type(n) is not int for n in bounds):
            raise ValueError('Registro deve conter dois números MIDI inteiros.')
        low, high = bounds
        if not profile.low <= low < high <= profile.high or high - low < 7:
            raise ValueError(f'{profile.name}: use pelo menos 7 semitons dentro de {profile.low}–{profile.high} (som real).')
        if ensemble == 'accompaniment' and i == 1 and profile.monophonic:
            raise ValueError('A voz de harmonia usa acordes. Escolha instrumento polifônico ou linhas individuais.')
        result.append(dict(asdict(profile), register_low=low, register_high=high))
    return result


def _guitar_fingering_possible(pitches, profile):
    """Bounded string assignment, not a complete left/right hand model."""
    opens=profile.get('open_strings', ())
    if not opens:return True
    if len(pitches)>len(opens) or any(q(n).denominator!=1 for n in pitches):return False
    options=[[(i,int(n)-o) for i,o in enumerate(opens) if 0<=int(n)-o<=profile.get('max_fret',19)] for n in pitches]
    options.sort(key=len)
    def fit(index, used, frets):
        if index==len(options):return True
        for string, fret in options[index]:
            if string in used:continue
            current=frets+([fret] if fret else [])
            if current and max(current)-min(current)>profile.get('max_fret_span',4):continue
            if fit(index+1, used|{string}, current):return True
        return False
    return fit(0,set(),[])


def validate_instruments(score):
    """Range, peak simultaneous notes and constrained guitar fingering checks.

    Results certify only these explicit invariants, never general performability.
    Tied boundaries use half-open timing, so a continuation is not double-counted.
    """
    issues = []
    for part in score.parts:
        profile = part.metadata.get('instrument_profile')
        if not profile:continue
        notes=sorted((e for e in score.events if e.part==part.id and (e.pitches or e.expression.get('unpitched'))),key=lambda e:(e.onset,e.id))
        active=[]
        for e in notes:
            pitches=[sounding_pitch(e,p) for p in e.pitches]
            pitches += [q(u['midi_note']) for u in e.expression.get('unpitched',[]) if u.get('midi_note') is not None]
            low=profile.get('register_low',profile['low']);high=profile.get('register_high',profile['high'])
            if any(not low<=p<=high for p in pitches):
                issues.append(dict(code='INSTRUMENT_RANGE',part=part.id,event=e.id))
            active=[(end,ps) for end,ps in active if end>e.onset]
            simultaneous=pitches+[p for _,ps in active for p in ps]
            limit=profile.get('max_polyphony',1 if profile.get('monophonic',True) else 10)
            if len(simultaneous)>limit:
                issues.append(dict(code='INSTRUMENT_POLYPHONY',part=part.id,event=e.id,actual=len(simultaneous),limit=limit))
            if simultaneous and profile.get('max_chord_span') is not None and max(simultaneous)-min(simultaneous)>profile['max_chord_span']:
                issues.append(dict(code='INSTRUMENT_CHORD_SPAN',part=part.id,event=e.id))
            if not _guitar_fingering_possible(simultaneous,profile):
                issues.append(dict(code='GUITAR_FINGERING_UNRESOLVED',part=part.id,event=e.id))
            allowed=profile.get('articulations')
            if allowed and any(a not in allowed for a in e.expression.get('articulations',())):
                issues.append(dict(code='INSTRUMENT_ARTICULATION',part=part.id,event=e.id))
            if e.duration>0:active.append((e.end,pitches))
    return issues
