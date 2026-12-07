from __future__ import annotations

from collections import Counter
from statistics import median
from typing import Dict, List, Optional, Sequence, Tuple
import math

import librosa
import numpy as np
from scipy.signal import butter, sosfiltfilt

from .audio_analysis import NOTE_NAMES
from .fingerprint import build_fingerprint
from .style_model import _accepted


def clip01(value: float) -> float:
    return float(max(0.0, min(1.0, value)))


def scale_relative_pcs(mode: str) -> set[int]:
    if str(mode).lower() == "minor":
        return {0, 2, 3, 5, 7, 8, 10}
    return {0, 2, 4, 5, 7, 9, 11}


def scale_absolute_pcs(tonic_pc: int, mode: str) -> set[int]:
    return {(int(tonic_pc) + x) % 12 for x in scale_relative_pcs(mode)}


def _pc_salience_score(distribution: np.ndarray, tonic_pc: int) -> float:
    values = np.asarray(distribution, dtype=float).reshape(-1)
    if values.size != 12 or float(values.sum()) <= 1e-12:
        return 0.0
    values = np.maximum(values, 0.0)
    peak = float(values.max()) + 1e-12
    tonic = float(values[int(tonic_pc) % 12]) / peak
    fifth = float(values[(int(tonic_pc) + 7) % 12]) / peak
    return clip01(0.78 * tonic + 0.22 * fifth)


def _chroma_distribution(chroma: np.ndarray) -> np.ndarray:
    chroma = np.asarray(chroma, dtype=float)
    if chroma.size == 0 or chroma.ndim != 2 or chroma.shape[0] != 12:
        return np.zeros(12, dtype=float)
    values = np.maximum(chroma.mean(axis=1), 0.0)
    total = float(values.sum())
    if total <= 1e-12:
        return np.zeros(12, dtype=float)
    return values / total


def _downbeat_distribution(
    chroma: np.ndarray,
    beat_frames: Sequence[int],
) -> np.ndarray:
    chroma = np.asarray(chroma, dtype=float)
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)
    if (
        chroma.size == 0
        or chroma.ndim != 2
        or chroma.shape[0] != 12
        or beats.size < 4
    ):
        return np.zeros(12, dtype=float)

    windows = []
    for i in range(0, len(beats), 4):
        frame = int(beats[i])
        a = max(0, frame - 2)
        b = min(chroma.shape[1], frame + 3)
        if b > a:
            windows.append(chroma[:, a:b])

    if not windows:
        return np.zeros(12, dtype=float)

    merged = np.concatenate(windows, axis=1)
    return _chroma_distribution(merged)


def _split_melody_phrases(
    melody_events: Sequence[Dict],
    tempo_bpm: float,
) -> List[List[Dict]]:
    events = sorted(
        [e for e in melody_events if isinstance(e, dict)],
        key=lambda e: float(e.get("start_s", 0.0)),
    )
    if not events:
        return []

    beat_s = 60.0 / max(float(tempo_bpm), 1.0)
    gap_threshold = max(0.30, beat_s * 0.72)
    phrases: List[List[Dict]] = []
    current: List[Dict] = [events[0]]

    for event in events[1:]:
        prev = current[-1]
        prev_end = (
            float(prev.get("start_s", 0.0))
            + float(prev.get("duration_s", 0.0))
        )
        gap = float(event.get("start_s", 0.0)) - prev_end
        if gap > gap_threshold or len(current) >= 32:
            if current:
                phrases.append(current)
            current = [event]
        else:
            current.append(event)

    if current:
        phrases.append(current)
    return phrases


def _lead_ending_distribution(
    melody_events: Sequence[Dict],
    tempo_bpm: float,
) -> np.ndarray:
    phrases = _split_melody_phrases(melody_events, tempo_bpm)
    counts = np.zeros(12, dtype=float)
    for phrase in phrases:
        if not phrase:
            continue
        try:
            note = int(phrase[-1].get("midi", 60)) % 12
        except Exception:
            continue
        counts[note] += 1.0

    total = float(counts.sum())
    if total <= 1e-12:
        return counts
    return counts / total


