from __future__ import annotations

import hashlib
import json
import math
import tempfile
from pathlib import Path
from typing import Callable, Dict, List, Optional, Tuple

import librosa
import numpy as np
import soundfile as sf
from scipy.signal import butter, sosfiltfilt

from .audio_analysis import (
    NOTE_NAMES,
    CHORD_TEMPLATES,
    estimate_chord_events,
    estimate_key,
    estimate_section_bars,
    extract_melody_events,
)
from .features import SongFeatures
from .style_aware import (
    build_kick_bass_pattern,
    choose_lead_candidate,
    estimate_tonal_field_chords,
    make_bar_aligned_scan,
    rhythm_pattern_style_aware,
    quantize_rhythm_step,
)
from .tonal_center import extract_evidence, infer_tonal_center, normalize_prior


def _emit(log: Optional[Callable[[str], None]], message: str) -> None:
    if log:
        log(message)


def _safe_rms(y: np.ndarray) -> float:
    if y.size == 0:
        return 0.0
    return float(np.sqrt(np.mean(np.square(y.astype(np.float64))) + 1e-12))


def _clip01(value: float) -> float:
    return float(max(0.0, min(1.0, value)))


def _band_filter(y: np.ndarray, sr: int, low: Optional[float], high: Optional[float]) -> np.ndarray:
    if y.size < 32:
        return y.copy()
    nyq = sr / 2.0
    if low is None and high is None:
        return y.copy()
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
            return y.copy()
        sos = butter(4, [lo, hi], btype="bandpass", output="sos")
    try:
        return sosfiltfilt(sos, y).astype(np.float32)
    except Exception:
        return y.copy()


def _load_mono(path: str | Path, sr: int = 22050) -> Tuple[np.ndarray, int]:
    y, actual_sr = librosa.load(path, sr=sr, mono=True)
    return np.asarray(y, dtype=np.float32), int(actual_sr)


def _make_scan(
    y: np.ndarray,
    sr: int,
    scan_seconds: float,
) -> Tuple[np.ndarray, List[Dict]]:
    duration = len(y) / float(sr)
    scan_seconds = max(20.0, float(scan_seconds))

    if duration <= scan_seconds + 1.0:
        return y.copy(), [{"start_s": 0.0, "duration_s": round(duration, 3)}]

    fractions = [0.05, 0.26, 0.48, 0.70, 0.90]
    piece = min(24.0, scan_seconds / len(fractions))
    pieces: List[np.ndarray] = []
    meta: List[Dict] = []
    silence = np.zeros(int(sr * 0.12), dtype=np.float32)

    for frac in fractions:
        center = duration * frac
        start = max(0.0, min(duration - piece, center - piece / 2.0))
        end = min(duration, start + piece)
        a = int(round(start * sr))
        b = int(round(end * sr))
        if b <= a:
            continue
        pieces.append(y[a:b])
        pieces.append(silence)
        meta.append({"start_s": round(start, 3), "duration_s": round(end - start, 3)})

    if pieces:
        scan = np.concatenate(pieces)
    else:
        scan = y[: int(scan_seconds * sr)].copy()

    max_samples = int(scan_seconds * sr)
    return scan[:max_samples], meta


def _source_cache_key(
    path: Path,
    mode: str,
    scan_seconds: float,
    style_profile: str,
    mode_prior: str = "auto",
) -> str:
    stat = path.stat()
    raw = (
        f"{path.resolve()}|{stat.st_size}|{stat.st_mtime_ns}|{mode}|"
        f"{float(scan_seconds):.2f}|{style_profile}|{normalize_prior(mode_prior, style_profile)}|v053"
    )
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def _stem_cache_key(
    path: Path,
    mode: str,
    scan_seconds: float,
    style_profile: str,
) -> str:
    """Stable v0.5 stem cache key.

    Analysis revisions such as v0.5.1 can invalidate feature JSONs without
    forcing already-separated MDX stems to be generated again.
    """
    stat = path.stat()
    raw = (
        f"{path.resolve()}|{stat.st_size}|{stat.st_mtime_ns}|{mode}|"
        f"{float(scan_seconds):.2f}|{style_profile}|v05"
    )
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def _cache_path(cache_root: str | Path, key: str) -> Path:
    root = Path(cache_root)
    root.mkdir(parents=True, exist_ok=True)
    return root / f"{key}.json"


