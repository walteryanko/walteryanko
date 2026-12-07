from __future__ import annotations

from collections import Counter, defaultdict
from copy import deepcopy
from typing import Dict, Iterable, List, Sequence, Tuple
import math

ROLE_GATES = {
    "lead": 0.60,
    "bass": 0.45,
    "harmony": 0.50,
    "rhythm": 0.45,
    "texture": 0.30,
}


def _confidence(song: Dict, role: str) -> float:
    try:
        return float((song.get("role_confidence") or {}).get(role, 0.0))
    except Exception:
        return 0.0


def _accepted(song: Dict, role: str) -> bool:
    mode = str(song.get("role_mode", "mix"))
    if mode == "mix" and role not in (song.get("role_confidence") or {}):
        return True
    return _confidence(song, role) >= ROLE_GATES[role]


def _support_score(count: int, support: int, denominator: int) -> float:
    denominator = max(1, int(denominator))
    support_ratio = min(1.0, float(support) / denominator)
    recurrence = min(1.0, float(count) / max(1.0, float(support) * 3.0))
    return round(0.78 * support_ratio + 0.22 * recurrence, 4)


def _sequence_library(
    counts: Counter,
    support: Dict[Tuple, set],
    denominator: int,
    limit: int = 96,
) -> List[Dict]:
    ranked = []
    for sequence, count in counts.items():
        songs = len(support.get(sequence, set()))
        score = _support_score(int(count), songs, denominator)
        ranked.append((score, songs, int(count), sequence))
    ranked.sort(reverse=True)

    return [
        {
            "sequence": list(sequence),
            "count": count,
            "song_support": songs,
            "support_ratio": round(songs / max(1, denominator), 4),
            "fingerprint_score": score,
        }
        for score, songs, count, sequence in ranked[:limit]
    ]


def _value_library(
    counts: Counter,
    support: Dict,
    denominator: int,
    limit: int = 32,
    value_key: str = "value",
) -> List[Dict]:
    ranked = []
    for value, count in counts.items():
        songs = len(support.get(value, set()))
        score = _support_score(int(count), songs, denominator)
        ranked.append((score, songs, int(count), value))
    ranked.sort(reverse=True)

    return [
        {
            value_key: value,
            "count": count,
            "song_support": songs,
            "support_ratio": round(songs / max(1, denominator), 4),
            "fingerprint_score": score,
        }
        for score, songs, count, value in ranked[:limit]
    ]


def _split_phrases(events: Sequence[Dict], tempo_bpm: float) -> List[List[Dict]]:
    events = sorted(events, key=lambda e: float(e.get("start_s", 0.0)))
    if not events:
        return []

    beat_s = 60.0 / max(float(tempo_bpm), 1.0)
    gap_threshold = max(0.32, beat_s * 0.75)
    phrases: List[List[Dict]] = []
    current = [events[0]]

    for event in events[1:]:
        prev = current[-1]
        prev_end = float(prev.get("start_s", 0.0)) + float(prev.get("duration_s", 0.0))
        gap = float(event.get("start_s", 0.0)) - prev_end
        if gap > gap_threshold or len(current) >= 32:
            if len(current) >= 3:
                phrases.append(current)
            current = [event]
        else:
            current.append(event)

    if len(current) >= 3:
        phrases.append(current)
    return phrases


def _contour_signature(phrase: Sequence[Dict]) -> Tuple[str, ...]:
    if len(phrase) < 3:
        return tuple()

    notes = [int(e.get("midi", 60)) for e in phrase]
    sample_count = min(5, len(notes))
    indices = [
        int(round(i * (len(notes) - 1) / max(1, sample_count - 1)))
        for i in range(sample_count)
    ]
    sampled = [notes[i] for i in indices]

    contour: List[str] = []
    for a, b in zip(sampled, sampled[1:]):
        diff = b - a
        if diff >= 2:
            contour.append("U")
        elif diff <= -2:
            contour.append("D")
        else:
            contour.append("S")
    return tuple(contour)


