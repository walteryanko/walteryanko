from __future__ import annotations

from pathlib import Path
from typing import Dict, List, Tuple
import random

from mido import Message, MetaMessage, MidiFile, MidiTrack, bpm2tempo

NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
NAME_TO_PC = {n: i for i, n in enumerate(NOTE_NAMES)}


def _weighted_choice(counter: Dict, rng: random.Random, fallback):
    if not counter:
        return fallback
    items = list(counter.items())
    weights = [max(0.0, float(w)) for _, w in items]
    total = sum(weights)
    if total <= 0:
        return fallback
    x = rng.uniform(0.0, total)
    acc = 0.0
    for (item, _), weight in zip(items, weights):
        acc += weight
        if x <= acc:
            return item
    return items[-1][0]


def _weighted_library_choice(items: List[Dict], rng: random.Random):
    if not items:
        return None
    weights = [
        max(1.0, float(item.get("count", 1)) + 2.0 * float(item.get("song_support", 0)))
        for item in items
    ]
    total = sum(weights)
    x = rng.uniform(0.0, total)
    acc = 0.0
    for item, weight in zip(items, weights):
        acc += weight
        if x <= acc:
            return item
    return items[-1]


def _fingerprint_library_choice(
    items: List[Dict],
    rng: random.Random,
    strength: float,
):
    if not items:
        return None
    strength = max(0.0, min(1.0, float(strength)))
    weights = []
    for item in items:
        base = max(
            1.0,
            float(item.get("count", 1))
            + 2.5 * float(item.get("song_support", 0)),
        )
        score = max(0.0, min(1.0, float(item.get("fingerprint_score", 0.0))))
        weights.append(base * (1.0 + strength * 10.0 * score * score))

    total = sum(weights)
    x = rng.uniform(0.0, total)
    acc = 0.0
    for item, weight in zip(items, weights):
        acc += weight
        if x <= acc:
            return item
    return items[-1]


def _fingerprint_degree(
    model: Dict,
    kind: str,
    rng: random.Random,
    strength: float,
) -> int | None:
    items = (
        model.get("fingerprint_dna", {})
        .get("lead", {})
        .get(kind, [])
    )
    item = _fingerprint_library_choice(items, rng, strength)
    if not item:
        return None
    try:
        return int(item.get("degree")) % 12
    except Exception:
        return None


def _fingerprint_contour(
    model: Dict,
    rng: random.Random,
    strength: float,
) -> List[str]:
    items = (
        model.get("fingerprint_dna", {})
        .get("lead", {})
        .get("phrase_contours", [])
    )
    item = _fingerprint_library_choice(items, rng, strength)
    if not item:
        return []
    return [str(x) for x in item.get("sequence", []) if str(x) in ("U", "D", "S")]


def _fingerprint_chord_role(
    model: Dict,
    role: str,
    rng: random.Random,
    strength: float,
) -> int | None:
    items = (
        model.get("fingerprint_dna", {})
        .get(role, {})
        .get("chord_roles", [])
    )
    item = _fingerprint_library_choice(items, rng, strength)
    if not item:
        return None
    try:
        return int(item.get("interval_pc")) % 12
    except Exception:
        return None


def _numeric_choice(counter: Dict[str, int], rng: random.Random, fallback: float) -> float:
    raw = _weighted_choice(counter, rng, str(fallback))
    try:
        return float(raw)
    except Exception:
        return float(fallback)


def _choose_key_mode(model: Dict, key: str, mode: str, rng: random.Random) -> tuple[str, str]:
    key = (key or "AUTO").upper()
    mode = (mode or "AUTO").lower()

    distribution = model.get("key_distribution", {})
    chosen = _weighted_choice(distribution, rng, "C major")
    try:
        learned_key, learned_mode = str(chosen).rsplit(" ", 1)
    except ValueError:
        learned_key, learned_mode = "C", "major"

    if key == "AUTO":
        key = learned_key if learned_key in NAME_TO_PC else "C"
    if mode == "auto":
        mode = learned_mode if learned_mode in ("major", "minor") else "major"

    if key not in NAME_TO_PC:
        key = "C"
    if mode not in ("major", "minor"):
        mode = "major"
    return key, mode


def _scale_pcs(tonic_pc: int, mode: str) -> set[int]:
    rel = {0, 2, 4, 5, 7, 9, 11} if mode == "major" else {0, 2, 3, 5, 7, 8, 10}
    return {(tonic_pc + x) % 12 for x in rel}


def _parse_relative_chord(rel: str, tonic_pc: int) -> tuple[int, str]:
    try:
        root_s, quality = rel.split(":")
        root_pc = (tonic_pc + int(root_s)) % 12
        quality = "min" if quality == "min" else "maj"
        return root_pc, quality
    except Exception:
        return tonic_pc, "maj"


def _chord_pcs(rel: str, tonic_pc: int) -> set[int]:
    root_pc, quality = _parse_relative_chord(rel, tonic_pc)
    third = 3 if quality == "min" else 4
    return {root_pc, (root_pc + third) % 12, (root_pc + 7) % 12}


def _nearest_pitch_with_pc(target: int, pcs: set[int], low: int, high: int) -> int:
    candidates = [n for n in range(low, high + 1) if n % 12 in pcs]
    if not candidates:
        return max(low, min(high, target))
    return min(candidates, key=lambda n: abs(n - target))


def _snap_to_scale(note: int, scale_pcs: set[int], low: int, high: int) -> int:
    note = max(low, min(high, note))
    if note % 12 in scale_pcs:
        return note
    return _nearest_pitch_with_pc(note, scale_pcs, low, high)


def _voice_chord(rel: str, tonic_pc: int, previous_center: float | None = None) -> List[int]:
    root_pc, quality = _parse_relative_chord(rel, tonic_pc)
    intervals = [0, 3, 7] if quality == "min" else [0, 4, 7]

    voicings: List[List[int]] = []
    for octave_root in (43, 48, 55):
        root = octave_root + ((root_pc - octave_root) % 12)
        triad = [root + i for i in intervals]
        voicings.append(triad)
        voicings.append([triad[1], triad[2], triad[0] + 12])
        voicings.append([triad[2], triad[0] + 12, triad[1] + 12])

    target = 55.0 if previous_center is None else previous_center
    return min(voicings, key=lambda chord: abs(sum(chord) / len(chord) - target))


def _sample_duration_for_chord(model: Dict, chord: str, rng: random.Random) -> float:
    harmony = model.get("harmony_dna", {})
    by_chord = harmony.get("chord_duration_counts", {}).get(chord, {})
    global_counts = harmony.get("global_chord_duration_counts", {})
    duration = _numeric_choice(by_chord or global_counts, rng, 4.0)
    return max(0.5, min(16.0, duration))


def _sample_cadence(model: Dict, rng: random.Random) -> List[str]:
    cadences = model.get("harmony_dna", {}).get("cadences", [])
    item = _weighted_library_choice(cadences, rng)
    if not item:
        return []
    return [str(x) for x in item.get("sequence", [])]


def _is_psytrance(model: Dict) -> bool:
    profile = str(
        model.get("style_profile")
        or model.get("style_dna", {}).get("profile")
        or ""
    ).lower()
    return profile == "psytrance"


def _diatonic_relative_chords(mode: str) -> List[str]:
    if str(mode).lower() == "minor":
        return [
            "0:min",
            "3:maj",
            "5:min",
            "7:min",
            "8:maj",
            "10:maj",
        ]
    return [
        "0:maj",
        "2:min",
        "4:min",
        "5:maj",
        "7:maj",
        "9:min",
    ]


def _weighted_dict_filtered(
    source: Dict[str, int],
    allowed: set[str],
) -> Dict[str, int]:
    out = {}
    for key, value in (source or {}).items():
        if str(key) in allowed:
            try:
                out[str(key)] = max(1, int(value))
            except Exception:
                continue
    return out


def _top_pattern_steps(
    counter: Dict[str, int],
    fallback: List[int],
    max_steps: int,
    relative_floor: float = 0.34,
) -> List[int]:
    values = []
    for key, value in (counter or {}).items():
        try:
            values.append((int(key) % 16, float(value)))
        except Exception:
            continue
    if not values:
        return sorted(set(int(x) % 16 for x in fallback))[:max_steps]

    peak = max(v for _, v in values)
    chosen = [
        (step, value)
        for step, value in values
        if value >= peak * relative_floor
    ]
    chosen.sort(key=lambda x: (-x[1], x[0]))
    return sorted({step for step, _ in chosen[:max_steps]})