def resolve_relative_minor(
    tonic_pc: int,
    mode: str,
    harmony_chroma: np.ndarray,
    bass_signal: np.ndarray,
    sr: int,
    beat_frames: Sequence[int],
    melody_events: Sequence[Dict],
    tempo_bpm: float,
    hop_length: int = 512,
    minor_prior: float = 0.10,
) -> Tuple[int, str, Dict]:
    """Disambiguate a detected major key from its relative minor.

    Major and relative minor share the same pitch collection, so chroma-template
    matching alone is often ambiguous. This resolver looks at tonic emphasis in
    the low end, downbeats, global harmonic energy and phrase endings. A modest
    minor prior is applied for the Psytrance profile, but strong major evidence
    can still keep the original major center.
    """
    tonic_pc = int(tonic_pc) % 12
    mode = str(mode).lower()

    if mode != "major":
        return tonic_pc, mode, {
            "applied": False,
            "reason": "initial mode is not major",
            "selected_tonic_pc": tonic_pc,
            "selected_mode": mode,
        }

    relative_minor = (tonic_pc + 9) % 12

    overall = _chroma_distribution(harmony_chroma)
    downbeats = _downbeat_distribution(harmony_chroma, beat_frames)

    try:
        bass_chroma = librosa.feature.chroma_stft(
            y=np.asarray(bass_signal, dtype=np.float32),
            sr=sr,
            hop_length=hop_length,
            n_fft=4096,
        )
        bass_dist = _chroma_distribution(bass_chroma)
    except Exception:
        bass_dist = np.zeros(12, dtype=float)

    lead_end = _lead_ending_distribution(
        melody_events,
        tempo_bpm,
    )

    evidence = {
        "overall": overall,
        "bass": bass_dist,
        "downbeats": downbeats,
        "lead_endings": lead_end,
    }
    weights = {
        "overall": 0.20,
        "bass": 0.38,
        "downbeats": 0.27,
        "lead_endings": 0.15,
    }

    def score(candidate_pc: int) -> Tuple[float, Dict[str, float]]:
        parts = {
            name: _pc_salience_score(dist, candidate_pc)
            for name, dist in evidence.items()
        }
        total = sum(
            weights[name] * parts[name]
            for name in weights
        )
        return float(total), parts

    major_score, major_parts = score(tonic_pc)
    minor_score_raw, minor_parts = score(relative_minor)
    minor_score = minor_score_raw + float(minor_prior)

    # Keep a clearly-supported major center. Otherwise, ambiguous shared-scale
    # material resolves toward the relative minor in the Psytrance profile.
    switch_to_minor = (
        minor_score >= major_score - 0.015
        or minor_parts["bass"] >= major_parts["bass"] + 0.12
        or minor_parts["downbeats"] >= major_parts["downbeats"] + 0.16
    )

    selected_pc = relative_minor if switch_to_minor else tonic_pc
    selected_mode = "minor" if switch_to_minor else "major"

    return selected_pc, selected_mode, {
        "applied": True,
        "initial": {
            "tonic_pc": tonic_pc,
            "tonic": NOTE_NAMES[tonic_pc],
            "mode": "major",
        },
        "relative_minor": {
            "tonic_pc": relative_minor,
            "tonic": NOTE_NAMES[relative_minor],
            "mode": "minor",
        },
        "major_score": round(float(major_score), 4),
        "minor_score_raw": round(float(minor_score_raw), 4),
        "minor_prior": round(float(minor_prior), 4),
        "minor_score": round(float(minor_score), 4),
        "major_evidence": {
            k: round(float(v), 4)
            for k, v in major_parts.items()
        },
        "minor_evidence": {
            k: round(float(v), 4)
            for k, v in minor_parts.items()
        },
        "selected_tonic_pc": selected_pc,
        "selected_tonic": NOTE_NAMES[selected_pc],
        "selected_mode": selected_mode,
        "switched_to_relative_minor": bool(switch_to_minor),
    }


def _band_filter(
    y: np.ndarray,
    sr: int,
    low: Optional[float],
    high: Optional[float],
) -> np.ndarray:
    if y.size < 64:
        return np.asarray(y, dtype=np.float32)
    nyq = sr / 2.0
    if low is None:
        wn = min(0.99, float(high) / nyq)
        sos = butter(4, wn, btype="lowpass", output="sos")
    elif high is None:
        wn = max(0.001, float(low) / nyq)
        sos = butter(4, wn, btype="highpass", output="sos")
    else:
        lo = max(0.001, float(low) / nyq)
        hi = min(0.99, float(high) / nyq)
        if hi <= lo:
            return np.asarray(y, dtype=np.float32)
        sos = butter(4, [lo, hi], btype="bandpass", output="sos")
    try:
        return sosfiltfilt(sos, y).astype(np.float32)
    except Exception:
        return np.asarray(y, dtype=np.float32)


def estimate_downbeat_offset(
    y: np.ndarray,
    sr: int,
    beat_frames: Sequence[int],
    hop_length: int = 512,
) -> int:
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)
    if beats.size < 8:
        return 0

    try:
        low = _band_filter(np.asarray(y, dtype=np.float32), sr, None, 190.0)
        onset = librosa.onset.onset_strength(
            y=low,
            sr=sr,
            hop_length=hop_length,
        )
        scores = [0.0, 0.0, 0.0, 0.0]
        counts = [0, 0, 0, 0]
        for i, frame in enumerate(beats):
            frame = int(max(0, min(len(onset) - 1, frame)))
            scores[i % 4] += float(onset[frame])
            counts[i % 4] += 1
        normalized = [
            scores[i] / max(1, counts[i])
            for i in range(4)
        ]
        return int(max(range(4), key=lambda i: normalized[i]))
    except Exception:
        return 0


