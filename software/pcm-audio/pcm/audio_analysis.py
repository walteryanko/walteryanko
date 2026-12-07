from __future__ import annotations

from pathlib import Path
from typing import Dict, List, Optional
import numpy as np
import librosa

NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
MAJOR_PROFILE = np.array([6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88])
MINOR_PROFILE = np.array([6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17])

from .features import SongFeatures


def _safe_float(value, default=0.0) -> float:
    try:
        arr = np.asarray(value).reshape(-1)
        return float(arr[0]) if arr.size else default
    except Exception:
        return default


def estimate_key(chroma_mean: np.ndarray) -> tuple[int, str]:
    chroma_mean = np.asarray(chroma_mean, dtype=float)
    if chroma_mean.sum() <= 1e-9:
        return 0, "major"
    x = (chroma_mean - chroma_mean.mean()) / (chroma_mean.std() + 1e-9)
    best = (-1e9, 0, "major")
    for tonic in range(12):
        major = np.roll(MAJOR_PROFILE, tonic)
        minor = np.roll(MINOR_PROFILE, tonic)
        for mode, profile in [("major", major), ("minor", minor)]:
            p = (profile - profile.mean()) / (profile.std() + 1e-9)
            score = float(np.dot(x, p))
            if score > best[0]:
                best = (score, tonic, mode)
    return best[1], best[2]


def _chord_templates() -> Dict[str, np.ndarray]:
    out = {}
    for root in range(12):
        maj = np.zeros(12)
        maj[[root, (root + 4) % 12, (root + 7) % 12]] = 1.0
        minr = np.zeros(12)
        minr[[root, (root + 3) % 12, (root + 7) % 12]] = 1.0
        out[f"{root}:maj"] = maj
        out[f"{root}:min"] = minr
    return out


CHORD_TEMPLATES = _chord_templates()


def _classify_chord(v: np.ndarray) -> tuple[int, str]:
    if v.size != 12 or float(v.sum()) < 1e-7:
        return 0, "maj"
    v = v / (np.linalg.norm(v) + 1e-9)
    best_name, best_score = "0:maj", -1e9
    for name, tmpl in CHORD_TEMPLATES.items():
        score = float(np.dot(v, tmpl / (np.linalg.norm(tmpl) + 1e-9)))
        if score > best_score:
            best_name, best_score = name, score
    root_s, quality = best_name.split(":")
    return int(root_s), quality


def estimate_chord_events(
    chroma: np.ndarray,
    sr: int,
    hop_length: int,
    tonic_pc: int,
    beat_frames: np.ndarray,
) -> tuple[List[str], List[str], List[Dict]]:
    """Estimate a compact harmonic timeline.

    Harmony is sampled in two-beat windows and adjacent equal chords are merged.
    The stored representation is relative to the song tonic, so the model learns
    functions/transitions instead of memorizing absolute keys.
    """
    slices: List[tuple[int, int, float]] = []
    beats = [int(x) for x in np.asarray(beat_frames).reshape(-1)]

    if len(beats) >= 3:
        for i in range(0, len(beats) - 1, 2):
            start = beats[i]
            j = min(i + 2, len(beats) - 1)
            end = beats[j]
            if end <= start:
                continue
            duration_beats = float(max(1, j - i))
            slices.append((start, end, duration_beats))
    else:
        frames_per = max(1, int(2.0 * sr / hop_length))
        for start in range(0, chroma.shape[1], frames_per):
            end = min(chroma.shape[1], start + frames_per)
            duration_s = (end - start) * hop_length / sr
            slices.append((start, end, max(1.0, duration_s * 2.0)))

    chord_events: List[Dict] = []
    for start, end, duration_beats in slices:
        seg = chroma[:, start:end]
        if seg.size == 0:
            continue
        root, quality = _classify_chord(seg.mean(axis=1))
        label = f"{NOTE_NAMES[root]}{'m' if quality == 'min' else ''}"
        rel_root = (root - tonic_pc) % 12
        rel = f"{rel_root}:{quality}"

        if chord_events and chord_events[-1]["relative"] == rel:
            chord_events[-1]["duration_beats"] = round(
                float(chord_events[-1]["duration_beats"]) + duration_beats, 3
            )
        else:
            chord_events.append(
                {
                    "label": label,
                    "relative": rel,
                    "duration_beats": round(duration_beats, 3),
                }
            )

    chords = [e["label"] for e in chord_events]
    relative = [e["relative"] for e in chord_events]
    return chords, relative, chord_events