def _apply_tonal_lock(
    events: List[Dict],
    tonic_pc: int,
    mode: str,
    strength: float,
    low: int,
    high: int,
    rng: random.Random,
) -> List[Dict]:
    strength = max(0.0, min(1.0, float(strength)))
    scale_pcs = _scale_pcs(tonic_pc, mode)
    for event in events:
        try:
            note = int(event["note"])
        except Exception:
            continue
        if note % 12 not in scale_pcs and rng.random() < strength:
            event["note"] = int(
                _snap_to_scale(note, scale_pcs, low, high)
            )
    return events


def _apply_tonal_contract(events: List[Dict], contract: Dict, low: int, high: int,
                          strength: float, rng: random.Random) -> List[Dict]:
    scale = set(contract["allowed_pitch_classes"])
    observed = set(contract["observed_chromatic_pitch_classes"])
    allowance = min(1. - strength, contract["chromatic_allowance"])
    for event in events:
        note = int(event["note"])
        if note % 12 not in scale:
            if note % 12 not in observed or rng.random() >= allowance:
                event["note"] = _snap_to_scale(note, scale, low, high)
    return events


def generate_harmony(
    model: Dict,
    bars: int,
    rng: random.Random,
    fingerprint_strength: float = 0.0,
    key: str | None = None,
    mode: str | None = None,
    tonal_lock_strength: float = 1.0,
) -> List[Dict]:
    total_beats = max(4.0, float(bars) * 4.0)
    fingerprint_strength = max(0.0, min(1.0, float(fingerprint_strength)))

    if _is_psytrance(model) and key in NAME_TO_PC and mode in ("major", "minor"):
        allowed_list = _diatonic_relative_chords(mode)
        allowed = set(allowed_list)
        counts = _weighted_dict_filtered(
            model.get("chord_counts", {}),
            allowed,
        )
        if not counts:
            counts = {rel: 1 for rel in allowed_list}

        tonic_rel = "0:min" if mode == "minor" else "0:maj"
        stability = float(
            model.get("tonal_field_dna", {})
            .get("stability_mean", 0.78)
        )
        stability = max(0.0, min(1.0, stability))

        fp_progressions = (
            model.get("fingerprint_dna", {})
            .get("harmony", {})
            .get("progressions_4", [])
        )
        fp_sequence: List[str] = []
        fp_item = _fingerprint_library_choice(
            fp_progressions,
            rng,
            fingerprint_strength,
        )
        if fp_item:
            fp_sequence = [
                str(x)
                for x in fp_item.get("sequence", [])
                if str(x) in allowed
            ]

        events: List[Dict] = []
        beat = 0.0
        current = tonic_rel
        fp_pos = 0

        while beat < total_beats - 1e-6:
            # Psytrance gets a stable tonal floor. Higher learned stability means
            # longer harmonic fields, normally 4-8 bars at a time.
            if stability >= 0.78:
                duration = rng.choice([24.0, 32.0, 32.0])
            elif stability >= 0.58:
                duration = rng.choice([16.0, 24.0, 32.0])
            else:
                duration = rng.choice([8.0, 16.0, 24.0])
            duration = min(duration, total_beats - beat)

            if events and events[-1]["relative"] == current:
                events[-1]["duration_beats"] = round(
                    float(events[-1]["duration_beats"]) + duration,
                    4,
                )
            else:
                events.append(
                    {
                        "relative": current,
                        "start_beat": round(beat, 4),
                        "duration_beats": round(duration, 4),
                    }
                )

            beat += duration
            if beat >= total_beats - 1e-6:
                break

            change_probability = max(
                0.08,
                min(
                    0.42,
                    0.30 * (1.0 - stability)
                    + 0.12 * (1.0 - fingerprint_strength)
                    + 0.08,
                ),
            )
            if rng.random() > change_probability:
                continue

            next_rel = None
            if fp_sequence and rng.random() < 0.30 + 0.55 * fingerprint_strength:
                next_rel = fp_sequence[fp_pos % len(fp_sequence)]
                fp_pos += 1

            if next_rel is None:
                next_rel = str(
                    _weighted_choice(
                        counts,
                        rng,
                        tonic_rel,
                    )
                )

            if next_rel not in allowed:
                next_rel = tonic_rel

            # Avoid gratuitous toggling. The tonic/pedal gets an extra chance.
            if rng.random() < 0.48 + 0.30 * stability:
                next_rel = tonic_rel

            current = next_rel

        if not events:
            events = [
                {
                    "relative": tonic_rel,
                    "start_beat": 0.0,
                    "duration_beats": total_beats,
                }
            ]
        return events

    starts = model.get("start_chords", {})
    transitions = model.get("chord_transitions", {})
    counts = model.get("chord_counts", {})

    fp_harmony = model.get("fingerprint_dna", {}).get("harmony", {})
    progression_library = (
        fp_harmony.get("progressions_4")
        or fp_harmony.get("progressions_3")
        or fp_harmony.get("progressions_5")
        or []
    )

    signature_item = None
    if progression_library and rng.random() < 0.20 + 0.72 * fingerprint_strength:
        signature_item = _fingerprint_library_choice(
            progression_library,
            rng,
            fingerprint_strength,
        )

    signature = (
        [str(x) for x in signature_item.get("sequence", [])]
        if signature_item
        else []
    )
    signature_pos = 0

    if signature:
        current = signature[0]
    else:
        current = str(_weighted_choice(starts or counts, rng, "0:maj"))

    cadence_library = fp_harmony.get("cadences", [])
    if cadence_library and rng.random() < 0.25 + 0.60 * fingerprint_strength:
        cadence_item = _fingerprint_library_choice(
            cadence_library,
            rng,
            fingerprint_strength,
        )
        cadence = [str(x) for x in (cadence_item or {}).get("sequence", [])]
    else:
        cadence = _sample_cadence(model, rng)

    cadence_beats = min(8.0, total_beats * 0.25) if cadence else 0.0
    body_limit = total_beats - cadence_beats

    events: List[Dict] = []
    beat = 0.0

    while beat < body_limit - 1e-6:
        duration = _sample_duration_for_chord(model, current, rng)
        duration = min(duration, body_limit - beat)
        if duration <= 0:
            break

        events.append(
            {
                "relative": current,
                "start_beat": round(beat, 4),
                "duration_beats": round(duration, 4),
            }
        )
        beat += duration

        used_signature = False
        if signature and rng.random() < 0.30 + 0.64 * fingerprint_strength:
            if current in signature:
                matching = [i for i, chord in enumerate(signature) if chord == current]
                if matching:
                    closest = min(
                        matching,
                        key=lambda i: abs(i - signature_pos),
                    )
                    signature_pos = (closest + 1) % len(signature)
                    current = signature[signature_pos]
                    used_signature = True
            elif signature_pos < len(signature):
                current = signature[signature_pos]
                signature_pos = (signature_pos + 1) % len(signature)
                used_signature = True

        if not used_signature:
            current = str(
                _weighted_choice(
                    transitions.get(current, {}) or counts,
                    rng,
                    current,
                )
            )

    if cadence:
        each = cadence_beats / max(1, len(cadence))
        for rel in cadence:
            if beat >= total_beats - 1e-6:
                break
            duration = min(each, total_beats - beat)
            events.append(
                {
                    "relative": rel,
                    "start_beat": round(beat, 4),
                    "duration_beats": round(duration, 4),
                }
            )
            beat += duration

    if not events:
        events = [
            {
                "relative": "0:maj",
                "start_beat": 0.0,
                "duration_beats": total_beats,
            }
        ]
    return events


def _active_chord(harmony: List[Dict], beat: float) -> str:
    for event in harmony:
        start = float(event["start_beat"])
        end = start + float(event["duration_beats"])
        if start <= beat < end:
            return str(event["relative"])
    return str(harmony[-1]["relative"])