def make_bar_aligned_scan(
    y: np.ndarray,
    sr: int,
    beat_frames: Sequence[int],
    scan_seconds: float,
    hop_length: int = 512,
) -> Tuple[np.ndarray, List[Dict], int]:
    """Create a scan made only of whole, downbeat-aligned bar blocks.

    Every block starts on the detected bar phase and has a whole number of
    4/4 bars. Concatenating blocks therefore preserves the 16-step phase used
    later by the groove learner.
    """
    y = np.asarray(y, dtype=np.float32)
    duration = len(y) / float(sr)
    scan_seconds = max(24.0, float(scan_seconds))
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)

    if duration <= scan_seconds + 1.0 or beats.size < 24:
        return y.copy(), [
            {
                "start_s": 0.0,
                "duration_s": round(duration, 3),
                "bars": round((beats.size / 4.0), 2),
                "aligned": beats.size >= 8,
                "full_track": True,
            }
        ], 0

    downbeat_offset = estimate_downbeat_offset(
        y,
        sr,
        beats,
        hop_length=hop_length,
    )

    beat_times = librosa.frames_to_time(
        beats,
        sr=sr,
        hop_length=hop_length,
    )
    if len(beat_times) >= 2:
        median_beat_s = float(np.median(np.diff(beat_times)))
    else:
        median_beat_s = 0.45
    bar_s = max(0.8, median_beat_s * 4.0)

    fractions = [0.08, 0.34, 0.66, 0.90]
    ideal_bars = scan_seconds / max(1.0, len(fractions) * bar_s)
    choices = [4, 8, 12, 16]
    bars_per_piece = min(choices, key=lambda x: abs(x - ideal_bars))

    pieces: List[np.ndarray] = []
    meta: List[Dict] = []
    total_samples = 0
    max_samples = int(round(scan_seconds * sr))

    valid_starts = [
        i
        for i in range(len(beats))
        if i >= downbeat_offset
        and (i - downbeat_offset) % 4 == 0
        and i + bars_per_piece * 4 < len(beats)
    ]
    if not valid_starts:
        return y[:max_samples].copy(), [
            {
                "start_s": 0.0,
                "duration_s": round(min(duration, scan_seconds), 3),
                "bars": None,
                "aligned": False,
            }
        ], downbeat_offset

    for frac in fractions:
        target_frame = int(round((len(y) / hop_length) * frac))
        start_i = min(
            valid_starts,
            key=lambda i: abs(int(beats[i]) - target_frame),
        )
        end_i = start_i + bars_per_piece * 4
        a = int(beats[start_i] * hop_length)
        b = int(beats[end_i] * hop_length)
        a = max(0, min(len(y) - 1, a))
        b = max(a + 1, min(len(y), b))
        piece = y[a:b]

        if total_samples + len(piece) > max_samples:
            # Never cut a block mid-bar. Stop instead of destroying phase.
            break

        pieces.append(piece)
        total_samples += len(piece)
        meta.append(
            {
                "start_s": round(a / float(sr), 3),
                "duration_s": round((b - a) / float(sr), 3),
                "bars": bars_per_piece,
                "aligned": True,
                "downbeat_offset": downbeat_offset,
            }
        )

    if not pieces:
        i = valid_starts[len(valid_starts) // 2]
        end_i = min(len(beats) - 1, i + 4 * 4)
        a = int(beats[i] * hop_length)
        b = int(beats[end_i] * hop_length)
        pieces = [y[a:b]]
        meta = [
            {
                "start_s": round(a / float(sr), 3),
                "duration_s": round((b - a) / float(sr), 3),
                "bars": 4,
                "aligned": True,
                "downbeat_offset": downbeat_offset,
            }
        ]

    return np.concatenate(pieces), meta, downbeat_offset


def _smooth_optional_midis(
    track: List[Optional[int]],
) -> List[Optional[int]]:
    out = list(track)
    for i in range(1, len(out) - 1):
        if (
            out[i] is None
            and out[i - 1] is not None
            and out[i + 1] == out[i - 1]
        ):
            out[i] = out[i - 1]

    # Correct isolated octave glitches only. A real, sustained leap and a
    # chromatic semitone are compositional data, not errors to median-filter.
    original = list(out)
    for i in range(1, len(out) - 1):
        if (original[i] is not None and original[i-1] is not None
                and original[i-1] == original[i+1]
                and abs(int(original[i]) - int(original[i-1])) in (12, 24)):
            out[i] = original[i-1]
    return out


def extract_monophonic_candidate(
    y: np.ndarray,
    sr: int,
    tonic_pc: Optional[int],
    mode: Optional[str],
    hop_length: int = 512,
) -> Tuple[List[Dict], float, Dict]:
    """Key-independent pYIN candidate. Quality is heuristic, not accuracy."""
    y = np.asarray(y, dtype=np.float32)
    if y.size < sr or float(np.sqrt(np.mean(y * y) + 1e-12)) < 1e-5:
        return [], 0.0, {
            "coverage": 0.0,
            "voiced_probability": 0.0,
            "tonal_consistency": 0.0,
            "continuity": 0.0,
        }

    try:
        f0, voiced_flag, voiced_prob = librosa.pyin(
            y,
            fmin=float(librosa.note_to_hz("C3")),
            fmax=float(librosa.note_to_hz("C7")),
            sr=sr,
            frame_length=2048,
            hop_length=hop_length,
        )
    except Exception:
        return [], 0.0, {
            "coverage": 0.0,
            "voiced_probability": 0.0,
            "tonal_consistency": 0.0,
            "continuity": 0.0,
        }

    f0 = np.asarray(f0)
    voiced_flag = np.asarray(voiced_flag, dtype=bool)
    voiced_prob = np.asarray(voiced_prob, dtype=float)
    allowed = scale_absolute_pcs(tonic_pc, mode) if tonic_pc is not None and mode else None

    raw: List[Optional[int]] = []
    probs: List[float] = []
    for i, hz in enumerate(f0):
        if (
            i >= len(voiced_flag)
            or not bool(voiced_flag[i])
            or not np.isfinite(hz)
            or float(hz) <= 0
            or not np.isfinite(voiced_prob[i])
            or voiced_prob[i] < .20
        ):
            raw.append(None)
            continue
        midi = int(round(float(librosa.hz_to_midi(float(hz)))))
        if not (48 <= midi <= 96):
            raw.append(None)
            continue
        raw.append(midi)
        if i < len(voiced_prob) and np.isfinite(voiced_prob[i]):
            probs.append(float(voiced_prob[i]))

    raw = _smooth_optional_midis(raw)
    frame_s = hop_length / float(sr)

    events: List[Dict] = []
    start = None
    current = None

    def close(end_idx: int) -> None:
        nonlocal start, current
        if start is None or current is None:
            start = None
            current = None
            return
        duration = (end_idx - start) * frame_s
        if duration >= 0.085:
            events.append(
                {
                    "midi": int(current),
                    "start_s": round(start * frame_s, 4),
                    "duration_s": round(duration, 4),
                }
            )
        start = None
        current = None

    for i, note in enumerate(raw):
        if note is None:
            close(i)
            continue
        if current is None:
            current = note
            start = i
        elif note == current:
            pass
        else:
            close(i)
            current = note
            start = i
    close(len(raw))

    voiced_notes = [x for x in raw if x is not None]
    coverage = len(voiced_notes) / max(1, len(raw))
    mean_prob = float(np.mean(probs)) if probs else 0.0
    tonal_consistency = (
        sum(1 for n in voiced_notes if n % 12 in allowed)
        / max(1, len(voiced_notes))
    ) if allowed is not None else None

    continuity_checks = []
    previous = None
    for note in raw:
        if note is None:
            continue
        if previous is not None:
            continuity_checks.append(abs(int(note) - int(previous)) <= 5)
        previous = note
    continuity = (
        sum(1 for ok in continuity_checks if ok)
        / max(1, len(continuity_checks))
    )

    durations = [float(e["duration_s"]) for e in events]
    median_duration = float(np.median(durations)) if durations else 0.0
    duration_score = clip01(median_duration / 0.24)
    coverage_score = clip01(coverage / 0.10)
    confidence = clip01(
        0.50 * mean_prob
        + 0.25 * continuity
        + 0.10 * duration_score
        + 0.15 * coverage_score
    )
    if not events:
        confidence = 0.0

    return events, confidence, {
        "coverage": round(float(coverage), 4),
        "voiced_probability": round(float(mean_prob), 4),
        "tonal_consistency": round(float(tonal_consistency), 4) if tonal_consistency is not None else None,
        "key_independent_quality": True,
        "continuity": round(float(continuity), 4),
        "median_duration_s": round(float(median_duration), 4),
        "event_count": len(events),
    }


def choose_lead_candidate(
    vocal: np.ndarray,
    instrumental_harmonic: np.ndarray,
    sr: int,
    tonic_pc: Optional[int],
    mode: Optional[str],
) -> Tuple[List[Dict], float, Dict]:
    candidates = {
        "vocal_stem": np.asarray(vocal, dtype=np.float32),
        "instrumental_mid": _band_filter(
            instrumental_harmonic,
            sr,
            180.0,
            3600.0,
        ),
        "instrumental_high": _band_filter(
            instrumental_harmonic,
            sr,
            420.0,
            6500.0,
        ),
    }

    results = {}
    candidate_events: Dict[str, List[Dict]] = {}
    best_name = None
    best_events: List[Dict] = []
    best_conf = -1.0

    for name, signal in candidates.items():
        events, confidence, diagnostics = extract_monophonic_candidate(
            signal,
            sr,
            tonic_pc,
            mode,
        )
        candidate_events[name] = events
        results[name] = {
            "confidence": round(float(confidence), 4),
            **diagnostics,
        }
        if confidence > best_conf:
            best_conf = confidence
            best_name = name
            best_events = events

    # Instrumental candidates get a tiny tie-break bonus in instrumental music.
    inst_best = max(
        (
            ("instrumental_mid", results["instrumental_mid"]["confidence"]),
            ("instrumental_high", results["instrumental_high"]["confidence"]),
        ),
        key=lambda x: x[1],
    )
    vocal_conf = results["vocal_stem"]["confidence"]
    if inst_best[1] + 0.035 >= vocal_conf:
        best_name = inst_best[0]
        best_conf = float(inst_best[1])
        best_events = candidate_events[best_name]

    return best_events, clip01(best_conf), {
        "version": "2.1",
        "selected": best_name,
        "candidates": results,
    }


def _diatonic_triads(mode: str) -> List[Tuple[int, str]]:
    if str(mode).lower() == "minor":
        # Natural minor. ii° is intentionally excluded because the current MIDI
        # harmony engine only voices major/minor triads.
        return [
            (0, "min"),
            (3, "maj"),
            (5, "min"),
            (7, "min"),
            (8, "maj"),
            (10, "maj"),
        ]
    # vii° excluded for the same reason.
    return [
        (0, "maj"),
        (2, "min"),
        (4, "min"),
        (5, "maj"),
        (7, "maj"),
        (9, "min"),
    ]


def estimate_tonal_field_chords(
    chroma: np.ndarray,
    tonic_pc: int,
    mode: str,
    beat_frames: Sequence[int],
    window_beats: int = 16,
) -> Tuple[List[str], List[str], List[Dict], Dict]:
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)
    if chroma.size == 0:
        return [], [], [], {}

    allowed = scale_absolute_pcs(tonic_pc, mode)
    triads = _diatonic_triads(mode)
    templates = []
    for rel_root, quality in triads:
        root = (tonic_pc + rel_root) % 12
        third = 3 if quality == "min" else 4
        pcs = {root, (root + third) % 12, (root + 7) % 12}
        vector = np.zeros(12, dtype=float)
        for pc in pcs:
            vector[pc] = 1.0
        vector /= np.linalg.norm(vector) + 1e-9
        templates.append((rel_root, quality, root, vector))

    events: List[Dict] = []
    if len(beats) >= window_beats + 1:
        windows = []
        for i in range(0, len(beats) - 1, window_beats):
            j = min(i + window_beats, len(beats) - 1)
            if j <= i:
                continue
            windows.append((beats[i], beats[j], float(j - i)))
    else:
        windows = [(0, chroma.shape[1], 16.0)]

    for start, end, duration_beats in windows:
        start = max(0, min(chroma.shape[1] - 1, int(start)))
        end = max(start + 1, min(chroma.shape[1], int(end)))
        vector = np.asarray(chroma[:, start:end].mean(axis=1), dtype=float)
        norm = np.linalg.norm(vector)
        if norm <= 1e-9:
            continue
        vector /= norm

        best = max(
            templates,
            key=lambda item: float(np.dot(vector, item[3])),
        )
        rel_root, quality, root, _ = best
        rel = f"{rel_root}:{quality}"
        label = f"{NOTE_NAMES[root]}{'m' if quality == 'min' else ''}"

        if events and events[-1]["relative"] == rel:
            events[-1]["duration_beats"] = round(
                float(events[-1]["duration_beats"]) + duration_beats,
                3,
            )
        else:
            events.append(
                {
                    "label": label,
                    "relative": rel,
                    "duration_beats": round(duration_beats, 3),
                }
            )

    chroma_mean = np.asarray(chroma.mean(axis=1), dtype=float)
    total = float(chroma_mean.sum()) + 1e-9
    scale_energy = float(
        sum(chroma_mean[pc] for pc in allowed) / total
    )
    chromaticity = clip01(1.0 - scale_energy)

    rel_energy = []
    for rel in range(12):
        rel_energy.append(
            float(chroma_mean[(tonic_pc + rel) % 12])
        )
    rel_energy = np.asarray(rel_energy, dtype=float)
    rel_energy /= float(rel_energy.sum()) + 1e-9

    entropy = -float(
        np.sum(
            [
                p * math.log(max(p, 1e-12))
                for p in rel_energy
                if p > 0
            ]
        )
    )
    entropy_norm = entropy / math.log(12.0)
    stability = clip01(
        0.62 * scale_energy
        + 0.38 * (1.0 - entropy_norm)
    )

    tonal_field = {
        "allowed_relative_pcs": sorted(scale_relative_pcs(mode)),
        "relative_pitch_energy": [
            round(float(v), 6)
            for v in rel_energy
        ],
        "scale_energy": round(scale_energy, 5),
        "chromaticity": round(chromaticity, 5),
        "stability": round(stability, 5),
        "chord_window_beats": int(window_beats),
        "chord_changes": max(0, len(events) - 1),
    }

    return (
        [e["label"] for e in events],
        [e["relative"] for e in events],
        events,
        tonal_field,
    )


