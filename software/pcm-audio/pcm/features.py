from __future__ import annotations

from dataclasses import dataclass, asdict, field
from typing import Dict, List


@dataclass
class SongFeatures:
    path: str
    title: str
    duration_s: float
    tempo_bpm: float
    tonic_pc: int
    tonic: str
    mode: str
    energy: float
    brightness: float
    onset_density: float
    chroma_mean: List[float]
    chords: List[str]
    relative_chords: List[str]
    chord_events: List[Dict] = field(default_factory=list)
    melody_events: List[Dict] = field(default_factory=list)
    section_bars: List[int] = field(default_factory=list)

    # v0.3 Source-Aware DNA
    role_mode: str = "mix"
    role_confidence: Dict[str, float] = field(default_factory=dict)
    bass_events: List[Dict] = field(default_factory=list)
    rhythm_pattern: Dict = field(default_factory=dict)
    texture_pattern: Dict = field(default_factory=dict)
    role_meta: Dict = field(default_factory=dict)

    # v0.5 Style-Aware DNA
    style_profile: str = "general"
    tonal_field: Dict = field(default_factory=dict)
    kick_bass_pattern: Dict = field(default_factory=dict)
    analysis_version: str = "0.3"

    def to_dict(self) -> Dict:
        return asdict(self)