def _smooth_pitch_track(track: List[Optional[int]]) -> List[Optional[int]]:
    out = list(track)

    # Fill isolated one-frame holes between equal pitches.
    for i in range(1, len(out) - 1):
        if out[i] is None and out[i - 1] is not None and out[i - 1] == out[i + 1]:
            out[i] = out[i - 1]

    # Remove isolated octave/harmonic jumps using a small local median.
    for i in range(2, len(out) - 2):
        if out[i] is None:
            continue
        neighbors = [x for x in out[i - 2 : i + 3] if x is not None]
        if len(neighbors) >= 3:
            med = int(round(float(np.median(neighbors))))
            if abs(int(out[i]) - med) >= 7:
                out[i] = med
    return out


def extract_melody_events(
    harmonic: np.ndarray,
    sr: int,
    hop_length: int,
) -> List[Dict]:
    """Extract an approximate predominant melodic contour from mixed audio.

    This is deliberately lightweight and CPU-friendly. It does not pretend to be
    source separation: it tracks salient pitched material in a vocal/melodic range,
    then stores only note events needed for abstract interval/rhythm statistics.
    """
    pitches, magnitudes = librosa.piptrack(
        y=harmonic,
        sr=sr,
        hop_length=hop_length,
        fmin=110.0,
        fmax=1400.0,
        threshold=0.15,
    )

    raw: List[Optional[int]] = []
    previous_midi: Optional[float] = None

    for frame in range(pitches.shape[1]):
        mags = magnitudes[:, frame]
        max_mag = float(mags.max()) if mags.size else 0.0
        if max_mag <= 1e-10:
            raw.append(None)
            continue

        idxs = np.flatnonzero(mags >= max_mag * 0.33)
        if idxs.size == 0:
            raw.append(None)
            continue

        best_idx = int(idxs[np.argmax(mags[idxs])])
        best_score = -1e9

        for idx in idxs:
            hz = float(pitches[int(idx), frame])
            if hz <= 0:
                continue
            midi = float(librosa.hz_to_midi(hz))
            strength = float(mags[int(idx)] / (max_mag + 1e-12))
            continuity_penalty = 0.0
            if previous_midi is not None:
                continuity_penalty = min(abs(midi - previous_midi), 24.0) / 24.0 * 0.48
            score = strength - continuity_penalty
            if score > best_score:
                best_score = score
                best_idx = int(idx)

        hz = float(pitches[best_idx, frame])
        if hz <= 0:
            raw.append(None)
            continue
        midi = float(librosa.hz_to_midi(hz))
        if not (45.0 <= midi <= 88.0):
            raw.append(None)
            continue

        rounded = int(round(midi))
        raw.append(rounded)
        previous_midi = midi

    raw = _smooth_pitch_track(raw)
    frame_s = hop_length / float(sr)
    events: List[Dict] = []

    start: Optional[int] = None
    current: Optional[int] = None

    def close_event(end_frame: int):
        nonlocal start, current
        if start is None or current is None:
            start = None
            current = None
            return
        duration = max(0.0, (end_frame - start) * frame_s)
        if duration >= 0.075:
            events.append(
                {
                    "midi": int(current),
                    "start_s": round(start * frame_s, 4),
                    "duration_s": round(duration, 4),
                }
            )
        start = None
        current = None

    for i, pitch in enumerate(raw):
        if pitch is None:
            close_event(i)
            continue
        if current is None:
            current = pitch
            start = i
            continue
        if pitch != current:
            close_event(i)
            current = pitch
            start = i

    close_event(len(raw))

    # Merge identical notes separated by a very short gap.
    merged: List[Dict] = []
    for event in events:
        if merged:
            prev = merged[-1]
            prev_end = float(prev["start_s"]) + float(prev["duration_s"])
            gap = float(event["start_s"]) - prev_end
            if int(prev["midi"]) == int(event["midi"]) and 0 <= gap <= 0.11:
                new_end = float(event["start_s"]) + float(event["duration_s"])
                prev["duration_s"] = round(new_end - float(prev["start_s"]), 4)
                continue
        merged.append(event)

    return merged