def _grid_beat_position(time_s: float, segment: Dict) -> float:
    times = np.asarray(segment.get("beat_times_s", []), dtype=float)
    positions = np.asarray(segment.get("beat_positions", []), dtype=float)
    period = float(segment["beat_period_s"])
    if times.size >= 2:
        if time_s < times[0]:
            position = positions[0] + (time_s - times[0]) / period
        elif time_s > times[-1]:
            position = positions[-1] + (time_s - times[-1]) / period
        else:
            position = float(np.interp(time_s, times, positions))
    else:
        position = (time_s - float(segment["start_s"])) / period + float(segment["start_beat"])
    return float(position - segment.get("phase_offset_beats", 0.0))


def quantize_rhythm_step(time_s: float, tempo: float, grid: Optional[Dict] = None) -> int:
    segments = (grid or {}).get("segments", [])
    segment = next((s for s in segments if float(s["start_s"]) <= time_s < float(s["end_s"])), None)
    if segment is None and segments:
        segment = segments[0] if time_s < segments[0]["start_s"] else segments[-1]
    beat = (_grid_beat_position(time_s, segment) if segment is not None
            else time_s * max(float(tempo), 1.0) / 60.0)
    return int(round(beat * 4.0)) % 16


def _make_rhythm_grid(kick_times: Sequence[float], duration: float, tempo: float,
                      beat_times: Sequence[float], scan_segments: Sequence[Dict]) -> Dict:
    # Reset at excerpt boundaries. A single rounded BPM accumulates phase error
    # across 90 seconds and across concatenated blocks of different lengths.
    beat_times = np.asarray(beat_times, dtype=float)
    boundaries = np.cumsum([0.] + [float(s.get("duration_s", 0.)) for s in scan_segments])
    if len(boundaries) < 2 or boundaries[-1] <= 0:
        boundaries = np.asarray([0., duration])
    boundaries[-1] = duration
    segments, start_beat = [], 0.
    for i, (a, b) in enumerate(zip(boundaries[:-1], boundaries[1:])):
        local = beat_times[(beat_times >= a) & (beat_times < b)]
        period = 60. / max(float(tempo), 1.)
        if local.size >= 2:
            observed = float(np.median(np.diff(local)))
            if .5 * period <= observed <= 1.5 * period:
                period = observed
        first_index = int(round((local[0] - a) / period)) if local.size else 0
        segment = {"start_s": float(a), "end_s": float(b), "start_beat": start_beat,
                   "beat_period_s": period, "beat_times_s": local.tolist(),
                   "beat_positions": (np.arange(len(local)) + start_beat + first_index).tolist(),
                   "phase_offset_beats": 0., "phase_confidence": 0.}
        local_kicks = [t for t in kick_times if a <= t < b]
        if len(local_kicks) >= 3:
            positions = np.asarray([_grid_beat_position(t, segment) for t in local_kicks])
            circular = np.mean(np.exp(2j * np.pi * positions))
            confidence = float(abs(circular))
            segment["phase_confidence"] = confidence
            if confidence >= .55:
                segment["phase_offset_beats"] = float(np.angle(circular) / (2 * np.pi))
        segments.append(segment)
        bars = scan_segments[i].get("bars") if i < len(scan_segments) else None
        start_beat += float(bars) * 4. if bars is not None else (b - a) / period
    measured = [s["phase_confidence"] for s in segments if s["phase_confidence"] > 0.]
    return {"version": "1", "method": "observed beats; per-excerpt kick phase",
            "phase_confidence": float(np.mean(measured)) if measured else 0., "segments": segments}


