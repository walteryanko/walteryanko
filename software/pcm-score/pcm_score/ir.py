"""Exact musical time, polyphony and explicit observed/inferred provenance."""
from __future__ import annotations
from collections import defaultdict
from copy import deepcopy
from dataclasses import dataclass, field, asdict
from fractions import Fraction
from hashlib import sha256
import json
from . import IR_VERSION

MIDI_IR_PREFIX = b'PCM_SCORE_IR_V1\x00'


def q(value=0) -> Fraction:
    return value if isinstance(value, Fraction) else Fraction(str(value))


def primitive(value):
    if isinstance(value, Fraction):
        return str(value)
    if hasattr(value, "__dataclass_fields__"):
        return primitive(asdict(value))
    if isinstance(value, dict):
        return {str(k): primitive(v) for k, v in value.items()}
    if isinstance(value, (tuple, list)):
        return [primitive(v) for v in value]
    return value


def canonical(value) -> str:
    return json.dumps(primitive(value), ensure_ascii=False, sort_keys=True,
                      separators=(",", ":"), allow_nan=False)


def digest(value) -> str:
    return sha256(canonical(value).encode()).hexdigest()


@dataclass
class Pitch:
    midi: Fraction
    step: str = ""
    alter: Fraction = Fraction(0)
    octave: int = 4
    spelling_source: str = "observed"

    def __post_init__(self):
        self.midi, self.alter = q(self.midi), q(self.alter)

    @property
    def pc(self):
        return int(self.midi) % 12

    @classmethod
    def from_midi(cls, value, flats=False):
        value = q(value)
        names = [("C",0),("D",-1),("D",0),("E",-1),("E",0),("F",0),
                 ("G",-1),("G",0),("A",-1),("A",0),("B",-1),("B",0)] if flats else [
                 ("C",0),("C",1),("D",0),("D",1),("E",0),("F",0),
                 ("F",1),("G",0),("G",1),("A",0),("A",1),("B",0)]
        step, alter = names[int(value) % 12]
        return cls(value, step, q(alter) + value % 1, int(value)//12-1, "inferred")


@dataclass
class Event:
    id: str
    part: str
    voice: str
    measure: int
    onset: Fraction
    duration: Fraction
    pitches: list[Pitch] = field(default_factory=list)
    staff: str = "1"
    velocity: int = 76
    ties: list[list[str]] = field(default_factory=list)
    expression: dict = field(default_factory=dict)
    provenance: dict = field(default_factory=dict)
    confidence: str = "observed"

    def __post_init__(self):
        self.onset, self.duration = q(self.onset), q(self.duration)
        self.pitches = [Pitch(**p) if isinstance(p, dict) else p for p in self.pitches]

    @property
    def end(self):
        return self.onset + self.duration

    @property
    def kind(self):
        if self.expression.get('unpitched') and not self.pitches:
            return 'percussion'
        return "rest" if not self.pitches else "chord" if len(self.pitches)>1 else "note"


@dataclass
class Measure:
    index: int
    number: str
    onset: Fraction
    duration: Fraction
    meter: str = "4/4"
    implicit: bool = False
    attributes: dict = field(default_factory=dict)
    notation: list[str] = field(default_factory=list)

    def __post_init__(self):
        self.onset, self.duration = q(self.onset), q(self.duration)


@dataclass
class Part:
    id: str
    name: str
    measures: list[Measure] = field(default_factory=list)
    program: int = 0
    channel: int = 0
    role: str = "UNKNOWN"
    role_source: str = "unassigned"
    metadata: dict = field(default_factory=dict)

    def __post_init__(self):
        self.measures = [Measure(**m) if isinstance(m, dict) else m for m in self.measures]


@dataclass
class Score:
    title: str
    parts: list[Part]
    events: list[Event]
    tempo_map: list[dict] = field(default_factory=lambda:[{"onset":"0","bpm":96,"source":"default"}])
    key_signatures: list[dict] = field(default_factory=list)
    controls: list[dict] = field(default_factory=list)
    annotations: dict = field(default_factory=dict)
    provenance: dict = field(default_factory=dict)
    warnings: list[dict] = field(default_factory=list)
    source_xml: str | None = None
    schema: str = IR_VERSION

    def __post_init__(self):
        if self.schema != IR_VERSION:
            raise ValueError("Versão de IR não suportada: " + self.schema)
        self.parts = [Part(**p) if isinstance(p, dict) else p for p in self.parts]
        self.events = [Event(**e) if isinstance(e, dict) else e for e in self.events]

    def to_dict(self):
        return primitive(self)

    @classmethod
    def from_dict(cls, value):
        return cls(**deepcopy(value))

    @property
    def duration(self):
        return max([e.end for e in self.events] + [m.onset+m.duration for p in self.parts for m in p.measures]+[q(0)])

    @property
    def content_id(self):
        return self.provenance.get("content_hash", digest(self.musical_signature()))

    def musical_signature(self):
        return sorted((e.part, e.voice, str(e.onset), str(e.duration),
                       tuple(str(p.midi) for p in e.pitches), e.ties)
                      for e in self.events)

    def warn(self, code, message, **where):
        self.warnings.append(dict(code=code, message=message, **where))


def meter_length(meter: str):
    n, d = meter.split("/")
    return q(sum(int(x) for x in n.split("+"))*4) / int(d)


def sounding_pitch(event: Event, pitch: Pitch) -> Fraction:
    """Concert pitch; MusicXML keeps written spelling in the legacy IR."""
    return pitch.midi + q(event.provenance.get('sounding_transposition', 0))


def written_pitch(pitch: Pitch, sounding_transposition=0, diatonic_transposition=0) -> Pitch:
    """Convert concert to written pitch, preserving the diatonic interval/spelling.

    Transposition is the amount *added to written* to obtain sounding pitch.
    A negative octave uses -12 chromatic / -7 diatonic, with no double shift.
    """
    midi = pitch.midi-q(sounding_transposition)
    if not sounding_transposition:
        return deepcopy(pitch)
    steps='CDEFGAB';natural=dict(C=0,D=2,E=4,F=5,G=7,A=9,B=11)
    if pitch.step not in steps:
        return Pitch.from_midi(midi)
    degree=pitch.octave*7+steps.index(pitch.step)-int(diatonic_transposition)
    octave,index=divmod(degree,7);step=steps[index]
    alter=midi-((octave+1)*12+natural[step])
    return Pitch(midi,step,alter,octave,'transposed')


def notation_fingerprint(score: Score):
    """Detect score edits before offering source XML passthrough."""
    return digest(dict(title=score.title,parts=score.parts,events=score.events,
                       tempo_map=score.tempo_map,key_signatures=score.key_signatures,
                       controls=score.controls,annotations=score.annotations))


def notation_transposition(part: Part, measure: Measure, staff='1'):
    """Intended written→sounding interval for a concert-pitch score's display."""
    profile=part.metadata.get('instrument_profile')
    if profile:
        return q(profile.get('sounding_transposition',0)),int(profile.get('diatonic_transposition',0))
    state=measure.attributes.get('notation_transpose',{})
    target=state.get('staff',{}).get(str(staff),state)
    return q(target.get('chromatic',0)),int(target.get('diatonic',0))


def to_concert_pitch(score: Score):
    """Copy a legacy written-pitch score into concert coordinates for editing.

    Original written transpositions remain explicit *display* metadata, including
    staff/measure changes. The exporter can therefore show correct transposed
    parts after editing while validators and the editor operate in concert pitch.
    No MIDI/channel/profile guess is needed to identify the imported instrument.
    """
    import xml.etree.ElementTree as ET
    out=deepcopy(score);out.source_xml=None
    parts={p.id:p for p in out.parts}
    was_written={p.id:(p.metadata.get('pitch_representation')=='written' or
        any(e.part==p.id and (e.provenance.get('written') is True or q(e.provenance.get('sounding_transposition',0))!=0)
            for e in out.events)) for p in out.parts}
    if not any(was_written.values()):
        return out
    for part in out.parts:
        chromatic=q(0);diatonic=0;staff_states={}
        for measure in part.measures:
            raw=measure.attributes.get('xml')
            attrs=ET.fromstring(raw) if raw else ET.Element('attributes')
            for trans in attrs.findall('transpose'):
                octave=int(trans.findtext('octave-change','0'))
                chrom=q(trans.findtext('chromatic','0'))+12*octave
                dia_text=trans.findtext('diatonic')
                # Common chromatic-only encodings omit diatonic; choose a
                # conventional signed interval explicitly, only for spelling.
                inferred={0:0,1:1,2:1,3:2,4:2,5:3,6:4,7:4,8:5,9:5,10:6,11:6}
                if dia_text is None:
                    sign=-1 if chrom<0 else 1;whole=int(abs(chrom))
                    dia=sign*((whole//12)*7+inferred[whole%12])
                else:dia=int(dia_text)+7*octave
                state=dict(chromatic=str(chrom),diatonic=dia)
                if trans.get('number'):staff_states[trans.get('number')]=state
                else:chromatic=chrom;diatonic=dia;staff_states={}
            if was_written[part.id]:
                # Event provenance is authoritative for old saved IR whose raw
                # attributes were unavailable. Diatonic fallback affects spelling.
                observed=[e for e in out.events if e.part==part.id and e.measure==measure.index]
                if not raw and observed and not staff_states:
                    value=q(observed[0].provenance.get('sounding_transposition',chromatic))
                    if value!=chromatic:
                        chromatic=value
                        sign=-1 if value<0 else 1;whole=int(abs(value))
                        diatonic=sign*((whole//12)*7+{0:0,1:1,2:1,3:2,4:2,5:3,6:4,7:4,8:5,9:5,10:6,11:6}[whole%12])
                measure.attributes['notation_transpose']=dict(chromatic=str(chromatic),diatonic=diatonic,staff=deepcopy(staff_states))
                for child in list(attrs):
                    if child.tag in ('transpose','key'):attrs.remove(child)
                measure.attributes['xml']=ET.tostring(attrs,encoding='unicode')
        if was_written[part.id]:part.metadata['pitch_representation']='concert'
    for event in out.events:
        if not was_written.get(event.part):continue
        part=parts.get(event.part)
        measure=next((m for m in part.measures if m.index==event.measure),None) if part else None
        display_chrom,display_dia=notation_transposition(part,measure,event.staff) if part and measure else (q(0),0)
        offset=q(event.provenance.pop('sounding_transposition',0))
        if offset:
            dia=display_dia if display_chrom==offset else 0
            event.pitches=[written_pitch(p,-offset,-dia) if dia else Pitch.from_midi(p.midi+offset) for p in event.pitches]
        event.provenance['written']=False
    keys=[]
    for key in out.key_signatures:
        applicable=[p for p in out.parts if key.get('part') in (None,p.id)]
        for part in applicable:
            entry=deepcopy(key);entry['part']=part.id
            if was_written[part.id]:
                measure=next((m for m in reversed(part.measures) if m.onset<=q(key.get('onset',0))),part.measures[0] if part.measures else None)
                if measure:
                    chrom,dia=notation_transposition(part,measure,key.get('staff') or '1')
                    if entry.get('fifths') is not None and chrom.denominator==1:
                        entry['fifths']=str(int(entry['fifths'])+7*int(chrom)-12*dia)
                        entry.pop('xml',None)
                        entry['pitch_representation']='concert'
                    else:
                        # Preserve nontraditional signatures as written symbols;
                        # do not invent a tonal equivalent for a custom collection.
                        entry['pitch_representation']='written'
            keys.append(entry)
    out.key_signatures=keys
    return out


def midi_event_fingerprint(midi_file):
    """Bind optional PCM IR to the actual, externally editable MIDI event stream."""
    tracks=[]
    for track in midi_file.tracks:
        at=0;events=[]
        for message in track:
            at+=message.time
            if message.type=='end_of_track':continue
            if message.type=='sequencer_specific' and bytes(message.data).startswith(MIDI_IR_PREFIX):continue
            data=message.dict();data.pop('time',None)
            events.append([at,data])
        tracks.append(events)
    return digest(dict(type=midi_file.type,ticks=midi_file.ticks_per_beat,tracks=tracks))


def validate(score: Score):
    issues = []
    ids, parts = set(), {p.id:p for p in score.parts}
    for e in score.events:
        if e.id in ids:
            issues.append(dict(code="DUPLICATE_EVENT_ID", event=e.id))
        ids.add(e.id)
        if e.duration < 0 or e.onset < 0:
            issues.append(dict(code="NEGATIVE_TIME", event=e.id))
        if e.part not in parts:
            issues.append(dict(code="UNKNOWN_PART", event=e.id))
        if e.duration == 0 and not e.expression.get("grace"):
            issues.append(dict(code="ZERO_DURATION", event=e.id))
        for p in e.pitches:
            if not 0 <= p.midi <= 127:
                issues.append(dict(code="PITCH_RANGE", event=e.id))
        part = parts.get(e.part)
        if part and not any(m.index==e.measure and m.onset<=e.onset<m.onset+m.duration
                            for m in part.measures):
            issues.append(dict(code="MEASURE_POSITION", event=e.id))
    return issues


def melodic_lines(score: Score):
    """Not a reduction of the score: separate each explicit voice and chord rank.

    MusicXML chord ranks are descriptive projections, not claimed independent voices.
    Tied continuations do not become repeated melodic attacks.
    """
    lines = defaultdict(list)
    tied = {}
    for e in sorted(score.events, key=lambda e:(e.onset, e.id)):
        for i, p in enumerate(sorted(e.pitches, key=lambda p:p.midi)):
            original_i = e.pitches.index(p)
            key = f"{e.part}:{e.staff}:{e.voice}:{i}"
            ties = e.ties[original_i] if original_i < len(e.ties) else []
            tie_key = (e.part,e.staff,e.voice,str(p.midi))
            if 'stop' in ties and tie_key in tied:
                previous = tied[tie_key]
                if previous['onset']+previous['duration']==e.onset:
                    previous['duration']+=e.duration
                    previous.setdefault('tied_events',[]).append(e.id)
                    if 'start' not in ties:tied.pop(tie_key,None)
                    continue
            item=dict(event=e.id, pitch=int(p.midi), onset=e.onset,duration=e.duration,measure=e.measure)
            lines[key].append(item)
            if 'start' in ties:tied[tie_key]=item
    return dict(lines)


def excerpt(score: Score, first: int, last: int, part_id: str | None = None):
    """Select inclusive measure indices; all voices survive, timing is rebased."""
    if first < 0 or last < first:
        raise ValueError("Seleção de compassos inválida")
    out = deepcopy(score)
    out.source_xml = None
    out.parts = [p for p in out.parts if part_id is None or p.id == part_id]
    selected = [m for p in out.parts for m in p.measures if first <= m.index <= last]
    if not selected:
        raise ValueError("Seleção vazia")
    start = min(m.onset for m in selected)
    end = max(m.onset+m.duration for m in selected)
    part_ids = {p.id for p in out.parts}
    out.events = [e for e in out.events if e.part in part_ids and e.onset < end and
                  (e.end > start or (e.duration==0 and e.onset>=start))]
    # Only sever ties that actually cross a selection boundary. Internal chains
    # preserve their exact attack durations, including intermediate stop+start.
    starts, stops = set(), set()
    for e in out.events:
        for i,p in enumerate(e.pitches):
            ties=e.ties[i] if i<len(e.ties) else []
            key=(e.part,e.staff,e.voice,str(p.midi))
            if 'start' in ties and e.end<=end:starts.add((*key,e.end))
            if 'stop' in ties and e.onset>=start:stops.add((*key,e.onset))
    for e in out.events:
        retained=[]
        for i,p in enumerate(e.pitches):
            ties=e.ties[i] if i<len(e.ties) else []
            key=(e.part,e.staff,e.voice,str(p.midi))
            retained.append([t for t in ties if
                (t=='start' and e.end<=end and (*key,e.end) in stops) or
                (t=='stop' and e.onset>=start and (*key,e.onset) in starts)])
        begin = max(e.onset, start)
        e.duration = min(e.end, end)-begin
        e.onset = begin-start
        e.measure = max(first, e.measure)-first
        e.ties = retained
    for p in out.parts:
        # MusicXML attributes are stateful. Carry the active clefs/transposition
        # into the first selected measure so an excerpt still sounds correctly.
        import xml.etree.ElementTree as ET
        inherited={}
        for old_measure in p.measures:
            if old_measure.index>first:break
            if old_measure.attributes.get('xml'):
                for child in ET.fromstring(old_measure.attributes['xml']):
                    if child.tag not in ('divisions','key','time'):
                        inherited[(child.tag,child.get('number'))]=deepcopy(child)
        p.measures = [m for m in p.measures if first <= m.index <= last]
        if p.measures and inherited:
            current=ET.fromstring(p.measures[0].attributes['xml']) if p.measures[0].attributes.get('xml') else ET.Element('attributes')
            present={(child.tag,child.get('number')) for child in current}
            for key,child in inherited.items():
                if key not in present:current.append(child)
            p.measures[0].attributes['xml']=ET.tostring(current,encoding='unicode')
        for m in p.measures:
            m.onset -= start
            m.index -= first
            m.number = str(m.index+1)
    active = [t for t in score.tempo_map if q(t['onset']) <= start]
    out.tempo_map = [dict(active[-1] if active else (score.tempo_map[0] if score.tempo_map else dict(bpm=96,source='default')), onset="0")]
    out.tempo_map += [dict(t,onset=str(q(t['onset'])-start)) for t in score.tempo_map if start < q(t['onset']) < end]
    def selected_map(values, identity):
        active={}
        for value in sorted(values,key=lambda v:q(v.get('onset',0))):
            if value.get('part') is not None and value['part'] not in part_ids:continue
            if q(value.get('onset',0))<=start:active[identity(value)]=value
        return [dict(deepcopy(v),onset='0') for v in active.values()]+[
            dict(deepcopy(v),onset=str(q(v.get('onset',0))-start)) for v in values
            if start<q(v.get('onset',0))<end and (v.get('part') is None or v['part'] in part_ids)]
    out.key_signatures=selected_map(score.key_signatures,lambda v:(v.get('part'),v.get('staff')))
    out.controls=selected_map(score.controls,lambda v:(v.get('track'),v.get('part'),
        v.get('message',{}).get('channel'),v.get('message',{}).get('type'),v.get('message',{}).get('control')))
    out.annotations={k:deepcopy(v) for k,v in score.annotations.items() if k in ('modal','tags')}
    if score.annotations.get('notated_harmony'):
        out.annotations['notated_harmony']=[dict(deepcopy(v),onset=str(q(v['onset'])-start),measure=v['measure']-first)
            for v in score.annotations['notated_harmony'] if v.get('part') in part_ids and start<=q(v['onset'])<end]
    out.provenance = dict(source_score=score.content_id, selection=[first,last], format="selection")
    out.title = f"{score.title} · c. {first+1}–{last+1}"
    return out
