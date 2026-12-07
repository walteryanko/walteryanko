from __future__ import annotations

from collections import Counter, defaultdict
from pathlib import Path
from typing import Dict, Iterable, List, Tuple
import json
import math

from .features import SongFeatures

RHYTHM_BINS = [0.125, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0]
CHORD_DURATION_BINS = [0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0]
PHRASE_BINS = [1, 2, 4, 6, 8, 12, 16, 24, 32]

ROLE_GATES = {
    # v0.5 intentionally prefers fewer clean examples over many noisy ones.
    "lead": 0.60,
    "bass": 0.45,
    "harmony": 0.50,
    "rhythm": 0.45,
    "texture": 0.30,
}


def _mean_std(values: List[float], fallback: float) -> tuple[float, float]:
    if not values:
        return fallback, 0.0
    mean = sum(float(v) for v in values) / len(values)
    variance = sum((float(v) - mean) ** 2 for v in values) / len(values)
    return mean, math.sqrt(variance)


def _nearest(value: float, bins: List[float]) -> float:
    return min(bins, key=lambda x: abs(float(x) - float(value)))


def _counter_to_str(counter: Counter) -> Dict[str, int]:
    return {str(k): int(v) for k, v in counter.items()}


def _split_phrases(events: List[Dict], tempo_bpm: float) -> List[List[Dict]]:
    if not events:
        return []
    beat_s = 60.0 / max(float(tempo_bpm), 1.0)
    gap_threshold = max(0.32, beat_s * 0.75)
    phrases: List[List[Dict]] = []
    current: List[Dict] = [events[0]]

    for event in events[1:]:
        prev = current[-1]
        prev_end = float(prev["start_s"]) + float(prev["duration_s"])
        gap = float(event["start_s"]) - prev_end
        if gap > gap_threshold or len(current) >= 28:
            if len(current) >= 2:
                phrases.append(current)
            current = [event]
        else:
            current.append(event)

    if len(current) >= 2:
        phrases.append(current)
    return phrases


def _pattern_library(counter: Counter, support: Dict[Tuple, set], limit: int = 96) -> List[Dict]:
    scored = []
    for pattern, count in counter.items():
        song_support = len(support.get(pattern, set()))
        score = song_support * 4 + int(count)
        scored.append((score, song_support, int(count), pattern))
    scored.sort(reverse=True)

    out: List[Dict] = []
    for _, song_support, count, pattern in scored[:limit]:
        intervals, rhythms = pattern
        out.append(
            {
                "intervals": list(intervals),
                "rhythms": list(rhythms),
                "count": count,
                "song_support": song_support,
            }
        )
    return out


def _ngram_library(counter: Counter, limit: int = 128) -> List[Dict]:
    return [
        {"sequence": list(seq), "count": int(count)}
        for seq, count in counter.most_common(limit)
    ]


def _role_conf(song: SongFeatures, role: str) -> float:
    if role in song.role_confidence:
        try:
            return float(song.role_confidence[role])
        except Exception:
            return 0.0
    # Legacy/test objects without source-aware metadata are treated as trusted.
    if song.role_mode == "mix":
        return 1.0
    return 0.0


def _accepted(song: SongFeatures, role: str) -> bool:
    return _role_conf(song, role) >= ROLE_GATES[role]