def estimate_section_bars(chroma: np.ndarray, beat_frames: np.ndarray) -> List[int]:
    """Find coarse structural spans from beat-synchronous chroma novelty.

    The labels are intentionally neutral: these are recurrent/contrasting spans,
    not claims that a region is definitely a verse or chorus.
    """
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)
    if beats.size < 12:
        return []

    try:
        sync = librosa.util.sync(chroma, beats, aggregate=np.mean)
    except Exception:
        return []

    n = int(sync.shape[1])
    if n < 8:
        return []

    novelty = np.linalg.norm(np.diff(sync, axis=1), axis=0)
    if novelty.size < 3:
        return [max(2, int(round(n / 4)))]

    threshold = float(np.percentile(novelty, 72))
    candidates: List[int] = []
    for i in range(1, len(novelty) - 1):
        if novelty[i] >= threshold and novelty[i] >= novelty[i - 1] and novelty[i] >= novelty[i + 1]:
            candidates.append(i + 1)

    boundaries = [0]
    min_span = 16  # beats ~= four bars
    max_span = 64  # beats ~= sixteen bars

    for point in candidates:
        if point - boundaries[-1] < min_span:
            continue
        while point - boundaries[-1] > max_span:
            boundaries.append(boundaries[-1] + 32)
        boundaries.append(point)

    while n - boundaries[-1] > max_span:
        boundaries.append(boundaries[-1] + 32)

    if n - boundaries[-1] >= 8:
        boundaries.append(n)
    elif boundaries[-1] != n:
        boundaries[-1] = n

    out: List[int] = []
    for a, b in zip(boundaries, boundaries[1:]):
        bars = max(2, int(round((b - a) / 4.0)))
        # Quantize gently toward common pop/song spans without forcing 8/16 only.
        choices = [2, 4, 6, 8, 12, 16]
        bars = min(choices, key=lambda x: abs(x - bars))
        out.append(bars)
    return out


def analyze_audio(path: str | Path) -> SongFeatures:
    path = Path(path)
    y, sr = librosa.load(path, sr=22050, mono=True)
    if y.size == 0:
        raise ValueError(f"Empty audio file: {path}")

    hop = 512
    duration = float(librosa.get_duration(y=y, sr=sr))
    tempo, beat_frames = librosa.beat.beat_track(y=y, sr=sr, hop_length=hop)
    tempo = _safe_float(tempo, 120.0)
    if not (30 <= tempo <= 300):
        tempo = 120.0
    beat_frames = np.asarray(beat_frames, dtype=int).reshape(-1)

    harmonic = librosa.effects.harmonic(y)
    chroma = librosa.feature.chroma_stft(y=harmonic, sr=sr, hop_length=hop)
    chroma_mean = chroma.mean(axis=1)
    chroma_mean = chroma_mean / (chroma_mean.sum() + 1e-9)
    tonic_pc, mode = estimate_key(chroma_mean)

    rms = librosa.feature.rms(y=y, hop_length=hop)
    centroid = librosa.feature.spectral_centroid(y=y, sr=sr, hop_length=hop)
    onset_env = librosa.onset.onset_strength(y=y, sr=sr, hop_length=hop)
    onsets = librosa.onset.onset_detect(
        onset_envelope=onset_env, sr=sr, hop_length=hop
    )

    energy = float(np.clip(rms.mean() * 10.0, 0.0, 1.0))
    brightness = float(np.clip(centroid.mean() / (sr / 2), 0.0, 1.0))
    onset_density = float(len(onsets) / max(duration, 1.0))

    chords, relative, chord_events = estimate_chord_events(
        chroma, sr, hop, tonic_pc, beat_frames
    )
    melody_events = extract_melody_events(harmonic, sr, hop)
    section_bars = estimate_section_bars(chroma, beat_frames)

    return SongFeatures(
        path=str(path.resolve()),
        title=path.stem,
        duration_s=round(duration, 3),
        tempo_bpm=round(tempo, 2),
        tonic_pc=int(tonic_pc),
        tonic=NOTE_NAMES[tonic_pc],
        mode=mode,
        energy=round(energy, 5),
        brightness=round(brightness, 5),
        onset_density=round(onset_density, 5),
        chroma_mean=[round(float(v), 6) for v in chroma_mean],
        chords=chords,
        relative_chords=relative,
        chord_events=chord_events,
        melody_events=melody_events,
        section_bars=section_bars,
    )