def rhythm_pattern_style_aware(
    percussive: np.ndarray,
    sr: int,
    tempo: float,
    hop_length: int = 512,
    beat_frames: Sequence[int] = (),
    scan_segments: Sequence[Dict] = (),
) -> Tuple[Dict, float]:
    if percussive.size == 0:
        return {
            "kick": {},
            "snare": {},
            "hat": {},
            "density": 0.0,
            "four_on_floor_score": 0.0,
        }, 0.0

    beat_s = 60.0 / max(float(tempo), 1.0)
    bands = {
        "kick": _band_filter(percussive, sr, None, 190.0),
        "snare": _band_filter(percussive, sr, 180.0, 5200.0),
        "hat": _band_filter(percussive, sr, 4800.0, None),
    }
    role_frames: Dict[str, List[int]] = {}
    onset_envelopes = {}

    for role, signal in bands.items():
        band_rms = float(np.sqrt(np.mean(signal.astype(float) ** 2)))
        mix_rms = float(np.sqrt(np.mean(percussive.astype(float) ** 2)))
        if band_rms < max(1e-7, .02 * mix_rms):
            # Per-band normalization otherwise turns filter leakage from a
            # bass-only kick into confidently detected hats/snare transients.
            role_frames[role] = []
            continue
        onset_env = librosa.onset.onset_strength(
            y=signal,
            sr=sr,
            hop_length=hop_length,
        )
        frames = librosa.onset.onset_detect(
            onset_envelope=onset_env,
            sr=sr,
            hop_length=hop_length,
            backtrack=False,
            units="frames",
            delta=0.12 if role == "kick" else 0.18,
            wait=1,
        )
        role_frames[role] = [int(x) for x in frames]
        onset_envelopes[role] = onset_env

    # Avoid counting the same broadband transient as three instruments.
    kick_frames = role_frames["kick"]
    snare_frames = [
        f for f in role_frames["snare"]
        if all(abs(f - k) > 1 for k in kick_frames)
    ]
    hat_frames = [
        f for f in role_frames["hat"]
        if all(abs(f - k) > 1 for k in kick_frames)
        and all(abs(f - s) > 1 for s in snare_frames)
    ]
    role_frames["snare"] = snare_frames
    role_frames["hat"] = hat_frames

    counts = {
        role: [0] * 16
        for role in ("kick", "snare", "hat")
    }
    duration = len(percussive) / float(sr)
    role_times = {}
    for role, frames in role_frames.items():
        # Spectral-flux peaks lag the audible attack, especially in the low end.
        attacks = librosa.onset.onset_backtrack(np.asarray(frames, dtype=int), onset_envelopes[role]) if frames else []
        role_times[role] = librosa.frames_to_time(attacks, sr=sr, hop_length=hop_length).tolist()
    grid = _make_rhythm_grid(role_times["kick"], duration, tempo,
                            librosa.frames_to_time(np.asarray(beat_frames, dtype=int), sr=sr, hop_length=hop_length),
                            scan_segments)
    for role, times in role_times.items():
        for t in times:
            step = quantize_rhythm_step(t, tempo, grid)
            counts[role][step] += 1

    total_kicks = sum(counts["kick"])
    quarter_kicks = sum(
        counts["kick"][i]
        for i in (0, 4, 8, 12)
    )
    four_on_floor = (
        quarter_kicks / max(1, total_kicks)
    )

    all_onsets = sum(len(x) for x in role_frames.values())
    density = all_onsets / max(1.0, duration)

    kick_presence = clip01(
        total_kicks
        / max(4.0, duration / beat_s * 0.55)
    )
    confidence = clip01(
        0.40 * kick_presence
        + 0.32 * four_on_floor
        + 0.28 * clip01(density / 5.0)
    )

    def compact(values: List[int]) -> Dict[str, int]:
        return {
            str(i): int(v)
            for i, v in enumerate(values)
            if int(v) > 0
        }

    return {
        "kick": compact(counts["kick"]),
        "snare": compact(counts["snare"]),
        "hat": compact(counts["hat"]),
        "density": round(float(density), 5),
        "four_on_floor_score": round(float(four_on_floor), 5),
        "grid": grid,
        "role_counts": {
            role: int(sum(counts[role]))
            for role in counts
        },
    }, confidence