def build_style_model(songs: Iterable[SongFeatures], model_name: str = "Pai") -> Dict:
    songs = list(songs)
    if not songs:
        raise ValueError("At least one analyzed song is required")

    tempo_mean, tempo_std = _mean_std([s.tempo_bpm for s in songs], 120.0)
    duration_mean, duration_std = _mean_std([s.duration_s for s in songs], 180.0)
    energy_mean, energy_std = _mean_std([s.energy for s in songs], 0.5)
    brightness_mean, brightness_std = _mean_std([s.brightness for s in songs], 0.25)
    onset_mean, onset_std = _mean_std([s.onset_density for s in songs], 2.0)

    mode_counts = Counter()
    key_counts = Counter()

    # Harmony
    chord_counts = Counter()
    transitions = defaultdict(Counter)
    starts = Counter()
    chord_duration_counts = defaultdict(Counter)
    global_chord_duration_counts = Counter()
    progression_ngrams = {2: Counter(), 3: Counter(), 4: Counter()}
    cadence_counts = Counter()
    relative_chroma = [0.0] * 12
    harmony_weight = 0.0

    # Lead
    interval_counts = Counter()
    rhythm_counts = Counter()
    phrase_note_counts = Counter()
    phrase_beat_counts = Counter()
    phrase_rest_counts = Counter()
    relative_pitch_counts = Counter()
    motif_counts = Counter()
    motif_support: Dict[Tuple, set] = defaultdict(set)
    median_midis: List[float] = []
    melodic_ranges: List[float] = []

    # Bass
    bass_interval_counts = Counter()
    bass_rhythm_counts = Counter()
    bass_relative_pc_counts = Counter()
    bass_registers: List[float] = []

    # Rhythm + texture
    drum_steps = {
        "kick": Counter(),
        "snare": Counter(),
        "hat": Counter(),
    }
    groove_densities: List[float] = []
    texture_steps = Counter()
    texture_densities: List[float] = []
    texture_brightness: List[float] = []

    # Form
    section_bar_counts = Counter()
    total_bar_estimates: List[float] = []

    accepted_counts = Counter()
    confidence_values = defaultdict(list)

    for song_index, s in enumerate(songs):
        song_id = s.title or f"song-{song_index}"

        for role in ROLE_GATES:
            confidence_values[role].append(_role_conf(s, role))
            if _accepted(s, role):
                accepted_counts[role] += 1

        # Harmony DNA only learns from trusted harmonic estimates.
        if _accepted(s, "harmony"):
            mode_counts[s.mode] += 1
            key_counts[f"{s.tonic} {s.mode}"] += 1
            weight = max(0.1, _role_conf(s, "harmony"))
            chroma = [float(v) for v in s.chroma_mean]
            for rel_pc in range(12):
                absolute_pc = (rel_pc + s.tonic_pc) % 12
                relative_chroma[rel_pc] += chroma[absolute_pc] * weight
            harmony_weight += weight

            seq = list(s.relative_chords)
            if seq:
                starts[seq[0]] += 1
                chord_counts.update(seq)
                for a, b in zip(seq, seq[1:]):
                    transitions[a][b] += 1
                for n in (2, 3, 4):
                    for i in range(0, max(0, len(seq) - n + 1)):
                        progression_ngrams[n][tuple(seq[i : i + n])] += 1
                if len(seq) >= 2:
                    cadence_counts[tuple(seq[-min(3, len(seq)) :])] += 1

            for event in s.chord_events:
                rel = str(event.get("relative", "0:maj"))
                beats = float(event.get("duration_beats", 4.0))
                q = _nearest(beats, CHORD_DURATION_BINS)
                chord_duration_counts[rel][q] += 1
                global_chord_duration_counts[q] += 1

        # Lead DNA only learns from a separated/pitched source above confidence gate.
        if _accepted(s, "lead"):
            melody = sorted(s.melody_events, key=lambda e: float(e.get("start_s", 0.0)))
            if melody:
                midis = [int(e["midi"]) for e in melody]
                sorted_midis = sorted(midis)
                median_midis.append(float(sorted_midis[len(sorted_midis) // 2]))
                melodic_ranges.append(float(max(midis) - min(midis)))
                beat_s = 60.0 / max(float(s.tempo_bpm), 1.0)

                for event in melody:
                    rel_pc = (int(event["midi"]) - int(s.tonic_pc)) % 12
                    relative_pitch_counts[rel_pc] += 1
                    dur_beats = float(event["duration_s"]) / beat_s
                    rhythm_counts[_nearest(dur_beats, RHYTHM_BINS)] += 1

                for a, b in zip(melody, melody[1:]):
                    interval = int(b["midi"]) - int(a["midi"])
                    if abs(interval) <= 24:
                        interval_counts[max(-12, min(12, interval))] += 1

                phrases = _split_phrases(melody, s.tempo_bpm)
                for p_idx, phrase in enumerate(phrases):
                    phrase_note_counts[len(phrase)] += 1
                    phrase_start = float(phrase[0]["start_s"])
                    phrase_end = float(phrase[-1]["start_s"]) + float(phrase[-1]["duration_s"])
                    phrase_beats = (phrase_end - phrase_start) / beat_s
                    phrase_beat_counts[_nearest(phrase_beats, PHRASE_BINS)] += 1

                    if p_idx > 0:
                        prev = phrases[p_idx - 1]
                        prev_end = float(prev[-1]["start_s"]) + float(prev[-1]["duration_s"])
                        rest_beats = max(0.0, phrase_start - prev_end) / beat_s
                        if rest_beats > 0.05:
                            phrase_rest_counts[_nearest(rest_beats, RHYTHM_BINS)] += 1

                    if len(phrase) >= 4:
                        for i in range(len(phrase) - 3):
                            window = phrase[i : i + 4]
                            intervals = tuple(
                                max(
                                    -12,
                                    min(
                                        12,
                                        int(window[j + 1]["midi"]) - int(window[j]["midi"]),
                                    ),
                                )
                                for j in range(3)
                            )
                            rhythms = tuple(
                                _nearest(float(note["duration_s"]) / beat_s, RHYTHM_BINS)
                                for note in window
                            )
                            pattern = (intervals, rhythms)
                            motif_counts[pattern] += 1
                            motif_support[pattern].add(song_id)

        if _accepted(s, "bass"):
            bass = sorted(s.bass_events, key=lambda e: float(e.get("start_s", 0.0)))
            if bass:
                beat_s = 60.0 / max(float(s.tempo_bpm), 1.0)
                midis = [int(e["midi"]) for e in bass]
                bass_registers.append(float(sorted(midis)[len(midis) // 2]))
                for event in bass:
                    bass_relative_pc_counts[(int(event["midi"]) - int(s.tonic_pc)) % 12] += 1
                    bass_rhythm_counts[
                        _nearest(float(event["duration_s"]) / beat_s, RHYTHM_BINS)
                    ] += 1
                for a, b in zip(bass, bass[1:]):
                    diff = int(b["midi"]) - int(a["midi"])
                    bass_interval_counts[max(-12, min(12, diff))] += 1

        if _accepted(s, "rhythm"):
            rp = s.rhythm_pattern or {}
            for role in ("kick", "snare", "hat"):
                for step, count in (rp.get(role, {}) or {}).items():
                    drum_steps[role][int(step)] += int(count)
            try:
                groove_densities.append(float(rp.get("density", 0.0)))
            except Exception:
                pass

        if _accepted(s, "texture"):
            tp = s.texture_pattern or {}
            for step, count in (tp.get("pulse_steps", {}) or {}).items():
                texture_steps[int(step)] += int(count)
            try:
                texture_densities.append(float(tp.get("onset_density", 0.0)))
                texture_brightness.append(float(tp.get("brightness", 0.0)))
            except Exception:
                pass

        if s.section_bars:
            for bars in s.section_bars:
                section_bar_counts[int(bars)] += 1

        total_bars = float(s.duration_s) * float(s.tempo_bpm) / 240.0
        if total_bars > 0:
            total_bar_estimates.append(total_bars)

    # Safe fallbacks only when a role genuinely had no accepted examples.
    if not mode_counts:
        mode_counts["major"] = 1
        key_counts["C major"] = 1
    if harmony_weight <= 0:
        relative_chroma = [1.0 / 12.0] * 12
    else:
        relative_chroma = [v / harmony_weight for v in relative_chroma]
        chroma_sum = sum(relative_chroma) + 1e-9
        relative_chroma = [v / chroma_sum for v in relative_chroma]

    if not global_chord_duration_counts:
        global_chord_duration_counts[4.0] = 1
    if not chord_counts:
        chord_counts.update({"0:maj": 4, "5:maj": 2, "7:maj": 2})
        starts["0:maj"] = 1
        transitions["0:maj"]["5:maj"] += 1
        transitions["5:maj"]["7:maj"] += 1
        transitions["7:maj"]["0:maj"] += 1

    if not rhythm_counts:
        rhythm_counts.update({0.5: 2, 1.0: 4, 2.0: 1})
    if not interval_counts:
        interval_counts.update({0: 1, 2: 2, -2: 2, 1: 1, -1: 1})
    if not bass_rhythm_counts:
        bass_rhythm_counts.update({1.0: 2, 2.0: 2, 4.0: 1})
    if not bass_interval_counts:
        bass_interval_counts.update({0: 3, 5: 1, -5: 1, 2: 1, -2: 1})
    if not section_bar_counts:
        section_bar_counts[8] = 1

    median_midi_mean, median_midi_std = _mean_std(median_midis, 67.0)
    melodic_range_mean, melodic_range_std = _mean_std(melodic_ranges, 14.0)
    bass_register_mean, bass_register_std = _mean_std(bass_registers, 40.0)
    total_bars_mean, total_bars_std = _mean_std(total_bar_estimates, 64.0)
    groove_density_mean, groove_density_std = _mean_std(groove_densities, 2.5)
    texture_density_mean, texture_density_std = _mean_std(texture_densities, 1.5)
    texture_brightness_mean, texture_brightness_std = _mean_std(texture_brightness, 0.45)

    confidence_report = {}
    for role in ROLE_GATES:
        mean_conf, std_conf = _mean_std(confidence_values[role], 0.0)
        confidence_report[role] = {
            "gate": ROLE_GATES[role],
            "accepted_songs": int(accepted_counts[role]),
            "mean": round(mean_conf, 4),
            "std": round(std_conf, 4),
        }

    return {
        "schema": "pcm-style-v0.3",
        "model_name": model_name,
        "song_count": len(songs),
        "source_aware": True,
        "stats": {
            "tempo_bpm": {"mean": round(tempo_mean, 3), "std": round(tempo_std, 3)},
            "duration_s": {"mean": round(duration_mean, 3), "std": round(duration_std, 3)},
            "energy": {"mean": round(energy_mean, 5), "std": round(energy_std, 5)},
            "brightness": {"mean": round(brightness_mean, 5), "std": round(brightness_std, 5)},
            "onset_density": {"mean": round(onset_mean, 5), "std": round(onset_std, 5)},
        },
        "role_confidence": confidence_report,
        "mode_distribution": dict(mode_counts),
        "key_distribution": dict(key_counts),
        "relative_chroma": [round(float(v), 6) for v in relative_chroma],

        # Compatibility fields used by the composer.
        "chord_counts": dict(chord_counts),
        "start_chords": dict(starts),
        "chord_transitions": {k: dict(v) for k, v in transitions.items()},

        "lead_dna": {
            "interval_counts": _counter_to_str(interval_counts),
            "rhythm_counts": _counter_to_str(rhythm_counts),
            "relative_pitch_class_counts": _counter_to_str(relative_pitch_counts),
            "phrase_note_counts": _counter_to_str(phrase_note_counts),
            "phrase_beat_counts": _counter_to_str(phrase_beat_counts),
            "phrase_rest_counts": _counter_to_str(phrase_rest_counts),
            "motifs": _pattern_library(motif_counts, motif_support),
            "median_midi": {
                "mean": round(median_midi_mean, 3),
                "std": round(median_midi_std, 3),
            },
            "melodic_range": {
                "mean": round(melodic_range_mean, 3),
                "std": round(melodic_range_std, 3),
            },
        },
        # Alias kept so older internal helpers can still read the role.
        "melody_dna": {
            "interval_counts": _counter_to_str(interval_counts),
            "rhythm_counts": _counter_to_str(rhythm_counts),
            "relative_pitch_class_counts": _counter_to_str(relative_pitch_counts),
            "phrase_note_counts": _counter_to_str(phrase_note_counts),
            "phrase_beat_counts": _counter_to_str(phrase_beat_counts),
            "phrase_rest_counts": _counter_to_str(phrase_rest_counts),
            "motifs": _pattern_library(motif_counts, motif_support),
            "median_midi": {
                "mean": round(median_midi_mean, 3),
                "std": round(median_midi_std, 3),
            },
            "melodic_range": {
                "mean": round(melodic_range_mean, 3),
                "std": round(melodic_range_std, 3),
            },
        },
        "bass_dna": {
            "interval_counts": _counter_to_str(bass_interval_counts),
            "rhythm_counts": _counter_to_str(bass_rhythm_counts),
            "relative_pitch_class_counts": _counter_to_str(bass_relative_pc_counts),
            "median_midi": {
                "mean": round(bass_register_mean, 3),
                "std": round(bass_register_std, 3),
            },
        },
        "harmony_dna": {
            "chord_duration_counts": {
                chord: _counter_to_str(counter)
                for chord, counter in chord_duration_counts.items()
            },
            "global_chord_duration_counts": _counter_to_str(global_chord_duration_counts),
            "progression_2grams": _ngram_library(progression_ngrams[2]),
            "progression_3grams": _ngram_library(progression_ngrams[3]),
            "progression_4grams": _ngram_library(progression_ngrams[4]),
            "cadences": _ngram_library(cadence_counts, limit=48),
        },
        "rhythm_dna": {
            "kick_steps": _counter_to_str(drum_steps["kick"]),
            "snare_steps": _counter_to_str(drum_steps["snare"]),
            "hat_steps": _counter_to_str(drum_steps["hat"]),
            "density": {
                "mean": round(groove_density_mean, 4),
                "std": round(groove_density_std, 4),
            },
        },
        "texture_dna": {
            "pulse_steps": _counter_to_str(texture_steps),
            "onset_density": {
                "mean": round(texture_density_mean, 4),
                "std": round(texture_density_std, 4),
            },
            "brightness": {
                "mean": round(texture_brightness_mean, 4),
                "std": round(texture_brightness_std, 4),
            },
        },
        "form_dna": {
            "section_bar_counts": _counter_to_str(section_bar_counts),
            "total_bars": {
                "mean": round(total_bars_mean, 3),
                "std": round(total_bars_std, 3),
            },
        },
        "songs": [s.to_dict() for s in songs],
    }


def save_style_model(model: Dict, path: str | Path) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(model, indent=2, ensure_ascii=False), encoding="utf-8")


def load_style_model(path: str | Path) -> Dict:
    return json.loads(Path(path).read_text(encoding="utf-8"))