def _sample_section_plan(
    model: Dict,
    bars: int,
    rng: random.Random,
    fingerprint_strength: float = 0.0,
) -> List[int]:
    fingerprint_strength = max(0.0, min(1.0, float(fingerprint_strength)))
    fp_forms = (
        model.get("fingerprint_dna", {})
        .get("form", {})
        .get("section_sequences", [])
    )

    if fp_forms and rng.random() < 0.25 + 0.68 * fingerprint_strength:
        item = _fingerprint_library_choice(
            fp_forms,
            rng,
            fingerprint_strength,
        )
        raw = [
            max(1, int(x))
            for x in (item or {}).get("sequence", [])
            if int(x) > 0
        ]
        if raw:
            remaining = max(1, int(bars))
            out: List[int] = []
            idx = 0
            while remaining > 0 and len(out) < 32:
                value = raw[idx % len(raw)]
                value = max(1, min(16, value))
                value = min(value, remaining)
                out.append(value)
                remaining -= value
                idx += 1
            if out:
                return out

    counts = model.get("form_dna", {}).get("section_bar_counts", {})
    remaining = max(1, int(bars))
    out: List[int] = []
    guard = 0

    while remaining > 0 and guard < 32:
        guard += 1
        sampled = int(round(_numeric_choice(counts, rng, 8.0)))
        sampled = max(2, min(16, sampled))
        if sampled > remaining:
            sampled = remaining
        out.append(sampled)
        remaining -= sampled

    return out or [bars]


def _arrangement_sections(section_plan: List[int], bars: int) -> List[Dict]:
    """Turn abstract section spans into a light arrangement envelope.

    Names are intentionally heuristic. They only control density/presence and do
    not claim that a detected section is literally a verse or chorus.
    """
    plan = [max(1, int(x)) for x in (section_plan or [bars])]
    total = sum(plan)
    if total != bars:
        plan[-1] = max(1, plan[-1] + (bars - total))

    n = len(plan)
    if n == 1:
        names = ["main"]
    elif n == 2:
        names = ["verse", "chorus"]
    elif n == 3:
        names = ["intro", "verse", "chorus"]
    elif n == 4:
        names = ["intro", "verse", "chorus", "outro"]
    else:
        names = ["intro"]
        for i in range(1, n - 1):
            if i == n - 2 and n >= 5:
                names.append("bridge")
            else:
                names.append("verse" if i % 2 else "chorus")
        names.append("chorus")

    intensity = {
        "intro": 0.46,
        "verse": 0.72,
        "chorus": 1.00,
        "bridge": 0.58,
        "outro": 0.64,
        "main": 0.86,
    }
    lead_presence = {
        "intro": 0.35,
        "verse": 0.78,
        "chorus": 1.00,
        "bridge": 0.62,
        "outro": 0.55,
        "main": 0.90,
    }

    sections: List[Dict] = []
    cursor_bar = 0
    for index, (length, name) in enumerate(zip(plan, names)):
        start_bar = cursor_bar
        end_bar = min(bars, cursor_bar + length)
        sections.append(
            {
                "index": index,
                "name": name,
                "start_bar": start_bar,
                "end_bar": end_bar,
                "start_beat": float(start_bar * 4),
                "end_beat": float(end_bar * 4),
                "intensity": intensity[name],
                "lead_presence": lead_presence[name],
            }
        )
        cursor_bar = end_bar
    return sections


def _section_at_beat(sections: List[Dict], beat: float) -> Dict:
    for section in sections:
        if float(section["start_beat"]) <= beat < float(section["end_beat"]):
            return section
    return sections[-1]


def _weighted_step_sample(
    probabilities: List[float],
    count: int,
    rng: random.Random,
) -> List[int]:
    """Weighted sample without replacement for 16-step groove patterns."""
    available = list(range(len(probabilities)))
    chosen: List[int] = []
    count = max(0, min(int(count), len(available)))

    while available and len(chosen) < count:
        weights = [max(0.0001, float(probabilities[i])) for i in available]
        total = sum(weights)
        x = rng.uniform(0.0, total)
        acc = 0.0
        picked = available[-1]
        for idx, weight in zip(available, weights):
            acc += weight
            if x <= acc:
                picked = idx
                break
        chosen.append(picked)
        available.remove(picked)

    return sorted(chosen)


def _learned_large_leap_rate(model: Dict) -> float:
    counts = model.get("lead_dna", {}).get("interval_counts", {}) or model.get("melody_dna", {}).get("interval_counts", {})
    total = 0.0
    large = 0.0
    for raw_interval, raw_count in counts.items():
        try:
            interval = int(float(raw_interval))
            count = max(0.0, float(raw_count))
        except Exception:
            continue
        total += count
        if abs(interval) >= 7:
            large += count
    if total <= 0:
        return 0.10
    # Source separation can still overcount octave/harmonic jumps. Preserve the
    # tendency, but damp it hard before generation.
    return max(0.04, min(0.18, (large / total) * 0.35))


def _musicalize_duration(
    duration: float,
    short_streak: int,
    ending_phrase: bool,
    rng: random.Random,
) -> float:
    duration = max(0.25, min(4.0, float(duration)))

    if duration <= 0.25:
        if short_streak >= 2 or rng.random() < 0.58:
            duration = 0.5
    elif duration < 0.5:
        duration = 0.5

    if ending_phrase:
        duration = max(duration, 0.75)
        if rng.random() < 0.35:
            duration = max(duration, 1.0)

    return duration


def _fallback_motif(model: Dict, rng: random.Random) -> Dict:
    melody = model.get("melody_dna", {})
    intervals = melody.get("interval_counts", {})
    rhythms = melody.get("rhythm_counts", {})

    ivals = [int(float(_weighted_choice(intervals, rng, "0"))) for _ in range(3)]
    durs = [max(0.125, _numeric_choice(rhythms, rng, 1.0)) for _ in range(4)]
    return {"intervals": ivals, "rhythms": durs, "count": 1, "song_support": 0}


def _choose_motif(
    model: Dict,
    rng: random.Random,
    fingerprint_strength: float = 0.0,
) -> Dict:
    fingerprint_strength = max(0.0, min(1.0, float(fingerprint_strength)))
    fp_motifs = (
        model.get("fingerprint_dna", {})
        .get("lead", {})
        .get("motifs", [])
    )
    if fp_motifs and rng.random() < 0.18 + 0.76 * fingerprint_strength:
        chosen = _fingerprint_library_choice(
            fp_motifs,
            rng,
            fingerprint_strength,
        )
        if chosen:
            return chosen

    motifs = model.get("melody_dna", {}).get("motifs", [])
    return _weighted_library_choice(motifs, rng) or _fallback_motif(model, rng)


def _mutate_motif(motif: Dict, rng: random.Random, amount: float) -> Dict:
    intervals = [int(x) for x in motif.get("intervals", [0, 2, -2])]
    rhythms = [float(x) for x in motif.get("rhythms", [1, 1, 1, 1])]
    amount = max(0.0, min(1.0, amount))

    if intervals and rng.random() < amount:
        idx = rng.randrange(len(intervals))
        intervals[idx] += rng.choice([-2, -1, 1, 2])
        intervals[idx] = max(-12, min(12, intervals[idx]))

    if rhythms and rng.random() < amount * 0.75:
        idx = rng.randrange(len(rhythms))
        rhythms[idx] *= rng.choice([0.5, 2.0])
        rhythms[idx] = max(0.125, min(4.0, rhythms[idx]))

    return {"intervals": intervals, "rhythms": rhythms}


def _sample_phrase_beats(model: Dict, rng: random.Random) -> float:
    counts = model.get("melody_dna", {}).get("phrase_beat_counts", {})
    return max(2.0, min(32.0, _numeric_choice(counts, rng, 8.0)))


def _sample_rest_beats(model: Dict, rng: random.Random) -> float:
    counts = model.get("melody_dna", {}).get("phrase_rest_counts", {})
    if not counts or rng.random() < 0.42:
        return 0.0
    return max(0.0, min(2.0, _numeric_choice(counts, rng, 0.5)))