def build_kick_bass_pattern(
    rhythm_pattern: Dict,
    bass_events: Sequence[Dict],
    tempo: float,
) -> Dict:
    beat_s = 60.0 / max(float(tempo), 1.0)
    bass_steps = [0] * 16
    durations_beats: List[float] = []

    for event in bass_events:
        try:
            t = float(event.get("start_s", 0.0))
            step = quantize_rhythm_step(t, tempo, rhythm_pattern.get("grid"))
            bass_steps[step] += 1
            durations_beats.append(
                float(event.get("duration_s", 0.0)) / beat_s
            )
        except Exception:
            continue

    kick_steps = {
        int(k) % 16: int(v)
        for k, v in (rhythm_pattern.get("kick") or {}).items()
    }
    total_bass = sum(bass_steps)
    peak_kick = max(kick_steps.values(), default=0)
    # One leaked onset in a bin must not imply a kick on every occurrence of
    # that bin and make an entire rolling-bass histogram appear overlapping.
    non_kick_bass = sum(
        bass_steps[i] * (1. - kick_steps.get(i, 0) / max(1, peak_kick))
        for i in range(16)
    )

    rolling_positions = {
        1, 2, 3,
        5, 6, 7,
        9, 10, 11,
        13, 14, 15,
    }
    rolling_hits = sum(
        bass_steps[i]
        for i in rolling_positions
    )

    return {
        "kick_steps": {
            str(k): int(v)
            for k, v in kick_steps.items()
        },
        "bass_steps": {
            str(i): int(v)
            for i, v in enumerate(bass_steps)
            if v > 0
        },
        "four_on_floor_score": float(
            rhythm_pattern.get(
                "four_on_floor_score",
                0.0,
            )
        ),
        "bass_avoids_kick_score": round(
            non_kick_bass / max(1, total_bass),
            5,
        ),
        "rolling_bass_score": round(
            rolling_hits / max(1, total_bass),
            5,
        ),
        "median_bass_duration_beats": round(
            float(median(durations_beats))
            if durations_beats
            else 0.25,
            5,
        ),
        "phase_confidence": float(rhythm_pattern.get("grid", {}).get("phase_confidence", 0.)),
        "avoidance_method": "relative kick occupancy per shared grid step",
    }