def _save_cached(feature: SongFeatures, path: Path) -> None:
    path.write_text(json.dumps(feature.to_dict(), ensure_ascii=False), encoding="utf-8")


def _load_cached(path: Path) -> SongFeatures:
    return SongFeatures(**json.loads(path.read_text(encoding="utf-8")))


def _estimate_harmony_confidence(chroma: np.ndarray) -> float:
    if chroma.size == 0 or chroma.shape[1] == 0:
        return 0.0

    sample_frames = np.linspace(0, chroma.shape[1] - 1, num=min(96, chroma.shape[1]), dtype=int)
    margins: List[float] = []

    templates = []
    for _, tmpl in CHORD_TEMPLATES.items():
        templates.append(tmpl / (np.linalg.norm(tmpl) + 1e-9))

    for idx in sample_frames:
        v = chroma[:, idx].astype(float)
        norm = np.linalg.norm(v)
        if norm < 1e-8:
            continue
        v /= norm
        scores = sorted((float(np.dot(v, t)) for t in templates), reverse=True)
        if len(scores) >= 2:
            margins.append(max(0.0, scores[0] - scores[1]))

    if not margins:
        return 0.0
    mean_margin = float(np.mean(margins))
    tonal_energy = float(np.mean(np.max(chroma, axis=0))) if chroma.shape[1] else 0.0
    return _clip01(mean_margin * 5.2 + tonal_energy * 0.55)


def _lead_confidence(lead: np.ndarray, mix: np.ndarray, melody_events: List[Dict], sr: int) -> float:
    lead_rms = _safe_rms(lead)
    mix_rms = max(_safe_rms(mix), 1e-8)
    energy_ratio = lead_rms / mix_rms

    duration = len(lead) / float(sr)
    coverage = sum(float(e.get("duration_s", 0.0)) for e in melody_events) / max(duration, 1e-6)
    med_duration = 0.0
    if melody_events:
        med_duration = float(np.median([float(e.get("duration_s", 0.0)) for e in melody_events]))

    energy_score = _clip01((energy_ratio - 0.03) / 0.30)
    coverage_score = _clip01(coverage / 0.45)
    duration_score = _clip01(med_duration / 0.28)
    return _clip01(0.35 * energy_score + 0.35 * coverage_score + 0.30 * duration_score)