def _range_from_model(model: Dict) -> tuple[int, int, int]:
    melody = model.get("melody_dna", {})
    center = int(round(float(melody.get("median_midi", {}).get("mean", 67.0))))
    span = int(round(float(melody.get("melodic_range", {}).get("mean", 14.0))))
    span = max(9, min(24, span))
    low = max(48, center - span // 2)
    high = min(88, center + span // 2)
    if high - low < 8:
        high = min(88, low + 8)
    return low, high, max(low, min(high, center))


def generate_melody(
    model: Dict,
    harmony: List[Dict],
    key: str,
    mode: str,
    bars: int,
    rng: random.Random,
    identity_strength: float,
    section_plan: List[int] | None = None,
    fingerprint_strength: float = 0.0,
) -> tuple[List[Dict], List[int]]:
    tonic_pc = NAME_TO_PC[key]
    scale_pcs = _scale_pcs(tonic_pc, mode)
    low, high, center = _range_from_model(model)
    total_beats = float(bars) * 4.0
    fingerprint_strength = max(0.0, min(1.0, float(fingerprint_strength)))

    section_plan = list(
        section_plan
        or _sample_section_plan(
            model,
            bars,
            rng,
            fingerprint_strength=fingerprint_strength,
        )
    )
    sections = _arrangement_sections(section_plan, bars)

    identity_strength = max(0.0, min(1.0, float(identity_strength)))
    mutation_amount = (
        0.42 * (1.0 - identity_strength)
        + 0.05
        + 0.10 * (1.0 - fingerprint_strength)
    )
    large_leap_probability = _learned_large_leap_rate(model)

    events: List[Dict] = []
    beat = 0.0
    section_index = 0
    section = sections[0]
    base_motif = _choose_motif(model, rng, fingerprint_strength)
    phrase_target = _sample_phrase_beats(model, rng)
    phrase_used = 0.0
    phrase_start = True
    phrase_note_index = 0
    phrase_contour = _fingerprint_contour(
        model,
        rng,
        fingerprint_strength,
    )
    fresh_section = True
    short_streak = 0
    pending_resolution_direction = 0

    chord = _active_chord(harmony, 0.0)
    previous_note = _nearest_pitch_with_pc(
        center,
        _chord_pcs(chord, tonic_pc),
        low,
        high,
    )

    while beat < total_beats - 1e-6:
        current_section = _section_at_beat(sections, beat)
        if int(current_section["index"]) != section_index:
            section_index = int(current_section["index"])
            section = current_section
            base_motif = _choose_motif(
                model,
                rng,
                fingerprint_strength,
            )
            phrase_target = _sample_phrase_beats(model, rng)
            phrase_used = 0.0
            phrase_start = True
            phrase_note_index = 0
            phrase_contour = _fingerprint_contour(
                model,
                rng,
                fingerprint_strength,
            )
            fresh_section = True
            short_streak = 0
            pending_resolution_direction = 0

        section_end = min(total_beats, float(section["end_beat"]))

        if phrase_start:
            if fresh_section:
                if section["name"] == "intro":
                    beat += min(
                        4.0,
                        max(0.0, (section_end - beat) * 0.28),
                    )
                elif section["name"] == "bridge":
                    beat += min(
                        2.0,
                        max(0.0, (section_end - beat) * 0.18),
                    )
                elif rng.random() > float(section["lead_presence"]):
                    beat += min(
                        1.0,
                        max(0.0, section_end - beat),
                    )
                fresh_section = False

            rest = _sample_rest_beats(model, rng)
            if rest <= 0 and rng.random() < 0.34:
                rest = rng.choice([0.25, 0.5, 0.75])
            if rest > 0 and beat + rest < section_end:
                beat += rest

            if beat >= section_end - 1e-6:
                continue

            chord = _active_chord(harmony, beat)
            previous_note = _nearest_pitch_with_pc(
                previous_note,
                _chord_pcs(chord, tonic_pc),
                low,
                high,
            )

            if rng.random() < 0.18 + 0.66 * fingerprint_strength:
                start_degree = _fingerprint_degree(
                    model,
                    "start_degrees",
                    rng,
                    fingerprint_strength,
                )
                if start_degree is not None:
                    start_pc = (tonic_pc + start_degree) % 12
                    previous_note = _nearest_pitch_with_pc(
                        previous_note,
                        {start_pc},
                        low,
                        high,
                    )
                    previous_note = _snap_to_scale(
                        previous_note,
                        scale_pcs,
                        low,
                        high,
                    )

            phrase_contour = _fingerprint_contour(
                model,
                rng,
                fingerprint_strength,
            )
            phrase_note_index = 0
            phrase_start = False

        motif = (
            base_motif
            if rng.random() < identity_strength
            else _choose_motif(
                model,
                rng,
                fingerprint_strength,
            )
        )
        motif = _mutate_motif(motif, rng, mutation_amount)
        intervals = [
            int(x)
            for x in motif.get("intervals", [0, 2, -2])
        ]
        rhythms = [
            float(x)
            for x in motif.get("rhythms", [1, 1, 1, 1])
        ]
        if len(rhythms) < len(intervals) + 1:
            rhythms += [1.0] * (
                len(intervals) + 1 - len(rhythms)
            )

        motif_notes = len(intervals) + 1
        for idx in range(motif_notes):
            if (
                beat >= total_beats - 1e-6
                or beat >= section_end - 1e-6
            ):
                break

            raw_duration = rhythms[idx] if idx < len(rhythms) else 1.0
            projected = max(0.25, float(raw_duration))
            ending_phrase = (
                phrase_used + projected
                >= phrase_target - 0.35
            )
            duration = _musicalize_duration(
                projected,
                short_streak,
                ending_phrase,
                rng,
            )
            duration = min(
                duration,
                section_end - beat,
                total_beats - beat,
            )
            if duration <= 1e-6:
                break

            chord = _active_chord(harmony, beat)
            chord_pcs = _chord_pcs(chord, tonic_pc)

            if idx == 0:
                note = previous_note
            else:
                desired_interval = int(intervals[idx - 1])

                if pending_resolution_direction:
                    desired_interval = (
                        -pending_resolution_direction
                        * rng.choice([1, 2, 2, 3])
                    )
                    pending_resolution_direction = 0
                elif (
                    abs(desired_interval) >= 7
                    and rng.random() > large_leap_probability
                ):
                    sign = 1 if desired_interval > 0 else -1
                    desired_interval = sign * rng.choice(
                        [2, 3, 4, 5]
                    )

                if (
                    phrase_contour
                    and rng.random()
                    < 0.18 + 0.60 * fingerprint_strength
                ):
                    progress = (
                        phrase_used
                        / max(phrase_target, 0.25)
                    )
                    contour_idx = min(
                        len(phrase_contour) - 1,
                        int(progress * len(phrase_contour)),
                    )
                    direction = phrase_contour[contour_idx]
                    magnitude = max(
                        1,
                        min(5, abs(desired_interval)),
                    )
                    if direction == "U":
                        desired_interval = magnitude
                    elif direction == "D":
                        desired_interval = -magnitude
                    elif direction == "S":
                        desired_interval = rng.choice(
                            [-2, -1, 0, 1, 2]
                        )

                candidate = previous_note + desired_interval
                while candidate < low:
                    candidate += 12
                while candidate > high:
                    candidate -= 12
                note = _snap_to_scale(
                    candidate,
                    scale_pcs,
                    low,
                    high,
                )

                actual_interval = int(note) - int(previous_note)
                if abs(actual_interval) >= 7:
                    pending_resolution_direction = (
                        1 if actual_interval > 0 else -1
                    )

            ending_section = (
                beat + duration >= section_end - 0.25
            )
            ending_song = (
                beat + duration >= total_beats - 0.25
            )

            if ending_phrase or ending_section:
                fingerprint_end = None
                if (
                    not ending_song
                    and rng.random()
                    < 0.20 + 0.68 * fingerprint_strength
                ):
                    fingerprint_end = _fingerprint_degree(
                        model,
                        "end_degrees",
                        rng,
                        fingerprint_strength,
                    )

                if fingerprint_end is not None:
                    target_pc = (
                        tonic_pc + fingerprint_end
                    ) % 12
                    note = _nearest_pitch_with_pc(
                        note,
                        {target_pc},
                        low,
                        high,
                    )
                    note = _snap_to_scale(
                        note,
                        scale_pcs,
                        low,
                        high,
                    )
                else:
                    target_pcs = (
                        {tonic_pc}
                        if ending_song
                        else chord_pcs
                    )
                    note = _nearest_pitch_with_pc(
                        note,
                        target_pcs,
                        low,
                        high,
                    )

            energy = float(
                model.get("stats", {})
                .get("energy", {})
                .get("mean", 0.45)
            )
            section_energy = float(section["intensity"])
            velocity = int(
                60
                + 22 * max(0.0, min(1.0, energy))
                + 12 * section_energy
                + rng.randint(-6, 6)
            )
            velocity = max(42, min(108, velocity))

            events.append(
                {
                    "note": int(note),
                    "start_beat": round(beat, 4),
                    "duration_beats": round(duration, 4),
                    "velocity": velocity,
                    "section": section_index,
                    "section_name": section["name"],
                }
            )

            beat += duration
            phrase_used += duration
            previous_note = int(note)
            phrase_note_index += 1
            short_streak = (
                short_streak + 1
                if duration <= 0.25
                else 0
            )

            if ending_phrase or ending_section:
                phrase_start = True
                phrase_target = _sample_phrase_beats(
                    model,
                    rng,
                )
                phrase_used = 0.0
                phrase_note_index = 0
                short_streak = 0
                if ending_section:
                    break

    return events, section_plan


def _role_has_data(model: Dict, role: str) -> bool:
    try:
        return int(model.get("role_confidence", {}).get(role, {}).get("accepted_songs", 0)) > 0
    except Exception:
        return True


def _bass_range(model: Dict) -> tuple[int, int, int]:
    center = int(round(float(model.get("bass_dna", {}).get("median_midi", {}).get("mean", 40.0))))
    center = max(32, min(52, center))
    return max(28, center - 7), min(57, center + 8), center


def _psytrance_kick_steps(model: Dict) -> List[int]:
    kb = model.get("kick_bass_dna", {})
    # Older models have no measured phase confidence. Their displaced kick
    # bins are not evidence for a syncopated kick pattern.
    if (float(kb.get("four_on_floor_score", 0.)) >= .52
            or float(kb.get("phase_confidence", 0.)) < .6):
        return [0, 4, 8, 12]
    return _top_pattern_steps(kb.get("kick_steps", {}), [0, 4, 8, 12], 4, .30)


def _interlock_psytrance_bass(bass: List[Dict], drums: List[Dict], bars: int) -> List[Dict]:
    # Check actual generated kicks, not every nonzero bin in the learned
    # histogram. Also separate repeated note-ons so a following note-off cannot
    # accidentally stop a same-pitch rolling-bass note.
    kicks = sorted(float(e["start_beat"]) for e in drums if e.get("role") == "kick")
    ordered = sorted(bass, key=lambda e: float(e["start_beat"]))
    result = []
    for i, event in enumerate(ordered):
        start = float(event["start_beat"])
        if any(k - .001 <= start < k + .10 for k in kicks):
            continue
        next_note = float(ordered[i + 1]["start_beat"]) if i + 1 < len(ordered) else bars * 4.
        next_kick = next((k for k in kicks if k > start), bars * 4.)
        end = min(start + float(event["duration_beats"]), next_note - .02, next_kick - .02, bars * 4.)
        if end > start + .01:
            result.append({**event, "duration_beats": round(end - start, 4)})
    return result


def generate_bass(
    model: Dict,
    harmony: List[Dict],
    key: str,
    mode: str,
    bars: int,
    rng: random.Random,
    identity_strength: float,
    fingerprint_strength: float = 0.0,
    tonal_lock_strength: float = 1.0,
) -> List[Dict]:
    if not _role_has_data(model, "bass"):
        return []

    tonic_pc = NAME_TO_PC[key]
    scale_pcs = _scale_pcs(tonic_pc, mode)
    low, high, center = _bass_range(model)
    dna = model.get("bass_dna", {})
    rhythm_counts = dna.get("rhythm_counts", {})
    relative_pc_counts = dna.get(
        "relative_pitch_class_counts",
        {},
    )
    fingerprint_strength = max(0.0, min(1.0, float(fingerprint_strength)))

    if _is_psytrance(model):
        kb = model.get("kick_bass_dna", {})
        learned_steps = kb.get("bass_steps", {})
        rolling_score = float(kb.get("rolling_bass_score", 0.0))
        kick_steps = set(_psytrance_kick_steps(model))

        fallback = (
            [1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15]
            if rolling_score >= 0.45
            else [2, 6, 10, 14]
        )
        max_steps = 12 if rolling_score >= 0.45 else 8
        steps = _top_pattern_steps(
            learned_steps,
            fallback,
            max_steps,
            0.25,
        )
        steps = [s for s in steps if s not in kick_steps]
        if not steps:
            steps = [s for s in fallback[:max_steps] if s not in kick_steps]

        duration = float(
            kb.get("median_bass_duration_beats", 0.22)
        )
        duration = max(0.12, min(0.48, duration))
        events: List[Dict] = []
        previous = center

        for bar in range(bars):
            for step in steps:
                beat = bar * 4.0 + step * 0.25
                chord = _active_chord(harmony, beat)
                chord_root, _ = _parse_relative_chord(chord, tonic_pc)

                # Psy bass strongly favors the tonic/pedal. Learned relative PCs
                # can color it, but the tonal contract keeps them in key.
                if rng.random() < 0.76 + 0.18 * fingerprint_strength:
                    target_pc = tonic_pc
                elif rng.random() < 0.65:
                    target_pc = chord_root
                else:
                    learned_rel = int(
                        float(
                            _weighted_choice(
                                relative_pc_counts,
                                rng,
                                "0",
                            )
                        )
                    ) % 12
                    target_pc = (tonic_pc + learned_rel) % 12

                note = _nearest_pitch_with_pc(
                    previous,
                    {target_pc},
                    low,
                    high,
                )
                if note % 12 not in scale_pcs:
                    note = _snap_to_scale(
                        note,
                        scale_pcs,
                        low,
                        high,
                    )

                events.append(
                    {
                        "note": int(note),
                        "start_beat": round(beat, 4),
                        "duration_beats": round(duration, 4),
                        "velocity": max(
                            58,
                            min(106, 82 + rng.randint(-5, 5)),
                        ),
                    }
                )
                previous = int(note)

        return _apply_tonal_lock(
            events,
            tonic_pc,
            mode,
            tonal_lock_strength,
            low,
            high,
            rng,
        )

    events: List[Dict] = []
    total_beats = float(bars) * 4.0
    beat = 0.0
    prev = center

    while beat < total_beats - 1e-6:
        chord = _active_chord(harmony, beat)
        root_pc, _quality = _parse_relative_chord(chord, tonic_pc)
        chord_pcs = _chord_pcs(chord, tonic_pc)

        fp_role = None
        if rng.random() < 0.18 + 0.68 * fingerprint_strength:
            fp_role = _fingerprint_chord_role(
                model,
                "bass",
                rng,
                fingerprint_strength,
            )

        if fp_role is not None:
            target_pc = (root_pc + fp_role) % 12
        elif rng.random() < 0.74 + 0.20 * identity_strength:
            target_pc = root_pc
        elif rng.random() < 0.65:
            target_pc = (root_pc + 7) % 12
        else:
            learned_rel = int(
                float(
                    _weighted_choice(
                        relative_pc_counts,
                        rng,
                        "0",
                    )
                )
            ) % 12
            target_pc = (tonic_pc + learned_rel) % 12

        note = _nearest_pitch_with_pc(prev, {target_pc}, low, high)
        duration = max(
            0.25,
            min(4.0, _numeric_choice(rhythm_counts, rng, 1.0)),
        )
        harmony_event = next(
            (
                h
                for h in harmony
                if float(h["start_beat"]) <= beat
                < float(h["start_beat"]) + float(h["duration_beats"])
            ),
            harmony[-1],
        )
        chord_end = (
            float(harmony_event["start_beat"])
            + float(harmony_event["duration_beats"])
        )
        duration = min(duration, chord_end - beat, total_beats - beat)
        if duration <= 1e-6:
            beat = min(chord_end, total_beats)
            continue

        if abs(beat - round(beat)) < 0.06 and note % 12 not in chord_pcs:
            note = _nearest_pitch_with_pc(note, chord_pcs, low, high)

        events.append(
            {
                "note": int(note),
                "start_beat": round(beat, 4),
                "duration_beats": round(duration, 4),
                "velocity": max(48, min(100, 70 + rng.randint(-7, 7))),
            }
        )
        prev = int(note)
        beat += duration

    return _apply_tonal_lock(
        events,
        tonic_pc,
        mode,
        tonal_lock_strength,
        low,
        high,
        rng,
    )


def _step_probabilities(counter: Dict[str, int], fallback_steps: List[int]) -> List[float]:
    values = [0.0] * 16
    total = 0.0
    for k, v in (counter or {}).items():
        try:
            idx = int(k) % 16
            value = max(0.0, float(v))
            values[idx] += value
            total += value
        except Exception:
            continue

    if total <= 0:
        for idx in fallback_steps:
            values[idx % 16] = 1.0
        total = float(len(fallback_steps))

    peak = max(values) if values else 1.0
    if peak <= 0:
        peak = 1.0
    return [v / peak for v in values]


def generate_drums(
    model: Dict,
    bars: int,
    rng: random.Random,
    identity_strength: float,
    section_plan: List[int] | None = None,
    tempo_bpm: float | None = None,
    fingerprint_strength: float = 0.0,
) -> List[Dict]:
    if _is_psytrance(model) and _role_has_data(model, "rhythm"):
        style = model.get("style_dna", {}).get("rhythm", {})
        kb = model.get("kick_bass_dna", {})
        avg = style.get("avg_hits_per_bar", {})

        kick_steps = _psytrance_kick_steps(model)

        snare_target = max(0, min(3, int(round(float(avg.get("snare", 0.0))))))
        hat_target = max(2, min(8, int(round(float(avg.get("hat", 4.0))))))

        snare_steps = _top_pattern_steps(
            style.get("snare_steps", {}),
            [],
            snare_target,
            0.46,
        ) if snare_target > 0 else []
        hat_steps = _top_pattern_steps(
            style.get("hat_steps", {}),
            [2, 6, 10, 14],
            hat_target,
            0.34,
        )

        events: List[Dict] = []
        section_plan = list(section_plan or [bars])
        sections = _arrangement_sections(section_plan, bars)

        for section in sections:
            intensity = float(section["intensity"])
            for bar in range(int(section["start_bar"]), int(section["end_bar"])):
                for step in kick_steps:
                    # Four-on-the-floor is structural, not randomly deleted.
                    beat = bar * 4.0 + step * 0.25
                    events.append(
                        {
                            "note": 36,
                            "start_beat": round(beat, 4),
                            "duration_beats": 0.08,
                            "velocity": max(82, min(116, 104 + rng.randint(-4, 4))),
                            "role": "kick",
                            "section_name": section["name"],
                        }
                    )

                for step in snare_steps:
                    if rng.random() < (0.14 * (1.0 - intensity)):
                        continue
                    beat = bar * 4.0 + step * 0.25
                    events.append(
                        {
                            "note": 38,
                            "start_beat": round(beat, 4),
                            "duration_beats": 0.08,
                            "velocity": max(55, min(102, 78 + rng.randint(-6, 6))),
                            "role": "snare",
                            "section_name": section["name"],
                        }
                    )

                for step in hat_steps:
                    if rng.random() < (0.18 * (1.0 - intensity)):
                        continue
                    beat = bar * 4.0 + step * 0.25
                    events.append(
                        {
                            "note": 42,
                            "start_beat": round(beat, 4),
                            "duration_beats": 0.06,
                            "velocity": max(38, min(88, 61 + rng.randint(-7, 7))),
                            "role": "hat",
                            "section_name": section["name"],
                        }
                    )

                # Tiny end-of-section fill only when the learned snare/percussion
                # layer exists. No compulsory pop backbeat is invented.
                if (
                    bar == int(section["end_bar"]) - 1
                    and snare_steps
                    and rng.random() < 0.24
                ):
                    for step in (13, 15):
                        events.append(
                            {
                                "note": 38,
                                "start_beat": round(bar * 4.0 + step * 0.25, 4),
                                "duration_beats": 0.06,
                                "velocity": 72 + rng.randint(-5, 5),
                                "role": "snare",
                                "section_name": section["name"],
                            }
                        )
        return events

    if not _role_has_data(model, "rhythm"):
        return []

    dna = model.get("rhythm_dna", {})
    probs = {
        "kick": _step_probabilities(
            dna.get("kick_steps", {}),
            [0, 8],
        ),
        "snare": _step_probabilities(
            dna.get("snare_steps", {}),
            [4, 12],
        ),
        "hat": _step_probabilities(
            dna.get("hat_steps", {}),
            [0, 2, 4, 6, 8, 10, 12, 14],
        ),
    }
    notes = {
        "kick": 36,
        "snare": 38,
        "hat": 42,
    }
    events: List[Dict] = []

    tempo = float(
        tempo_bpm
        or model.get("stats", {})
        .get("tempo_bpm", {})
        .get("mean", 120.0)
    )
    density = float(
        dna.get("density", {}).get("mean", 2.5)
    )
    target_hits = max(
        6,
        min(
            16,
            int(
                round(
                    density
                    * 240.0
                    / max(tempo, 40.0)
                    * 1.6
                )
            ),
        ),
    )

    section_plan = list(section_plan or [bars])
    sections = _arrangement_sections(
        section_plan,
        bars,
    )
    identity_strength = max(
        0.0,
        min(1.0, float(identity_strength)),
    )
    fingerprint_strength = max(
        0.0,
        min(1.0, float(fingerprint_strength)),
    )

    groove_library = (
        model.get("fingerprint_dna", {})
        .get("rhythm", {})
        .get("groove_signatures", [])
    )

    for section in sections:
        intensity = float(section["intensity"])
        section_target = max(
            4,
            int(
                round(
                    target_hits
                    * (0.58 + 0.42 * intensity)
                )
            ),
        )

        kick_count = max(
            1,
            min(
                4,
                int(round(section_target * 0.24)),
            ),
        )
        snare_count = max(
            1,
            min(
                3,
                int(round(section_target * 0.18)),
            ),
        )
        hat_count = max(
            2,
            min(
                8,
                section_target
                - kick_count
                - snare_count,
            ),
        )

        groove_item = None
        if (
            groove_library
            and rng.random()
            < 0.22 + 0.70 * fingerprint_strength
        ):
            groove_item = _fingerprint_library_choice(
                groove_library,
                rng,
                fingerprint_strength,
            )

        if groove_item:
            kick_pattern = [
                int(x) % 16
                for x in groove_item.get("kick", [])
            ]
            snare_pattern = [
                int(x) % 16
                for x in groove_item.get("snare", [])
            ]
            hat_pattern = [
                int(x) % 16
                for x in groove_item.get("hat", [])
            ]

            if not kick_pattern:
                kick_pattern = _weighted_step_sample(
                    probs["kick"],
                    kick_count,
                    rng,
                )
            if not snare_pattern:
                snare_pattern = _weighted_step_sample(
                    probs["snare"],
                    snare_count,
                    rng,
                )
            if not hat_pattern:
                hat_pattern = _weighted_step_sample(
                    probs["hat"],
                    hat_count,
                    rng,
                )

            kick_pattern = sorted(kick_pattern)[:5]
            snare_pattern = sorted(snare_pattern)[:4]
            hat_pattern = sorted(hat_pattern)[:8]
        else:
            kick_pattern = _weighted_step_sample(
                probs["kick"],
                kick_count,
                rng,
            )
            snare_pattern = _weighted_step_sample(
                probs["snare"],
                snare_count,
                rng,
            )
            hat_pattern = _weighted_step_sample(
                probs["hat"],
                hat_count,
                rng,
            )

        if (
            probs["kick"][0] >= 0.35
            and 0 not in kick_pattern
        ):
            kick_pattern = sorted(
                set([0] + kick_pattern)
            )[:max(kick_count, 1)]

        for canonical in (4, 12):
            if (
                probs["snare"][canonical] >= 0.30
                and canonical not in snare_pattern
                and len(snare_pattern) < 4
            ):
                snare_pattern.append(canonical)
        snare_pattern = sorted(
            set(snare_pattern)
        )[:4]

        for bar in range(
            int(section["start_bar"]),
            int(section["end_bar"]),
        ):
            local_last_bar = (
                bar
                == int(section["end_bar"]) - 1
            )
            patterns = {
                "kick": list(kick_pattern),
                "snare": list(snare_pattern),
                "hat": list(hat_pattern),
            }

            if (
                (bar - int(section["start_bar"])) % 4
                == 3
            ):
                variation_rate = (
                    0.42
                    * (1.0 - 0.55 * fingerprint_strength)
                )
                for role in ("kick", "hat"):
                    if (
                        patterns[role]
                        and rng.random()
                        < variation_rate
                    ):
                        drop = rng.choice(
                            patterns[role]
                        )
                        patterns[role] = [
                            x
                            for x in patterns[role]
                            if x != drop
                        ]

                if rng.random() < variation_rate * 0.8:
                    candidate = max(
                        range(16),
                        key=lambda i: probs["kick"][i]
                        * rng.uniform(0.75, 1.25),
                    )
                    if (
                        candidate
                        not in patterns["kick"]
                    ):
                        patterns["kick"].append(
                            candidate
                        )

            if (
                local_last_bar
                and section["name"]
                in ("chorus", "bridge")
                and rng.random() < 0.45
            ):
                patterns["snare"] = sorted(
                    set(
                        patterns["snare"]
                        + [13, 15]
                    )
                )

            for role, steps in patterns.items():
                for step in sorted(set(steps)):
                    dropout = (
                        (1.0 - intensity)
                        * (
                            0.22
                            if role == "hat"
                            else 0.13
                        )
                    )
                    dropout *= (
                        1.05
                        - 0.45 * identity_strength
                    )
                    dropout *= (
                        1.0
                        - 0.35 * fingerprint_strength
                    )
                    if rng.random() < dropout:
                        continue

                    beat = (
                        bar * 4.0
                        + step * 0.25
                    )
                    base_velocity = {
                        "kick": 88,
                        "snare": 82,
                        "hat": 61,
                    }[role]
                    accent = (
                        7
                        if step
                        in (0, 4, 8, 12)
                        else 0
                    )
                    velocity = (
                        base_velocity
                        + accent
                        + rng.randint(-7, 6)
                    )
                    events.append(
                        {
                            "note": notes[role],
                            "start_beat": round(
                                beat,
                                4,
                            ),
                            "duration_beats": 0.08,
                            "velocity": max(
                                34,
                                min(
                                    112,
                                    velocity,
                                ),
                            ),
                            "role": role,
                            "section_name": section[
                                "name"
                            ],
                        }
                    )

    return events



def generate_texture(
    model: Dict,
    harmony: List[Dict],
    key: str,
    bars: int,
    rng: random.Random,
    identity_strength: float,
    section_plan: List[int] | None = None,
    tempo_bpm: float | None = None,
    fingerprint_strength: float = 0.0,
) -> List[Dict]:
    if not _role_has_data(model, "texture"):
        return []

    tonic_pc = NAME_TO_PC[key]
    dna = model.get("texture_dna", {})
    pulse_probs = _step_probabilities(
        dna.get("pulse_steps", {}),
        [0, 4, 8, 12],
    )
    events: List[Dict] = []
    note_cursor = 0

    tempo = float(
        tempo_bpm
        or model.get("stats", {})
        .get("tempo_bpm", {})
        .get("mean", 120.0)
    )
    density = float(
        dna.get("onset_density", {})
        .get("mean", 1.5)
    )
    learned_hits_per_bar = (
        density * 240.0 / max(tempo, 40.0)
    )
    base_hits = max(
        2,
        min(
            8,
            int(round(learned_hits_per_bar)),
        ),
    )

    section_plan = list(section_plan or [bars])
    sections = _arrangement_sections(
        section_plan,
        bars,
    )
    identity_strength = max(
        0.0,
        min(1.0, float(identity_strength)),
    )
    fingerprint_strength = max(
        0.0,
        min(1.0, float(fingerprint_strength)),
    )

    pulse_library = (
        model.get("fingerprint_dna", {})
        .get("texture", {})
        .get("pulse_signatures", [])
    )

    for section in sections:
        intensity = float(section["intensity"])
        hits = max(
            1,
            min(
                8,
                int(
                    round(
                        base_hits
                        * (
                            0.62
                            + 0.38 * intensity
                        )
                    )
                ),
            ),
        )

        pattern = None
        if (
            pulse_library
            and rng.random()
            < 0.20 + 0.72 * fingerprint_strength
        ):
            item = _fingerprint_library_choice(
                pulse_library,
                rng,
                fingerprint_strength,
            )
            if item:
                pattern = [
                    int(x) % 16
                    for x in item.get(
                        "steps",
                        [],
                    )
                ]

        if not pattern:
            pattern = _weighted_step_sample(
                pulse_probs,
                hits,
                rng,
            )
        pattern = sorted(
            set(pattern)
        )[:max(1, min(8, hits + 2))]
        if not pattern:
            pattern = [0, 8]

        for bar in range(
            int(section["start_bar"]),
            int(section["end_bar"]),
        ):
            bar_pattern = list(pattern)

            relative_bar = (
                bar - int(section["start_bar"])
            )
            mutation_rate = (
                0.42
                * (1.0 - 0.65 * fingerprint_strength)
            )
            if (
                relative_bar > 0
                and relative_bar % 4 == 0
                and rng.random() < mutation_rate
            ):
                if (
                    len(bar_pattern) > 2
                    and rng.random() < 0.6
                ):
                    bar_pattern.remove(
                        rng.choice(bar_pattern)
                    )

                candidate = _weighted_step_sample(
                    pulse_probs,
                    1,
                    rng,
                )
                if (
                    candidate
                    and candidate[0]
                    not in bar_pattern
                    and len(bar_pattern) < 8
                ):
                    bar_pattern.append(
                        candidate[0]
                    )

            for step in sorted(
                set(bar_pattern)
            ):
                dropout = (
                    (1.0 - intensity) * 0.28
                )
                dropout *= (
                    1.0
                    - 0.30 * fingerprint_strength
                )
                if rng.random() < dropout:
                    continue

                beat = (
                    bar * 4.0
                    + step * 0.25
                )
                chord = _active_chord(
                    harmony,
                    beat,
                )
                pcs = sorted(
                    _chord_pcs(
                        chord,
                        tonic_pc,
                    )
                )
                if not pcs:
                    continue

                pc = pcs[
                    note_cursor % len(pcs)
                ]
                note_cursor += 1
                note = _nearest_pitch_with_pc(
                    67,
                    {pc},
                    55,
                    79,
                )

                next_steps = [
                    x
                    for x in bar_pattern
                    if x > step
                ]
                step_gap = (
                    (next_steps[0] - step)
                    * 0.25
                    if next_steps
                    else 4.0
                    - step * 0.25
                )
                duration = max(
                    0.25,
                    min(
                        1.0,
                        step_gap * 0.82,
                    ),
                )

                events.append(
                    {
                        "note": note,
                        "start_beat": round(
                            beat,
                            4,
                        ),
                        "duration_beats": round(
                            duration,
                            4,
                        ),
                        "velocity": max(
                            32,
                            min(
                                88,
                                int(
                                    48
                                    + 14
                                    * intensity
                                    + rng.randint(
                                        -5,
                                        5,
                                    )
                                ),
                            ),
                        ),
                        "section_name": section[
                            "name"
                        ],
                    }
                )

    return events


def _write_absolute_note_events(
    track: MidiTrack,
    events: List[Dict],
    ticks_per_beat: int,
    channel: int,
) -> None:
    timeline = []
    for event in events:
        start_tick = max(0, int(round(float(event["start_beat"]) * ticks_per_beat)))
        end_tick = max(
            start_tick + 1,
            int(round((float(event["start_beat"]) + float(event["duration_beats"])) * ticks_per_beat)),
        )
        note = int(event["note"])
        velocity = int(event.get("velocity", 72))
        timeline.append((start_tick, 1, note, velocity))
        timeline.append((end_tick, 0, note, 0))

    # note_off first at equal timestamps prevents stuck notes during retriggers.
    timeline.sort(key=lambda x: (x[0], x[1]))
    cursor = 0
    for tick, is_on, note, velocity in timeline:
        delta = max(0, tick - cursor)
        if is_on:
            track.append(
                Message("note_on", note=note, velocity=velocity, time=delta, channel=channel)
            )
        else:
            track.append(
                Message("note_off", note=note, velocity=0, time=delta, channel=channel)
            )
        cursor = tick


def _write_chord_track(mid: MidiFile, harmony: List[Dict], tonic_pc: int, mode: str | None = None) -> None:
    track = MidiTrack()
    mid.tracks.append(track)
    track.append(MetaMessage("track_name", name="Harmony", time=0))
    track.append(Message("program_change", program=4, channel=1, time=0))

    previous_center = None
    events: List[Dict] = []
    for event in harmony:
        notes = _voice_chord(str(event["relative"]), tonic_pc, previous_center)
        if mode is not None:
            notes = [_snap_to_scale(n, _scale_pcs(tonic_pc, mode), 40, 84) for n in notes]
        previous_center = sum(notes) / len(notes)
        for note in notes:
            events.append(
                {
                    "note": note,
                    "start_beat": float(event["start_beat"]),
                    "duration_beats": float(event["duration_beats"]),
                    "velocity": 57,
                }
            )
    _write_absolute_note_events(track, events, mid.ticks_per_beat, channel=1)


def _write_lead_track(mid: MidiFile, events: List[Dict]) -> None:
    track = MidiTrack()
    mid.tracks.append(track)
    track.append(MetaMessage("track_name", name="Lead DNA", time=0))
    track.append(Message("program_change", program=80, channel=0, time=0))
    _write_absolute_note_events(track, events, mid.ticks_per_beat, channel=0)


def _write_bass_track(mid: MidiFile, events: List[Dict]) -> None:
    track = MidiTrack()
    mid.tracks.append(track)
    track.append(MetaMessage("track_name", name="Bass DNA", time=0))
    track.append(Message("program_change", program=33, channel=2, time=0))
    _write_absolute_note_events(track, events, mid.ticks_per_beat, channel=2)


def _write_texture_track(mid: MidiFile, events: List[Dict]) -> None:
    track = MidiTrack()
    mid.tracks.append(track)
    track.append(MetaMessage("track_name", name="Texture DNA", time=0))
    track.append(Message("program_change", program=88, channel=3, time=0))
    _write_absolute_note_events(track, events, mid.ticks_per_beat, channel=3)


def _write_drum_track(mid: MidiFile, events: List[Dict]) -> None:
    track = MidiTrack()
    mid.tracks.append(track)
    track.append(MetaMessage("track_name", name="Rhythm DNA · GM Channel 10", time=0))
    _write_absolute_note_events(track, events, mid.ticks_per_beat, channel=9)


def compose_to_midi(
    model: Dict,
    output_path: str | Path,
    key: str = "AUTO",
    mode: str = "AUTO",
    bars: int = 32,
    tempo_bpm: float | None = None,
    seed: int = 42,
    identity_strength: float = 0.82,
    fingerprint_strength: float = 0.88,
    tonal_lock_strength: float = 0.985,
) -> Dict:
    output_path = Path(output_path)
    output_path.parent.mkdir(
        parents=True,
        exist_ok=True,
    )
    rng = random.Random(seed)

    key, mode = _choose_key_mode(
        model,
        key,
        mode,
        rng,
    )
    tonic_pc = NAME_TO_PC[key]

    if tempo_bpm is None:
        tempo_bpm = float(
            model.get("stats", {})
            .get("tempo_bpm", {})
            .get("mean", 120.0)
        )
        tempo_std = float(
            model.get("stats", {})
            .get("tempo_bpm", {})
            .get("std", 0.0)
        )
        if tempo_std > 0:
            tempo_bpm += rng.gauss(
                0.0,
                min(tempo_std, 10.0) * 0.28,
            )

    tempo_bpm = min(
        220.0,
        max(50.0, float(tempo_bpm)),
    )
    bars = max(
        4,
        min(256, int(bars)),
    )
    identity_strength = max(
        0.0,
        min(1.0, float(identity_strength)),
    )
    fingerprint_strength = max(
        0.0,
        min(
            1.0,
            float(fingerprint_strength),
        ),
    )
    tonal_lock_strength = max(
        0.0,
        min(1.0, float(tonal_lock_strength)),
    )

    section_plan = _sample_section_plan(
        model,
        bars,
        rng,
        fingerprint_strength=fingerprint_strength,
    )
    arrangement = _arrangement_sections(
        section_plan,
        bars,
    )

    harmony = generate_harmony(
        model,
        bars,
        rng,
        fingerprint_strength=fingerprint_strength,
        key=key,
        mode=mode,
        tonal_lock_strength=tonal_lock_strength,
    )
    lead, section_plan = generate_melody(
        model,
        harmony,
        key,
        mode,
        bars,
        rng,
        identity_strength,
        section_plan=section_plan,
        fingerprint_strength=fingerprint_strength,
    )
    bass = generate_bass(
        model,
        harmony,
        key,
        mode,
        bars,
        rng,
        identity_strength,
        fingerprint_strength=fingerprint_strength,
        tonal_lock_strength=tonal_lock_strength,
    )
    drums = generate_drums(
        model,
        bars,
        rng,
        identity_strength,
        section_plan=section_plan,
        tempo_bpm=tempo_bpm,
        fingerprint_strength=fingerprint_strength,
    )
    if _is_psytrance(model):
        bass = _interlock_psytrance_bass(bass, drums, bars)
    texture = generate_texture(
        model,
        harmony,
        key,
        bars,
        rng,
        identity_strength,
        section_plan=section_plan,
        tempo_bpm=tempo_bpm,
        fingerprint_strength=fingerprint_strength,
    )

    lead = _apply_tonal_lock(
        lead,
        tonic_pc,
        mode,
        tonal_lock_strength,
        45,
        96,
        rng,
    )
    texture = _apply_tonal_lock(
        texture,
        tonic_pc,
        mode,
        tonal_lock_strength,
        48,
        84,
        rng,
    )

    tonal_dna = model.get("tonal_field_dna", {})
    contract = {
        "tonic_pc": tonic_pc, "tonic": key, "mode": mode,
        "allowed_pitch_classes": sorted(_scale_pcs(tonic_pc, mode)),
        "observed_chromatic_pitch_classes": sorted({(tonic_pc + int(pc)) % 12 for pc
            in tonal_dna.get("observed_chromatic_relative_pcs", [])}),
        "chromatic_allowance": min(.08, max(0., float(tonal_dna.get("chromatic_allowance_mean", 0.)))),
        "confidence": model.get("tonal_center_engine", {}).get("confidence_mean", 0.),
    }
    # Every melodic role uses the same final tonic/mode. A weak lock cannot
    # introduce arbitrary chromatic pitches that the catalog never supplied.
    lead = _apply_tonal_contract(lead, contract, 45, 96, tonal_lock_strength, rng)
    bass = _apply_tonal_contract(bass, contract, 24, 60, tonal_lock_strength, rng)
    texture = _apply_tonal_contract(texture, contract, 48, 84, tonal_lock_strength, rng)

    mid = MidiFile(ticks_per_beat=480)
    meta = MidiTrack()
    mid.tracks.append(meta)
    meta.append(
        MetaMessage(
            "track_name",
            name=(
                "PCM v0.5 · Style-Aware DNA "
                "+ Musicality"
            ),
            time=0,
        )
    )
    meta.append(
        MetaMessage(
            "set_tempo",
            tempo=bpm2tempo(tempo_bpm),
            time=0,
        )
    )
    meta.append(
        MetaMessage(
            "time_signature",
            numerator=4,
            denominator=4,
            time=0,
        )
    )

    _write_chord_track(
        mid,
        harmony,
        tonic_pc,
        mode,
    )
    _write_bass_track(mid, bass)
    _write_lead_track(mid, lead)
    _write_texture_track(mid, texture)
    _write_drum_track(mid, drums)
    mid.save(output_path)

    unique_durations = sorted(
        {
            float(e["duration_beats"])
            for e in lead
        }
    )
    large_leaps = 0
    melodic_intervals = 0
    for a, b in zip(lead, lead[1:]):
        melodic_intervals += 1
        if (
            abs(
                int(b["note"])
                - int(a["note"])
            )
            >= 7
        ):
            large_leaps += 1

    fp_summary = (
        model.get("fingerprint_dna", {})
        .get("summary", {})
    )

    return {
        "composer_version": "0.5.3",
        "rhythm_contract": {
            "kick_steps": _psytrance_kick_steps(model) if _is_psytrance(model) else None,
            "phase_confidence": model.get("kick_bass_dna", {}).get("phase_confidence", 0.),
            "bass_interlock": "actual kick events and next bass onset" if _is_psytrance(model) else None,
        },
        "tonal_contract": contract,
        "schema": model.get(
            "schema",
            "unknown",
        ),
        "output": str(output_path),
        "tempo_bpm": round(
            tempo_bpm,
            2,
        ),
        "key": key,
        "mode": mode,
        "bars": bars,
        "seed": seed,
        "identity_strength": round(
            identity_strength,
            3,
        ),
        "fingerprint_strength": round(
            fingerprint_strength,
            3,
        ),
        "tonal_lock_strength": round(
            tonal_lock_strength,
            3,
        ),
        "style_profile": model.get("style_profile", "general"),
        "catalog_fingerprint_recurrence": fp_summary.get(
            "fingerprint_recurrence",
            0.0,
        ),
        "section_plan_bars": section_plan,
        "arrangement": [
            {
                "name": s["name"],
                "bars": (
                    int(s["end_bar"])
                    - int(s["start_bar"])
                ),
                "intensity": round(
                    float(s["intensity"]),
                    2,
                ),
            }
            for s in arrangement
        ],
        "tracks": {
            "harmony_events": len(harmony),
            "bass_notes": len(bass),
            "lead_notes": len(lead),
            "texture_notes": len(texture),
            "drum_hits": len(drums),
        },
        "musicality": {
            "large_leap_rate": round(
                large_leaps
                / max(1, melodic_intervals),
                4,
            ),
            "texture_notes_per_bar": round(
                len(texture)
                / max(1, bars),
                2,
            ),
            "drum_hits_per_bar": round(
                len(drums)
                / max(1, bars),
                2,
            ),
        },
        "relative_chords": [
            str(e["relative"])
            for e in harmony
        ],
        "lead_duration_values": (
            unique_durations[:16]
        ),
    }