def _peak_position(phrase: Sequence[Dict]) -> str:
    if not phrase:
        return "mid"
    notes = [int(e.get("midi", 60)) for e in phrase]
    index = max(range(len(notes)), key=lambda i: notes[i])
    ratio = index / max(1, len(notes) - 1)
    if ratio < 0.34:
        return "early"
    if ratio > 0.66:
        return "late"
    return "mid"


def _chord_timeline(song: Dict) -> List[Tuple[float, float, int]]:
    timeline = []
    cursor = 0.0
    for event in song.get("chord_events") or []:
        try:
            rel = str(event.get("relative", "0:maj"))
            root = int(rel.split(":")[0]) % 12
            duration = max(0.01, float(event.get("duration_beats", 4.0)))
        except Exception:
            continue
        timeline.append((cursor, cursor + duration, root))
        cursor += duration
    return timeline


def _chord_root_at(timeline: Sequence[Tuple[float, float, int]], beat: float) -> int | None:
    for start, end, root in timeline:
        if start <= beat < end:
            return root
    if timeline:
        return timeline[-1][2]
    return None


def _top_steps(raw: Dict, max_steps: int, floor_ratio: float = 0.42) -> Tuple[int, ...]:
    parsed = []
    for key, value in (raw or {}).items():
        try:
            parsed.append((int(key) % 16, float(value)))
        except Exception:
            continue
    if not parsed:
        return tuple()

    peak = max(v for _, v in parsed)
    chosen = [
        (step, value)
        for step, value in parsed
        if value >= peak * floor_ratio
    ]
    chosen.sort(key=lambda x: (-x[1], x[0]))
    return tuple(sorted(step for step, _ in chosen[:max_steps]))


def _groove_signature(song: Dict) -> Tuple[Tuple[int, ...], Tuple[int, ...], Tuple[int, ...]]:
    rhythm = song.get("rhythm_pattern") or {}
    return (
        _top_steps(rhythm.get("kick") or {}, 5, 0.40),
        _top_steps(rhythm.get("snare") or {}, 4, 0.40),
        _top_steps(rhythm.get("hat") or {}, 8, 0.36),
    )


def _texture_signature(song: Dict) -> Tuple[int, ...]:
    texture = song.get("texture_pattern") or {}
    return _top_steps(texture.get("pulse_steps") or {}, 8, 0.38)


def _motif_fingerprint(model: Dict, denominator: int) -> List[Dict]:
    motifs = (
        model.get("lead_dna", {}).get("motifs")
        or model.get("melody_dna", {}).get("motifs")
        or []
    )
    ranked = []
    for motif in motifs:
        support = int(motif.get("song_support", 0))
        count = int(motif.get("count", 0))
        score = _support_score(count, support, denominator)
        item = dict(motif)
        item["support_ratio"] = round(support / max(1, denominator), 4)
        item["fingerprint_score"] = score
        ranked.append(item)
    ranked.sort(
        key=lambda x: (
            float(x.get("fingerprint_score", 0.0)),
            int(x.get("song_support", 0)),
            int(x.get("count", 0)),
        ),
        reverse=True,
    )
    return ranked[:96]