def _extract_bass_events(bass: np.ndarray, sr: int, hop: int = 512) -> Tuple[List[Dict], float]:
    if bass.size == 0 or _safe_rms(bass) < 1e-6:
        return [], 0.0

    pitches, mags = librosa.piptrack(
        y=bass,
        sr=sr,
        hop_length=hop,
        n_fft=4096,
        fmin=32.7,
        fmax=260.0,
        threshold=0.12,
    )

    frame_s = hop / float(sr)
    raw: List[Optional[int]] = []
    voiced_strengths: List[float] = []

    for i in range(pitches.shape[1]):
        m = mags[:, i]
        if m.size == 0 or float(m.max()) <= 1e-10:
            raw.append(None)
            continue
        idx = int(np.argmax(m))
        hz = float(pitches[idx, i])
        if hz <= 0:
            raw.append(None)
            continue
        midi = int(round(float(librosa.hz_to_midi(hz))))
        if not (28 <= midi <= 60):
            raw.append(None)
            continue
        raw.append(midi)
        # The previous max/max ratio was always 1, even for ambiguous peaks.
        voiced_strengths.append(float(m[idx] / (float(m.sum()) + 1e-12)))

    events: List[Dict] = []
    start = None
    current = None

    def close(end_idx: int):
        nonlocal start, current
        if start is None or current is None:
            start = None
            current = None
            return
        dur = (end_idx - start) * frame_s
        if dur >= 0.06:
            events.append(
                {
                    "midi": int(current),
                    "start_s": round(start * frame_s, 4),
                    "duration_s": round(dur, 4),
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

    # Split repeated pedal notes at actual amplitude onsets so a rolling bass
    # does not collapse into one long sustained note.
    onset_frames = librosa.onset.onset_detect(y=bass, sr=sr, hop_length=hop,
                                             backtrack=True, units="frames")
    onset_times = [float(f) * frame_s for f in onset_frames]
    articulated = []
    for event in events:
        a = float(event["start_s"])
        b = a + float(event["duration_s"])
        cuts = [a] + [t for t in onset_times if a + .06 < t < b - .06] + [b]
        for start_s, end_s in zip(cuts[:-1], cuts[1:]):
            articulated.append({"midi": event["midi"], "start_s": round(start_s, 4),
                                "duration_s": round(end_s-start_s, 4)})
    events = articulated
    voiced = sum(float(e["duration_s"]) for e in events) / max(len(bass) / sr, 1e-9)
    strength = float(np.mean(voiced_strengths)) if voiced_strengths else 0.0
    confidence = _clip01(voiced * strength)
    return events, confidence


def _rhythm_pattern(percussive: np.ndarray, sr: int, tempo: float) -> Tuple[Dict, float]:
    if percussive.size == 0 or _safe_rms(percussive) < 1e-7:
        return {"kick": {}, "snare": {}, "hat": {}, "density": 0.0}, 0.0

    hop = 512
    onset_env = librosa.onset.onset_strength(y=percussive, sr=sr, hop_length=hop)
    onset_frames = librosa.onset.onset_detect(
        onset_envelope=onset_env,
        sr=sr,
        hop_length=hop,
        backtrack=False,
        units="frames",
    )

    S = np.abs(librosa.stft(percussive, n_fft=2048, hop_length=hop))
    freqs = librosa.fft_frequencies(sr=sr, n_fft=2048)
    low_mask = freqs < 180
    mid_mask = (freqs >= 180) & (freqs < 4500)
    high_mask = freqs >= 4500

    counts = {"kick": [0] * 16, "snare": [0] * 16, "hat": [0] * 16}
    beat_s = 60.0 / max(tempo, 1.0)

    for frame in onset_frames:
        frame = int(min(max(0, frame), S.shape[1] - 1))
        col = S[:, frame]
        low = float(col[low_mask].sum()) if low_mask.any() else 0.0
        mid = float(col[mid_mask].sum()) if mid_mask.any() else 0.0
        high = float(col[high_mask].sum()) if high_mask.any() else 0.0

        # Intentionally broad classes. We only need compositional groove roles.
        if low >= mid * 0.55 and low >= high * 0.9:
            role = "kick"
        elif high >= mid * 0.85 and high > low:
            role = "hat"
        else:
            role = "snare"

        t = librosa.frames_to_time(frame, sr=sr, hop_length=hop)
        step = int(round((float(t) / beat_s) * 4.0)) % 16
        counts[role][step] += 1

    def compact(values: List[int]) -> Dict[str, int]:
        return {str(i): int(v) for i, v in enumerate(values) if v > 0}

    duration = len(percussive) / float(sr)
    density = len(onset_frames) / max(duration, 1.0)
    confidence = _clip01(
        0.55 * min(1.0, len(onset_frames) / max(8.0, duration * 1.2))
        + 0.45 * min(1.0, _safe_rms(percussive) / 0.06)
    )

    return {
        "kick": compact(counts["kick"]),
        "snare": compact(counts["snare"]),
        "hat": compact(counts["hat"]),
        "density": round(float(density), 5),
    }, confidence


def _texture_pattern(texture: np.ndarray, sr: int, tempo: float, grid: Optional[Dict] = None) -> Tuple[Dict, float]:
    if texture.size == 0 or _safe_rms(texture) < 1e-7:
        return {"onset_density": 0.0, "brightness": 0.0, "pulse_steps": {}}, 0.0

    hop = 512
    onset_env = librosa.onset.onset_strength(y=texture, sr=sr, hop_length=hop)
    onsets = librosa.onset.onset_detect(
        onset_envelope=onset_env, sr=sr, hop_length=hop, units="frames"
    )
    centroid = librosa.feature.spectral_centroid(y=texture, sr=sr, hop_length=hop)
    beat_s = 60.0 / max(tempo, 1.0)
    pulse = [0] * 16

    for frame in onsets:
        t = librosa.frames_to_time(int(frame), sr=sr, hop_length=hop)
        step = quantize_rhythm_step(float(t), tempo, grid)
        pulse[step] += 1

    duration = len(texture) / float(sr)
    density = len(onsets) / max(duration, 1.0)
    bright = float(np.mean(centroid)) / max(sr / 2.0, 1.0)
    confidence = _clip01(min(1.0, _safe_rms(texture) / 0.045) * 0.7 + min(1.0, density / 4.0) * 0.3)

    return {
        "onset_density": round(float(density), 5),
        "brightness": round(_clip01(bright), 5),
        "pulse_steps": {str(i): int(v) for i, v in enumerate(pulse) if v > 0},
    }, confidence


def _dsp_roles(scan: np.ndarray, sr: int) -> Tuple[np.ndarray, np.ndarray, Dict]:
    harmonic, percussive = librosa.effects.hpss(scan, margin=(1.0, 2.0))
    # In fallback mode the "lead" is only a midrange melodic proxy.
    lead = _band_filter(harmonic, sr, 180.0, 3600.0)
    instrumental = scan - lead * 0.35
    return lead.astype(np.float32), instrumental.astype(np.float32), {
        "backend": "dsp-fallback",
        "elapsed_s": 0.0,
    }


def analyze_source_aware(
    path: str | Path,
    cache_root: str | Path,
    mode: str = "neural",
    scan_seconds: float = 90.0,
    style_profile: str = "psytrance",
    log: Optional[Callable[[str], None]] = None,
    mode_prior: str = "auto",
) -> SongFeatures:
    path = Path(path)
    style_profile = str(style_profile or "general").strip().lower()
    normalize_prior(mode_prior, style_profile)  # validate before any expensive work
    key = _source_cache_key(path, mode, scan_seconds, style_profile, mode_prior)
    cached = _cache_path(cache_root, key)

    if cached.exists():
        try:
            feature = _load_cached(cached)
            _emit(log, "    cache hit · Source-Aware DNA reutilizado")
            return feature
        except Exception:
            pass

    _emit(log, "    carregando áudio · v0.5 Bar-Aligned Scan…")
    y, sr = _load_mono(path)
    if y.size == 0:
        raise ValueError(f"Empty audio file: {path}")

    duration = float(len(y) / sr)

    # v0.5 estimates the full-song beat grid BEFORE sampling excerpts. The scan
    # is then assembled from whole bars, so kick/bass phase survives the cuts.
    hop = 512
    tempo, beat_frames_full = librosa.beat.beat_track(y=y, sr=sr, hop_length=hop)
    tempo = float(np.asarray(tempo).reshape(-1)[0]) if np.asarray(tempo).size else 120.0
    if not (30 <= tempo <= 300):
        tempo = 120.0
    beat_frames_full = np.asarray(beat_frames_full, dtype=int).reshape(-1)

    scan, scan_meta, downbeat_offset = make_bar_aligned_scan(
        y,
        sr,
        beat_frames_full,
        scan_seconds,
        hop_length=hop,
    )
    _emit(
        log,
        f"    ✓ scan alinhado a compassos · {len(scan_meta)} blocos · "
        f"fase de downbeat {downbeat_offset}",
    )

    global_harmonic = librosa.effects.harmonic(y)
    global_chroma = librosa.feature.chroma_stft(y=global_harmonic, sr=sr, hop_length=hop)
    global_chroma_mean = global_chroma.mean(axis=1)
    global_chroma_mean = global_chroma_mean / (global_chroma_mean.sum() + 1e-9)
    global_tonic_pc, global_mode = estimate_key(global_chroma_mean)
    section_bars = estimate_section_bars(global_chroma, beat_frames_full)

    rms = librosa.feature.rms(y=y, hop_length=hop)
    centroid = librosa.feature.spectral_centroid(y=y, sr=sr, hop_length=hop)
    onset_env = librosa.onset.onset_strength(y=y, sr=sr, hop_length=hop)
    onsets = librosa.onset.onset_detect(
        onset_envelope=onset_env, sr=sr, hop_length=hop
    )

    separation_meta: Dict = {}
    stem_key = _stem_cache_key(
        path,
        mode,
        scan_seconds,
        style_profile,
    )
    persistent_root = Path(cache_root) / "v05-stems" / stem_key
    persistent_root.mkdir(parents=True, exist_ok=True)
    scan_path = persistent_root / "aligned_scan.wav"
    lead_path = persistent_root / "lead.wav"
    instrumental_path = persistent_root / "instrumental.wav"

    if mode == "neural":
        from .turbo_engine import separate_vocals_instrumental

        reusable = lead_path.exists() and instrumental_path.exists() and scan_path.exists()
        if reusable:
            try:
                cached_scan, _ = _load_mono(scan_path, sr=sr)
                cached_lead, _ = _load_mono(lead_path, sr=sr)
                cached_inst, _ = _load_mono(instrumental_path, sr=sr)
                reusable = all(abs(len(s) - len(scan)) <= hop for s in (cached_scan, cached_lead, cached_inst))
            except Exception:
                reusable = False
        if reusable:
            _emit(log, "    ⚡ stem cache v0.5 · reutilizando MDX já separado")
            # Reuse the exact waveform that produced these stems, without
            # rewriting or rounding it a second time.
            scan, lead, instrumental = cached_scan, cached_lead, cached_inst
            separation_meta = {
                "lead": str(lead_path),
                "instrumental": str(instrumental_path),
                "backend": "persistent-cache",
                "elapsed_s": 0.0,
            }
        else:
            sf.write(scan_path, scan, sr, subtype="PCM_16")
            _emit(log, "    ⚡ MDX Turbo: separando Vocal Candidate × Instrumental…")
            separation_meta = separate_vocals_instrumental(
                scan_path,
                persistent_root / "separator-output",
                log=log,
            )
            raw_lead, _ = _load_mono(separation_meta["lead"], sr=sr)
            raw_inst, _ = _load_mono(separation_meta["instrumental"], sr=sr)
            sf.write(lead_path, raw_lead, sr, subtype="PCM_16")
            sf.write(instrumental_path, raw_inst, sr, subtype="PCM_16")
            lead, instrumental = raw_lead, raw_inst
            separation_meta["persistent_lead"] = str(lead_path)
            separation_meta["persistent_instrumental"] = str(instrumental_path)
        role_mode = "style-aware-mdx"
    else:
        _emit(log, "    DSP Fast: usando decomposição local sem rede neural…")
        lead, instrumental, separation_meta = _dsp_roles(scan, sr)
        role_mode = "style-aware-dsp"

    if True:

        n = min(len(scan), len(lead), len(instrumental))
        scan = scan[:n]
        lead = lead[:n]
        instrumental = instrumental[:n]

        inst_harmonic, inst_percussive = librosa.effects.hpss(
            instrumental, margin=(1.0, 2.2)
        )
        bass = _band_filter(inst_harmonic, sr, None, 260.0)
        harmony = inst_harmonic - bass
        texture = _band_filter(harmony, sr, 650.0, 7000.0)

        tempo_scan, beat_frames_scan = librosa.beat.beat_track(
            y=instrumental, sr=sr, hop_length=hop
        )
        tempo_scan = float(np.asarray(tempo_scan).reshape(-1)[0]) if np.asarray(tempo_scan).size else tempo
        if not (30 <= tempo_scan <= 300):
            tempo_scan = tempo
        beat_frames_scan = np.asarray(beat_frames_scan, dtype=int).reshape(-1)

        harmony_chroma = librosa.feature.chroma_cqt(
            y=harmony,
            sr=sr,
            hop_length=hop,
            norm=None,
        )
        harmony_mean = harmony_chroma.mean(axis=1)
        harmony_mean = harmony_mean / (harmony_mean.sum() + 1e-9)
        tonic_pc, mode_est = estimate_key(harmony_mean)

        harmony_conf = _estimate_harmony_confidence(harmony_chroma)
        if harmony_conf < 0.36:
            tonic_pc, mode_est = global_tonic_pc, global_mode

        legacy_key = {"tonic": NOTE_NAMES[int(tonic_pc)], "mode": mode_est}
        # v2.1 extracts and ranks F0 candidates without an assumed key. Tonal
        # consistency is measured afterwards, never used to reward the old key.
        melody_events, lead_conf, lead_diagnostics = choose_lead_candidate(
            lead,
            inst_harmonic,
            sr,
            None,
            None,
        )
        bass_events, bass_conf = _extract_bass_events(bass, sr, hop)
        tonal_evidence = extract_evidence(
            inst_harmonic, bass, sr, beat_frames_scan, melody_events, bass_events,
            tempo_scan, lead_confidence=lead_conf * (0.68 if role_mode == "style-aware-dsp" else 1.),
            bass_confidence=bass_conf, global_distribution=global_chroma_mean,
            scan_segments=scan_meta, hop_length=hop,
        )
        tonal_resolver = infer_tonal_center(tonal_evidence, mode_prior, style_profile)
        tonal_resolver["legacy_template_key"] = legacy_key
        tonic_pc, mode_est = tonal_resolver["tonic_pc"], tonal_resolver["mode"]
        allowed_pcs = set(tonal_resolver["tonal_contract"]["allowed_pitch_classes"])
        total_lead_duration = sum(float(e["duration_s"]) for e in melody_events)
        lead_diagnostics["tonal_consistency_after_inference"] = (
            sum(float(e["duration_s"]) for e in melody_events if int(e["midi"]) % 12 in allowed_pcs)
            / max(total_lead_duration, 1e-12)
        )
        _emit(log, f"    ♫ Tonal Center Engine · {NOTE_NAMES[tonic_pc]} {mode_est} · "
                   f"tônica {tonal_resolver['tonic_confidence']:.0%} · "
                   f"modo (evidência) {tonal_resolver['mode_confidence']:.0%} · "
                   f"prior {tonal_resolver['mode_prior']} · "
                   f"{'AMBÍGUO' if tonal_resolver['ambiguous'] else 'resolvido'}")

        if style_profile == "psytrance":
            chords, relative_chords, chord_events, tonal_field = estimate_tonal_field_chords(
                harmony_chroma,
                tonic_pc,
                mode_est,
                beat_frames_scan,
                window_beats=16,
            )
        else:
            chords, relative_chords, chord_events = estimate_chord_events(
                harmony_chroma,
                sr,
                hop,
                tonic_pc,
                beat_frames_scan,
            )
            tonal_field = {
                "allowed_relative_pcs": [0, 2, 3, 5, 7, 8, 10]
                if mode_est == "minor"
                else [0, 2, 4, 5, 7, 9, 11],
                "scale_energy": 1.0,
                "chromaticity": 0.0,
                "stability": 0.5,
            }

        tonal_field["tonal_center_engine"] = tonal_resolver
        tonal_field["tonal_contract"] = dict(tonal_resolver["tonal_contract"])
        # Learn small chromatic allowances from actual F0 events, not the raw
        # third/fifth partials of a distorted bass synth.
        note_events = melody_events + bass_events
        note_mass = sum(float(e["duration_s"]) for e in note_events)
        chromatic_mass = sum(float(e["duration_s"]) for e in note_events
                             if int(e["midi"]) % 12 not in allowed_pcs)
        tonal_field["tonal_contract"]["chromatic_allowance"] = min(.08, chromatic_mass / max(note_mass, 1e-12))
        tonal_field["tonal_contract"]["observed_chromatic_relative_pcs"] = sorted({
            (int(e["midi"]) - tonic_pc) % 12 for e in note_events if int(e["midi"]) % 12 not in allowed_pcs
        })

        if style_profile == "psytrance":
            rhythm, rhythm_conf = rhythm_pattern_style_aware(
                inst_percussive,
                sr,
                tempo_scan,
                hop_length=hop,
                beat_frames=beat_frames_scan,
                scan_segments=scan_meta,
            )
        else:
            rhythm, rhythm_conf = _rhythm_pattern(
                inst_percussive,
                sr,
                tempo_scan,
            )
        texture_data, texture_conf = _texture_pattern(texture, sr, tempo_scan, rhythm.get("grid"))
        kick_bass_pattern = build_kick_bass_pattern(
            rhythm,
            bass_events,
            tempo_scan,
        )

        if role_mode == "style-aware-dsp":
            lead_conf *= 0.68
            harmony_conf *= 0.86
            bass_conf *= 0.86

    feature = SongFeatures(
        path=str(path.resolve()),
        title=path.stem,
        duration_s=round(duration, 3),
        tempo_bpm=round(float(tempo), 2),
        tonic_pc=int(tonic_pc),
        tonic=NOTE_NAMES[int(tonic_pc)],
        mode=mode_est,
        energy=round(_clip01(float(np.mean(rms)) * 10.0), 5),
        brightness=round(
            _clip01(float(np.mean(centroid)) / max(sr / 2.0, 1.0)), 5
        ),
        onset_density=round(float(len(onsets) / max(duration, 1.0)), 5),
        chroma_mean=[round(float(v), 6) for v in harmony_mean],
        chords=chords,
        relative_chords=relative_chords,
        chord_events=chord_events,
        melody_events=melody_events,
        section_bars=section_bars,
        role_mode=role_mode,
        role_confidence={
            "lead": round(_clip01(lead_conf), 4),
            "bass": round(_clip01(bass_conf), 4),
            "harmony": round(_clip01(harmony_conf), 4),
            "rhythm": round(_clip01(rhythm_conf), 4),
            "texture": round(_clip01(texture_conf), 4),
        },
        bass_events=bass_events,
        rhythm_pattern=rhythm,
        texture_pattern=texture_data,
        role_meta={
            "scan_seconds": round(len(scan) / float(sr), 2),
            "scan_segments": scan_meta,
            "downbeat_offset": int(downbeat_offset),
            "separator": separation_meta,
            "lead_v2": lead_diagnostics,
            "tonal_resolver": tonal_resolver,
            "mode_prior": tonal_resolver["mode_prior"],
            "tempo_scan_bpm": round(tempo_scan, 3),
            "confidence_gate": {
                "lead": 0.60,
                "bass": 0.45,
                "harmony": 0.50,
                "rhythm": 0.45,
                "texture": 0.30,
            },
        },
        style_profile=style_profile,
        tonal_field=tonal_field,
        kick_bass_pattern=kick_bass_pattern,
        analysis_version="0.5.3",
    )

    _save_cached(feature, cached)
    return feature