def finalize_v05_model(
    model: Dict,
    songs: Sequence,
    style_profile: str = "psytrance",
) -> Dict:
    profile = str(style_profile or "general").strip().lower()
    model["schema"] = "pcm-style-v0.5"
    model["analysis_version"] = "0.5.3"
    model["tonal_center_engine"] = {
        "version": "0.5.2",
        "mode_priors": sorted({getattr(s, "role_meta", {}).get("mode_prior", "unknown") for s in songs}),
        "confidence_mean": round(float(np.mean([
            getattr(s, "tonal_field", {}).get("tonal_center_engine", {}).get("confidence", 0.) for s in songs
        ])), 5) if songs else 0.,
    }
    model["style_profile"] = profile

    four_scores = []
    rolling_scores = []
    avoid_scores = []
    bass_duration = []
    tonal_stability = []
    chromaticity = []
    scale_energy = []
    chromatic_allowances = []
    chromatic_relative_pcs = set()

    kick_steps = Counter()
    bass_steps = Counter()
    snare_steps = Counter()
    hat_steps = Counter()
    role_hits_per_bar = {
        "kick": [],
        "snare": [],
        "hat": [],
    }
    rhythm_samples = bass_samples = coupling_samples = 0
    phase_scores = []

    for song in songs:
        kb = getattr(song, "kick_bass_pattern", {}) or {}
        rp = getattr(song, "rhythm_pattern", {}) or {}
        tf = getattr(song, "tonal_field", {}) or {}
        meta = getattr(song, "role_meta", {}) or {}
        contract = tf.get("tonal_contract", {})
        if float(contract.get("confidence", 0.)) >= .5:
            chromatic_allowances.append(float(contract.get("chromatic_allowance", 0.)))
            chromatic_relative_pcs.update(contract.get("observed_chromatic_relative_pcs", []))

        rhythm_ok = _accepted(song, "rhythm")
        bass_ok = _accepted(song, "bass")
        rhythm_samples += bool(rhythm_ok)
        bass_samples += bool(bass_ok)
        coupling_samples += bool(rhythm_ok and bass_ok)
        if rhythm_ok:
            four_scores.append(float(kb.get("four_on_floor_score", 0.0)))
            phase_scores.append(float(kb.get("phase_confidence", 0.)))
        if rhythm_ok and bass_ok:
            rolling_scores.append(float(kb.get("rolling_bass_score", 0.0)))
            avoid_scores.append(float(kb.get("bass_avoids_kick_score", 0.0)))
        if bass_ok:
            bass_duration.append(float(kb.get("median_bass_duration_beats", 0.25)))
        tonal_stability.append(
            float(tf.get("stability", 0.0))
        )
        chromaticity.append(
            float(tf.get("chromaticity", 0.0))
        )
        scale_energy.append(
            float(tf.get("scale_energy", 0.0))
        )

        if rhythm_ok:
            for key, value in (kb.get("kick_steps") or {}).items():
                kick_steps[int(key) % 16] += int(value)
            for key, value in (rp.get("snare") or {}).items():
                snare_steps[int(key) % 16] += int(value)
            for key, value in (rp.get("hat") or {}).items():
                hat_steps[int(key) % 16] += int(value)
        if rhythm_ok and bass_ok:
            for key, value in (kb.get("bass_steps") or {}).items():
                bass_steps[int(key) % 16] += int(value)

        scan_seconds = float(meta.get("scan_seconds", 0.0))
        tempo = max(1.0, float(getattr(song, "tempo_bpm", 120.0)))
        bars = max(
            1.0,
            scan_seconds / (60.0 / tempo * 4.0),
        )
        role_counts = rp.get("role_counts") or {}
        for role in ("kick", "snare", "hat") if rhythm_ok else ():
            role_hits_per_bar[role].append(
                float(role_counts.get(role, 0)) / bars
            )

    def mean(values: Sequence[float], fallback: float) -> float:
        values = [float(v) for v in values if np.isfinite(v)]
        return (
            float(sum(values) / len(values))
            if values
            else fallback
        )

    model["tonal_field_dna"] = {
        "scale_energy_mean": round(mean(scale_energy, 0.95), 5),
        "chromaticity_mean": round(mean(chromaticity, 0.05), 5),
        "stability_mean": round(mean(tonal_stability, 0.75), 5),
        "default_tonal_lock": 0.985 if profile == "psytrance" else 0.96,
        "chromatic_allowance_mean": round(min(.08, mean(chromatic_allowances, 0.)), 5),
        "observed_chromatic_relative_pcs": sorted(chromatic_relative_pcs),
    }

    model["kick_bass_dna"] = {
        "rhythm_sample_count": rhythm_samples,
        "bass_sample_count": bass_samples,
        "coupling_sample_count": coupling_samples,
        "phase_confidence": round(mean(phase_scores, 0.), 5),
        "four_on_floor_score": round(mean(four_scores, 0.0), 5),
        "rolling_bass_score": round(mean(rolling_scores, 0.0), 5),
        "bass_avoids_kick_score": round(mean(avoid_scores, 0.0), 5),
        "median_bass_duration_beats": round(mean(bass_duration, 0.25), 5),
        "kick_steps": {str(k): int(v) for k, v in kick_steps.items()},
        "bass_steps": {str(k): int(v) for k, v in bass_steps.items()},
    }

    model["style_dna"] = {
        "profile": profile,
        "psytrance": profile == "psytrance",
        "rhythm": {
            "kick_steps": {str(k): int(v) for k, v in kick_steps.items()},
            "snare_steps": {str(k): int(v) for k, v in snare_steps.items()},
            "hat_steps": {str(k): int(v) for k, v in hat_steps.items()},
            "avg_hits_per_bar": {
                role: round(mean(values, 0.0), 4)
                for role, values in role_hits_per_bar.items()
            },
        },
        "lead_gate": 0.60,
        "harmony_strategy": (
            "tonal-field"
            if profile == "psytrance"
            else "chord-progression"
        ),
    }

    # v0.5 keeps the useful cross-song recurrence layer, now rebuilt from the
    # cleaner style-aware features rather than the old generic extraction.
    model["fingerprint_dna"] = build_fingerprint(model)
    model["fingerprint_upgrade"] = {
        "source_schema": "pcm-style-v0.5",
        "audio_reanalysis_required": True,
    }
    return model