def build_fingerprint(model: Dict) -> Dict:
    songs = [s for s in (model.get("songs") or []) if isinstance(s, dict)]
    song_count = max(1, len(songs))

    progression_counts = {3: Counter(), 4: Counter(), 5: Counter()}
    progression_support = {3: defaultdict(set), 4: defaultdict(set), 5: defaultdict(set)}
    cadence_counts = Counter()
    cadence_support = defaultdict(set)

    contour_counts = Counter()
    contour_support = defaultdict(set)
    start_degree_counts = Counter()
    start_degree_support = defaultdict(set)
    end_degree_counts = Counter()
    end_degree_support = defaultdict(set)
    peak_counts = Counter()
    peak_support = defaultdict(set)
    lead_chord_role_counts = Counter()
    lead_chord_role_support = defaultdict(set)

    bass_chord_role_counts = Counter()
    bass_chord_role_support = defaultdict(set)

    groove_counts = Counter()
    groove_support = defaultdict(set)
    texture_counts = Counter()
    texture_support = defaultdict(set)
    form_counts = Counter()
    form_support = defaultdict(set)

    accepted_counts = Counter()

    for index, song in enumerate(songs):
        title = str(song.get("title") or f"song-{index}")
        song_id = f"{index}:{title}"
        tonic_pc = int(song.get("tonic_pc", 0)) % 12
        tempo = float(song.get("tempo_bpm", 120.0))
        beat_s = 60.0 / max(tempo, 1.0)

        if _accepted(song, "harmony"):
            accepted_counts["harmony"] += 1
            seq = tuple(str(x) for x in (song.get("relative_chords") or []))
            for n in (3, 4, 5):
                for i in range(max(0, len(seq) - n + 1)):
                    pattern = tuple(seq[i : i + n])
                    progression_counts[n][pattern] += 1
                    progression_support[n][pattern].add(song_id)
            if len(seq) >= 2:
                cadence = tuple(seq[-min(4, len(seq)) :])
                cadence_counts[cadence] += 1
                cadence_support[cadence].add(song_id)

        timeline = _chord_timeline(song)

        if _accepted(song, "lead"):
            accepted_counts["lead"] += 1
            melody = song.get("melody_events") or []
            phrases = _split_phrases(melody, tempo)
            for phrase in phrases:
                contour = _contour_signature(phrase)
                if contour:
                    contour_counts[contour] += 1
                    contour_support[contour].add(song_id)

                start_degree = (int(phrase[0].get("midi", 60)) - tonic_pc) % 12
                end_degree = (int(phrase[-1].get("midi", 60)) - tonic_pc) % 12
                start_degree_counts[start_degree] += 1
                start_degree_support[start_degree].add(song_id)
                end_degree_counts[end_degree] += 1
                end_degree_support[end_degree].add(song_id)

                peak = _peak_position(phrase)
                peak_counts[peak] += 1
                peak_support[peak].add(song_id)

            for event in melody:
                beat = float(event.get("start_s", 0.0)) / beat_s
                chord_root_rel = _chord_root_at(timeline, beat)
                if chord_root_rel is None:
                    continue
                note_rel = (int(event.get("midi", 60)) - tonic_pc) % 12
                chord_role = (note_rel - chord_root_rel) % 12
                lead_chord_role_counts[chord_role] += 1
                lead_chord_role_support[chord_role].add(song_id)

        if _accepted(song, "bass"):
            accepted_counts["bass"] += 1
            for event in song.get("bass_events") or []:
                beat = float(event.get("start_s", 0.0)) / beat_s
                chord_root_rel = _chord_root_at(timeline, beat)
                if chord_root_rel is None:
                    continue
                note_rel = (int(event.get("midi", 40)) - tonic_pc) % 12
                chord_role = (note_rel - chord_root_rel) % 12
                bass_chord_role_counts[chord_role] += 1
                bass_chord_role_support[chord_role].add(song_id)

        if _accepted(song, "rhythm"):
            accepted_counts["rhythm"] += 1
            signature = _groove_signature(song)
            if any(signature):
                groove_counts[signature] += 1
                groove_support[signature].add(song_id)

        if _accepted(song, "texture"):
            accepted_counts["texture"] += 1
            signature = _texture_signature(song)
            if signature:
                texture_counts[signature] += 1
                texture_support[signature].add(song_id)

        form = tuple(int(x) for x in (song.get("section_bars") or []) if int(x) > 0)
        if form:
            form_counts[form] += 1
            form_support[form].add(song_id)

    harmony_den = max(1, accepted_counts["harmony"])
    lead_den = max(1, accepted_counts["lead"])
    bass_den = max(1, accepted_counts["bass"])
    rhythm_den = max(1, accepted_counts["rhythm"])
    texture_den = max(1, accepted_counts["texture"])

    groove_items = []
    for signature, count in groove_counts.items():
        support = len(groove_support[signature])
        score = _support_score(count, support, rhythm_den)
        kick, snare, hat = signature
        groove_items.append(
            {
                "kick": list(kick),
                "snare": list(snare),
                "hat": list(hat),
                "count": int(count),
                "song_support": support,
                "support_ratio": round(support / rhythm_den, 4),
                "fingerprint_score": score,
            }
        )
    groove_items.sort(
        key=lambda x: (
            x["fingerprint_score"],
            x["song_support"],
            x["count"],
        ),
        reverse=True,
    )

    texture_items = []
    for signature, count in texture_counts.items():
        support = len(texture_support[signature])
        texture_items.append(
            {
                "steps": list(signature),
                "count": int(count),
                "song_support": support,
                "support_ratio": round(support / texture_den, 4),
                "fingerprint_score": _support_score(count, support, texture_den),
            }
        )
    texture_items.sort(
        key=lambda x: (
            x["fingerprint_score"],
            x["song_support"],
            x["count"],
        ),
        reverse=True,
    )

    fingerprint = {
        "version": "0.4",
        "catalog_song_count": len(songs),
        "accepted_songs": {
            role: int(accepted_counts[role])
            for role in ("lead", "bass", "harmony", "rhythm", "texture")
        },
        "harmony": {
            "progressions_3": _sequence_library(
                progression_counts[3], progression_support[3], harmony_den, 80
            ),
            "progressions_4": _sequence_library(
                progression_counts[4], progression_support[4], harmony_den, 80
            ),
            "progressions_5": _sequence_library(
                progression_counts[5], progression_support[5], harmony_den, 60
            ),
            "cadences": _sequence_library(
                cadence_counts, cadence_support, harmony_den, 48
            ),
        },
        "lead": {
            "motifs": _motif_fingerprint(model, lead_den),
            "phrase_contours": _sequence_library(
                contour_counts, contour_support, lead_den, 32
            ),
            "start_degrees": _value_library(
                start_degree_counts, start_degree_support, lead_den, 12, "degree"
            ),
            "end_degrees": _value_library(
                end_degree_counts, end_degree_support, lead_den, 12, "degree"
            ),
            "peak_positions": _value_library(
                peak_counts, peak_support, lead_den, 8, "position"
            ),
            "chord_roles": _value_library(
                lead_chord_role_counts,
                lead_chord_role_support,
                lead_den,
                12,
                "interval_pc",
            ),
        },
        "bass": {
            "chord_roles": _value_library(
                bass_chord_role_counts,
                bass_chord_role_support,
                bass_den,
                12,
                "interval_pc",
            ),
        },
        "rhythm": {
            "groove_signatures": groove_items[:48],
        },
        "texture": {
            "pulse_signatures": texture_items[:48],
        },
        "form": {
            "section_sequences": _sequence_library(
                form_counts, form_support, song_count, 32
            ),
        },
    }

    libraries = [
        fingerprint["harmony"]["progressions_4"],
        fingerprint["lead"]["phrase_contours"],
        fingerprint["rhythm"]["groove_signatures"],
        fingerprint["form"]["section_sequences"],
    ]
    top_scores = [
        float(items[0].get("fingerprint_score", 0.0))
        for items in libraries
        if items
    ]
    fingerprint["summary"] = {
        "fingerprint_recurrence": round(
            sum(top_scores) / max(1, len(top_scores)),
            4,
        ),
        "recommended_strength": 0.88 if len(songs) >= 24 else 0.82,
        "note": (
            "Fingerprint score measures recurrence across this personal catalog. "
            "It is not a claim of uniqueness versus all music."
        ),
    }
    return fingerprint


def upgrade_model_to_v04(model: Dict) -> Dict:
    if not isinstance(model, dict):
        raise TypeError("PCM model must be a dict")

    schema = str(model.get("schema", ""))
    if schema == "pcm-style-v0.4" and model.get("fingerprint_dna"):
        return model

    if not model.get("songs"):
        raise ValueError(
            "This model has no embedded song features, so the Personal Fingerprint "
            "cannot be created without re-analysis."
        )

    upgraded = deepcopy(model)
    upgraded["schema"] = "pcm-style-v0.4"
    upgraded["fingerprint_dna"] = build_fingerprint(upgraded)
    upgraded["fingerprint_upgrade"] = {
        "source_schema": schema or "unknown",
        "audio_reanalysis_required": False,
    }
    return upgraded
