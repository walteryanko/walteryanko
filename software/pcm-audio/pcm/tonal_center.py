"""Tonic-first tonal inference. Scores are diagnostics, not calibrated accuracy.

Track names, calibration labels and the legacy key are deliberately absent from
the inference API. The mode prior never changes the 12-way tonic ranking.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Dict, Sequence
import math

import librosa
import numpy as np

ENGINE_VERSION = "0.5.2"
NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
MODE_PRIORS = ("auto", "mostly_minor", "minor_only", "balanced")
SCALES = {"minor": (0, 2, 3, 5, 7, 8, 10), "major": (0, 2, 4, 5, 7, 9, 11)}
# Families are capped: derived bass/pedal evidence is not four independent votes.
TONIC_WEIGHTS = {
    "bass": .22, "low_frequency": .14, "pedal": .12,
    "harmony": .10, "global": .04, "sustained": .06,
    "downbeats": .12, "lead_endings": .10, "lead_long": .04,
    "recurrence": .04, "section_endings": .02,
}


def normalize(values) -> np.ndarray:
    v = np.asarray(values, dtype=float).reshape(-1)
    if v.size != 12:
        raise ValueError("A pitch-class distribution must contain 12 values")
    v = np.maximum(np.nan_to_num(v, nan=0., posinf=0., neginf=0.), 0.)
    return v / v.sum() if v.sum() > 1e-12 else np.zeros(12)


def normalize_prior(prior: str, style_profile: str = "general") -> str:
    p = str(prior).strip().lower().replace(" ", "_").replace("-", "_")
    if p not in MODE_PRIORS:
        raise ValueError(f"Unknown mode prior: {prior}")
    if p == "auto":
        return "mostly_minor" if style_profile.lower() == "psytrance" else "balanced"
    return p


@dataclass
class TonalEvidence:
    channels: Dict[str, np.ndarray] = field(default_factory=dict)
    reliability: Dict[str, float] = field(default_factory=dict)
    metadata: Dict = field(default_factory=dict)

    def add(self, name: str, values, reliability: float = 1.) -> None:
        self.channels[name] = normalize(values)
        self.reliability[name] = float(np.clip(reliability, 0., 1.))

    def get(self, name: str) -> np.ndarray:
        return self.channels.get(name, np.zeros(12))

    def to_dict(self) -> Dict:
        return {
            "channels": {k: [round(float(x), 6) for x in v] for k, v in self.channels.items()},
            "reliability": self.reliability,
            "metadata": self.metadata,
        }


def suppress_harmonics(magnitude: np.ndarray, bins_per_octave: int = 12) -> np.ndarray:
    """Conservative low-to-high residual of a semitone-spaced CQT.

    A fifth partial can mimic a major third two octaves above the root. Remove
    only the contribution predicted from an observed lower fundamental; keep
    the raw distribution for the diagnostic. This is an approximation, not
    source separation, so mode confidence also considers independent F0 notes.
    """
    raw = np.maximum(np.nan_to_num(np.asarray(magnitude, dtype=float)), 0.)
    residual = raw.copy()
    offsets = tuple((int(round(bins_per_octave * math.log2(h))), w)
                    for h, w in ((2, .50), (3, .30), (4, .22), (5, .16), (6, .12)))
    for i in range(raw.shape[0]):
        predicted = sum(w * residual[i - d] for d, w in offsets if i >= d)
        residual[i] = np.maximum(raw[i] - predicted, 0.)
    return residual


def fundamental_chroma(y: np.ndarray, sr: int, hop_length: int = 512):
    y = np.asarray(y, dtype=np.float32)
    if y.size < max(64, sr // 8) or np.max(np.abs(y), initial=0.) < 1e-7:
        empty = np.zeros((12, max(1, len(y) // hop_length + 1)))
        return empty, empty, np.zeros_like(empty)
    # norm=None prevents a quiet/noisy frame from receiving the same mass as a
    # loud harmonic frame. Avoid automatic tuning estimates on bass-only scans.
    raw = np.abs(librosa.cqt(y, sr=sr, hop_length=hop_length,
                            fmin=librosa.note_to_hz("C1"), n_bins=252,
                            bins_per_octave=36, tuning=0.))
    corrected = suppress_harmonics(raw, bins_per_octave=36)
    # Three bins per semitone keep the minor and major thirds from bleeding
    # into one another. Pool around each note center, not an offset note edge.
    centers = np.arange(84) * 3
    indices = np.maximum(0, centers[:, None] + np.array([-1, 0, 1]))
    semitones = corrected[indices].max(axis=1)
    raw_semitones = raw[indices].max(axis=1)
    # Remove the local spectral floor before folding octaves; this is distinct
    # from chroma-column normalization, which would amplify weak/noisy frames.
    floor = .5 * (np.vstack((semitones[1:], np.zeros_like(semitones[:1])))
                  + np.vstack((np.zeros_like(semitones[:1]), semitones[:-1])))
    semitones = np.maximum(semitones - floor, 0.)
    fold = lambda v: v.reshape(7, 12, -1).sum(axis=0)
    # Low register is retained for tonic evidence, never for third/mode votes.
    return fold(semitones), fold(raw_semitones), semitones[:36].reshape(3, 12, -1).sum(axis=0)


def _events_distribution(events: Sequence[Dict], kind: str, tempo: float,
                         boundaries: Sequence[float] = ()) -> np.ndarray:
    result = np.zeros(12)
    events = sorted(events, key=lambda e: float(e.get("start_s", 0.)))
    for i, event in enumerate(events):
        duration = max(0., float(event.get("duration_s", 0.)))
        start = float(event.get("start_s", 0.))
        pc = int(event["midi"]) % 12
        confidence = float(np.clip(event.get("confidence", 1.), 0., 1.))
        if kind == "endings":
            is_last = i == len(events) - 1
            gap = (float(events[i+1].get("start_s", 0.)) - start - duration
                   if not is_last else float("inf"))
            # Do not fabricate a cadence across concatenated excerpts.
            cut_end = any(abs(start + duration - b) < .20 for b in boundaries)
            if gap < max(.30, .72 * 60. / max(tempo, 1.)) or cut_end:
                continue
            weight = min(1., duration / .25)
        elif kind == "long":
            weight = duration if duration >= .5 * 60. / max(tempo, 1.) else 0.
        else:
            weight = duration
        result[pc] += weight * confidence
    return normalize(result)


def _temporal_evidence(matrix: np.ndarray, beat_frames: Sequence[int],
                       tempo: float, sr: int, hop: int, scan_segments: Sequence[Dict]):
    frame_energy = matrix.sum(axis=0)
    active = frame_energy > max(float(frame_energy.max(initial=0.)) * .01, 1e-10)
    norm = np.divide(matrix, frame_energy[None, :],
                     out=np.zeros_like(matrix), where=frame_energy[None, :] > 1e-10)
    beats = np.asarray(beat_frames, dtype=int).reshape(-1)
    down = np.zeros(12)
    for frame in beats[::4]:
        # Slightly after the kick: avoid interpreting its pitched transient as
        # a harmonic root. The scan is already aligned to the same bar phase.
        a, b = max(0, int(frame) + 1), min(matrix.shape[1], int(frame) + 5)
        if b > a:
            down += matrix[:, a:b].sum(axis=1)
    sustained = (norm * norm * active).sum(axis=1)
    if scan_segments:
        lengths = [float(x.get("duration_s", 0.)) for x in scan_segments]
        cuts = np.cumsum([0.] + lengths)
        windows = [(int(a*sr/hop), int(b*sr/hop)) for a, b in zip(cuts[:-1], cuts[1:])]
    else:
        edges = np.linspace(0, matrix.shape[1], min(5, matrix.shape[1]+1), dtype=int)
        windows = list(zip(edges[:-1], edges[1:]))
    recurrence, endings = np.zeros(12), np.zeros(12)
    section_dists = []
    for a, b in windows:
        section = matrix[:, max(0,a):min(matrix.shape[1],b)]
        if not section.size or section.sum() <= 1e-10:
            continue
        dist = normalize(section.sum(axis=1))
        section_dists.append(dist.tolist())
        recurrence += dist / max(float(dist.max()), 1e-12)
        # Excerpt tails are weak evidence of section endings, never cadences.
        endings += normalize(section[:, -max(1, int(sr/hop)):].sum(axis=1))
    return normalize(down), normalize(sustained), normalize(recurrence), normalize(endings), section_dists


def extract_evidence(harmonic: np.ndarray, bass: np.ndarray, sr: int,
                     beat_frames: Sequence[int], melody_events: Sequence[Dict],
                     bass_events: Sequence[Dict], tempo: float,
                     lead_confidence: float = 0., bass_confidence: float = 0.,
                     global_distribution=None, scan_segments: Sequence[Dict] = (),
                     hop_length: int = 512) -> TonalEvidence:
    chroma, raw, low = fundamental_chroma(harmonic, sr, hop_length)
    bass_chroma, _, _ = fundamental_chroma(bass, sr, hop_length)
    evidence = TonalEvidence()
    evidence.add("harmony", chroma.sum(axis=1))
    evidence.add("raw_harmony", raw.sum(axis=1))
    evidence.add("low_frequency", bass_chroma.sum(axis=1), .8)
    evidence.add("global", global_distribution if global_distribution is not None else raw.sum(axis=1), .4)
    bass_reliability = bass_confidence if bass_confidence >= .45 else 0.
    evidence.add("bass", _events_distribution(bass_events, "all", tempo), bass_reliability)
    evidence.add("pedal", _events_distribution(bass_events, "all", tempo), bass_reliability)
    down, sustained, recurrent, ends, sections = _temporal_evidence(
        chroma, beat_frames, tempo, sr, hop_length, scan_segments)
    evidence.add("downbeats", down, .75 if len(beat_frames) >= 8 else .25)
    evidence.add("sustained", sustained, .6)
    evidence.add("recurrence", recurrent, .6 if len(sections) >= 2 else .2)
    evidence.add("section_endings", ends, .25)
    boundaries = (np.cumsum([float(x.get("duration_s", 0.)) for x in scan_segments]).tolist()
                  if not (len(scan_segments) == 1 and scan_segments[0].get("full_track")) else [])
    evidence.add("lead", _events_distribution(melody_events, "all", tempo), lead_confidence)
    evidence.add("lead_endings", _events_distribution(melody_events, "endings", tempo, boundaries), lead_confidence)
    evidence.add("lead_long", _events_distribution(melody_events, "long", tempo), lead_confidence)
    evidence.metadata = {
        "spectral_method": "unnormalized CQT with lower-fundamental harmonic residual",
        "raw_harmony_distribution": evidence.get("raw_harmony").tolist(),
        "section_distributions": sections,
        "section_endings_kind": "excerpt_tail_proxy",
        "lead_quality_is_heuristic": True,
        "bass_events": len(bass_events), "lead_events": len(melody_events),
    }
    return evidence


def _mode_for_tonic(evidence: TonalEvidence, tonic: int, prior: str) -> Dict:
    parts, contrast_total, weight_total = {}, 0., 0.
    # Root/fifth energy is mode-neutral. Bass overtones do not vote for major.
    for name, weight in (("harmony", .65), ("lead", .35)):
        v = np.roll(evidence.get(name), -tonic)
        third_mass = float(v[3] + v[4])
        sixth_mass = float(v[8] + v[9])
        seventh_mass = float(v[10] + v[11])
        contrast = (.76 * (v[3] - v[4]) / (third_mass + .025)
                    + .16 * (v[8] - v[9]) / (sixth_mass + .04)
                    + .08 * (v[10] - v[11]) / (seventh_mass + .05))
        availability = min(1., (third_mass + .3 * sixth_mass + .15 * seventh_mass) / .10)
        quality = evidence.reliability.get(name, 0.) * availability
        parts[name] = {
            "minor_third": round(float(v[3]), 5), "major_third": round(float(v[4]), 5),
            "minor_signature": round(float(v[3] + v[8] + v[10]), 5),
            "major_signature": round(float(v[4] + v[9] + v[11]), 5),
            "contrast_minor": round(float(contrast), 5), "reliability": round(quality, 5),
            "minor_scale_fit": round(sum(float(v[d]) for d in SCALES["minor"]), 5),
            "major_scale_fit": round(sum(float(v[d]) for d in SCALES["major"]), 5),
        }
        contrast_total += weight * quality * contrast
        weight_total += weight * quality
    # Normalizing available sources avoids punishing genuinely instrumental
    # material for having no reliable vocal/lead extraction. Availability still
    # limits acoustic strength in sparse or unresolved pitch collections.
    acoustic_log_odds = 7. * contrast_total / max(weight_total, .35)
    prior_probability = .9 if prior == "mostly_minor" else .5
    prior_log_odds = math.log(prior_probability / (1. - prior_probability))
    posterior = 1. / (1. + math.exp(-float(np.clip(acoustic_log_odds + prior_log_odds, -30., 30.))))
    forced = prior == "minor_only"
    if forced:
        posterior = 1.
    mode = "minor" if posterior >= .5 else "major"
    acoustic_strength = abs(math.tanh(acoustic_log_odds / 2.)) * min(1., weight_total / .45)
    # A prior deciding against weak acoustic evidence is not high confidence.
    if (mode == "minor") != (acoustic_log_odds >= 0.):
        acoustic_strength *= .3
    return {
        "selected_mode": mode,
        "minor": round(posterior, 6), "major": round(1. - posterior, 6),
        "acoustic_log_odds_minor": round(float(acoustic_log_odds), 5),
        "prior_probability_minor": prior_probability,
        "prior_log_odds_minor": round(prior_log_odds, 5),
        "evidence_strength": round(acoustic_strength, 5),
        "forced": forced, "evidence": parts,
    }


def infer_tonal_center(evidence: TonalEvidence, mode_prior: str = "auto",
                       style_profile: str = "general") -> Dict:
    prior = normalize_prior(mode_prior, style_profile)
    scores = np.zeros(12)
    total_weight = 0.
    contributions = {}
    for name, weight in TONIC_WEIGHTS.items():
        v = evidence.get(name)
        quality = evidence.reliability.get(name, 0.)
        if v.sum() <= 1e-12 or quality <= 0.:
            continue
        # Flat chroma conveys no center, even if every normalized bin is high.
        concentration = float(np.clip((v.max() - v.min()) / (v.max() + 1e-12), 0., 1.))
        q = quality * concentration
        fifth_weight = .10 if name in ("harmony", "global", "sustained") else .02
        salience = (v + fifth_weight * np.roll(v, -7)) / (v.max() * (1. + fifth_weight) + 1e-12)
        contribution = weight * q * salience
        contributions[name] = contribution
        scores += contribution
        total_weight += weight * q
    scores /= max(total_weight, 1e-12)
    order = sorted(range(12), key=lambda pc: (-scores[pc], pc))
    tonic = order[0]
    margin = float(scores[tonic] - scores[order[1]])
    tonic_confidence = float(np.clip(2. * margin / max(scores[tonic], 1e-12), 0., 1.))
    tonic_confidence *= min(1., total_weight / .45)
    probabilities = np.exp(7. * (scores - scores.max()))
    probabilities /= probabilities.sum()
    modes = {pc: _mode_for_tonic(evidence, pc, prior) for pc in range(12)}
    selected_mode = modes[tonic]
    confidence = math.sqrt(tonic_confidence * selected_mode["evidence_strength"])
    ambiguous_tonic = total_weight < .1 or margin < .07 or tonic_confidence < .3
    ambiguous_mode = selected_mode["evidence_strength"] < .4
    candidates = []
    for pc in range(12):
        for mode in ("major", "minor"):
            candidates.append({
                "tonic_pc": pc, "tonic": NOTE_NAMES[pc], "mode": mode,
                "score": round(float(probabilities[pc] * modes[pc][mode]), 6),
            })
    candidates.sort(key=lambda c: (-c["score"], c["tonic_pc"], c["mode"]))
    allowed = sorted((tonic + d) % 12 for d in SCALES[selected_mode["selected_mode"]])
    return {
        "engine_version": ENGINE_VERSION,
        "selection_policy": "tonic first; conditional mode second",
        "score_kind": "heuristic relative support, not measured accuracy",
        "requested_prior": mode_prior, "mode_prior": prior,
        "tonic_pc": tonic, "tonic": NOTE_NAMES[tonic], "mode": selected_mode["selected_mode"],
        "confidence": round(confidence, 5), "tonic_confidence": round(tonic_confidence, 5),
        "tonic_margin": round(margin, 5), "mode_confidence": selected_mode["evidence_strength"],
        "ambiguous": bool(ambiguous_tonic or ambiguous_mode),
        "ambiguous_tonic": bool(ambiguous_tonic), "ambiguous_mode": bool(ambiguous_mode),
        "has_tonal_evidence": bool(total_weight >= .1),
        "tonic_candidates": [{
            "tonic_pc": pc, "tonic": NOTE_NAMES[pc], "support": round(float(scores[pc]), 5),
            "relative_probability": round(float(probabilities[pc]), 6),
        } for pc in order],
        "key_candidates": candidates,
        "mode_candidates": {NOTE_NAMES[pc]: modes[pc] for pc in range(12)},
        "mode_diagnostics": selected_mode,
        "tonic_evidence": {name: round(float(evidence.get(name)[tonic] / max(evidence.get(name).max(), 1e-12)), 5)
                           for name in contributions},
        "tonic_contributions": {name: round(float(v[tonic] / max(total_weight, 1e-12)), 5)
                                for name, v in contributions.items()},
        "evidence": evidence.to_dict(),
        "tonal_contract": {
            "tonic_pc": tonic, "tonic": NOTE_NAMES[tonic], "mode": selected_mode["selected_mode"],
            "allowed_pitch_classes": allowed,
            "chromatic_allowance": 0., "confidence": round(confidence, 5),
        },
    }
