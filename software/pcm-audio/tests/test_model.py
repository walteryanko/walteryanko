import tempfile
import unittest
from pathlib import Path

import numpy as np
from mido import MidiFile

from pcm.features import SongFeatures
from pcm.style_model import build_style_model
from pcm.composer import compose_to_midi
from pcm.style_aware import finalize_v05_model, resolve_relative_minor


class PCMTests(unittest.TestCase):
    def sample(self):
        melody = [
            {"midi": 64, "start_s": 0.0, "duration_s": 0.30},
            {"midi": 66, "start_s": 0.34, "duration_s": 0.30},
            {"midi": 67, "start_s": 0.68, "duration_s": 0.62},
            {"midi": 64, "start_s": 1.34, "duration_s": 0.30},
            {"midi": 64, "start_s": 2.30, "duration_s": 0.30},
            {"midi": 66, "start_s": 2.64, "duration_s": 0.30},
            {"midi": 67, "start_s": 2.98, "duration_s": 0.62},
            {"midi": 69, "start_s": 3.64, "duration_s": 0.95},
        ]
        bass = [
            {"midi": 36, "start_s": 0.0, "duration_s": 0.62},
            {"midi": 45, "start_s": 0.68, "duration_s": 0.62},
            {"midi": 41, "start_s": 1.36, "duration_s": 1.25},
            {"midi": 43, "start_s": 2.70, "duration_s": 1.25},
        ]
        chord_events = [
            {"label": "C", "relative": "0:maj", "duration_beats": 4.0},
            {"label": "Am", "relative": "9:min", "duration_beats": 2.0},
            {"label": "F", "relative": "5:maj", "duration_beats": 2.0},
            {"label": "G", "relative": "7:maj", "duration_beats": 4.0},
        ]
        return SongFeatures(
            path="demo.wav",
            title="demo",
            duration_s=180.0,
            tempo_bpm=96.0,
            tonic_pc=0,
            tonic="C",
            mode="major",
            energy=0.4,
            brightness=0.2,
            onset_density=2.0,
            chroma_mean=[0.20, 0.02, 0.10, 0.02, 0.15, 0.10, 0.02, 0.15, 0.02, 0.10, 0.02, 0.10],
            chords=["C", "Am", "F", "G"],
            relative_chords=["0:maj", "9:min", "5:maj", "7:maj"],
            chord_events=chord_events,
            melody_events=melody,
            section_bars=[8, 8, 16],
            role_mode="neural-mdx",
            role_confidence={
                "lead": 0.92,
                "bass": 0.82,
                "harmony": 0.88,
                "rhythm": 0.91,
                "texture": 0.72,
            },
            bass_events=bass,
            rhythm_pattern={
                "kick": {"0": 10, "8": 8},
                "snare": {"4": 9, "12": 10},
                "hat": {"0": 8, "2": 8, "4": 8, "6": 8, "8": 8, "10": 8, "12": 8, "14": 8},
                "density": 3.0,
            },
            texture_pattern={
                "pulse_steps": {"0": 5, "4": 4, "8": 5, "12": 4},
                "onset_density": 1.4,
                "brightness": 0.55,
            },
            style_profile="psytrance",
            tonal_field={
                "allowed_relative_pcs": [0, 2, 4, 5, 7, 9, 11],
                "scale_energy": 0.97,
                "chromaticity": 0.03,
                "stability": 0.84,
                "chord_changes": 2,
            },
            kick_bass_pattern={
                "kick_steps": {"0": 16, "4": 16, "8": 16, "12": 16},
                "bass_steps": {
                    "1": 12, "2": 12, "3": 12,
                    "5": 12, "6": 12, "7": 12,
                    "9": 12, "10": 12, "11": 12,
                    "13": 12, "14": 12, "15": 12,
                },
                "four_on_floor_score": 0.98,
                "bass_avoids_kick_score": 0.99,
                "rolling_bass_score": 0.95,
                "median_bass_duration_beats": 0.22,
            },
            analysis_version="0.5",
        )

    def test_build_model_has_source_roles(self):
        model = build_style_model([self.sample(), self.sample()], "Byaya")
        self.assertEqual(model["schema"], "pcm-style-v0.3")
        self.assertEqual(model["song_count"], 2)
        for role in ("lead_dna", "bass_dna", "harmony_dna", "rhythm_dna", "texture_dna", "form_dna"):
            self.assertIn(role, model)
        self.assertGreater(len(model["lead_dna"]["motifs"]), 0)
        self.assertEqual(model["role_confidence"]["lead"]["accepted_songs"], 2)

    def test_confidence_gate_rejects_bad_lead(self):
        bad = self.sample()
        bad.role_confidence["lead"] = 0.10
        model = build_style_model([bad], "Byaya")
        self.assertEqual(model["role_confidence"]["lead"]["accepted_songs"], 0)

    def test_generate_five_role_midi(self):
        model = build_style_model([self.sample(), self.sample()], "Byaya")
        model = finalize_v05_model(model, [self.sample(), self.sample()], "psytrance")
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "x.mid"
            info = compose_to_midi(
                model,
                out,
                bars=16,
                seed=123,
                identity_strength=0.9,
            )
            self.assertTrue(out.exists())
            self.assertGreater(out.stat().st_size, 0)
            self.assertEqual(info["bars"], 16)

            midi = MidiFile(out)
            names = []
            drum_channel_seen = False
            for track in midi.tracks:
                for msg in track:
                    if msg.type == "track_name":
                        names.append(msg.name)
                    if msg.type == "note_on" and getattr(msg, "channel", None) == 9:
                        drum_channel_seen = True
            self.assertIn("Harmony", names)
            self.assertIn("Bass DNA", names)
            self.assertIn("Lead DNA", names)
            self.assertIn("Texture DNA", names)
            self.assertIn("Rhythm DNA · GM Channel 10", names)
            self.assertTrue(drum_channel_seen)


    def test_musicality_pass_reduces_grid_saturation(self):
        model = build_style_model([self.sample(), self.sample()], "Yanko")
        model = finalize_v05_model(model, [self.sample(), self.sample()], "psytrance")
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "musicality.mid"
            info = compose_to_midi(
                model,
                out,
                bars=32,
                seed=670999,
                identity_strength=0.92,
            )
            self.assertEqual(info["composer_version"], "0.5.3")
            self.assertIn("musicality", info)
            self.assertIn("arrangement", info)
            self.assertLess(info["musicality"]["texture_notes_per_bar"], 10.0)
            self.assertLess(info["musicality"]["drum_hits_per_bar"], 20.0)
            self.assertLess(info["musicality"]["large_leap_rate"], 0.35)
            self.assertGreater(len(info["arrangement"]), 0)

    def test_relative_minor_resolver_prefers_fsharp_minor_over_a_major(self):
        sr = 22050
        frames = 128
        chroma = np.full((12, frames), 0.01, dtype=float)
        # A major / F# minor shared pitch collection.
        for pc in (9, 11, 1, 2, 4, 6, 8):
            chroma[pc, :] += 0.12
        # F# is the actual center: strong low-end and downbeat emphasis.
        chroma[6, :] += 0.18
        for frame in range(0, frames, 16):
            chroma[6, frame : frame + 3] += 0.65

        t = np.arange(sr * 4, dtype=float) / sr
        bass = (0.5 * np.sin(2 * np.pi * 92.4986 * t)).astype(np.float32)
        beat_frames = np.arange(0, 120, 4)
        melody = [
            {"midi": 66, "start_s": 0.0, "duration_s": 0.4},
            {"midi": 69, "start_s": 0.5, "duration_s": 0.4},
            {"midi": 66, "start_s": 1.2, "duration_s": 0.8},
            {"midi": 73, "start_s": 2.3, "duration_s": 0.4},
            {"midi": 69, "start_s": 2.8, "duration_s": 0.4},
            {"midi": 66, "start_s": 3.4, "duration_s": 0.5},
        ]

        tonic, mode, diagnostics = resolve_relative_minor(
            9,
            "major",
            chroma,
            bass,
            sr,
            beat_frames,
            melody,
            140.0,
            minor_prior=0.10,
        )
        self.assertEqual(tonic, 6)
        self.assertEqual(mode, "minor")
        self.assertTrue(diagnostics["switched_to_relative_minor"])

    def test_relative_minor_resolver_keeps_strong_major_center(self):
        sr = 22050
        frames = 128
        chroma = np.full((12, frames), 0.005, dtype=float)
        for pc in (9, 1, 4):
            chroma[pc, :] += 0.16
        chroma[9, :] += 0.70
        for frame in range(0, frames, 16):
            chroma[9, frame : frame + 3] += 1.0

        t = np.arange(sr * 4, dtype=float) / sr
        bass = (0.65 * np.sin(2 * np.pi * 110.0 * t)).astype(np.float32)
        beat_frames = np.arange(0, 120, 4)
        melody = [
            {"midi": 69, "start_s": 0.0, "duration_s": 0.5},
            {"midi": 73, "start_s": 0.6, "duration_s": 0.4},
            {"midi": 76, "start_s": 1.1, "duration_s": 0.5},
            {"midi": 69, "start_s": 1.8, "duration_s": 0.8},
            {"midi": 76, "start_s": 2.8, "duration_s": 0.4},
            {"midi": 69, "start_s": 3.4, "duration_s": 0.5},
        ]

        tonic, mode, diagnostics = resolve_relative_minor(
            9,
            "major",
            chroma,
            bass,
            sr,
            beat_frames,
            melody,
            140.0,
            minor_prior=0.10,
        )
        self.assertEqual(tonic, 9)
        self.assertEqual(mode, "major")
        self.assertFalse(diagnostics["switched_to_relative_minor"])

    def test_finalize_v05_requires_style_aware_schema(self):
        songs = [self.sample(), self.sample()]
        base = build_style_model(songs, "Yanko")
        model = finalize_v05_model(base, songs, "psytrance")

        self.assertEqual(model["schema"], "pcm-style-v0.5")
        self.assertEqual(model["style_profile"], "psytrance")
        self.assertIn("tonal_field_dna", model)
        self.assertIn("kick_bass_dna", model)
        self.assertIn("fingerprint_dna", model)
        self.assertGreater(
            model["kick_bass_dna"]["four_on_floor_score"],
            0.9,
        )
        self.assertGreater(
            model["kick_bass_dna"]["rolling_bass_score"],
            0.8,
        )

    def test_psytrance_harmony_stays_diatonic_and_sparse(self):
        songs = [self.sample(), self.sample()]
        model = finalize_v05_model(
            build_style_model(songs, "Yanko"),
            songs,
            "psytrance",
        )
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "psy.mid"
            info = compose_to_midi(
                model,
                out,
                key="C",
                mode="major",
                bars=32,
                seed=991,
                identity_strength=0.92,
                fingerprint_strength=0.88,
                tonal_lock_strength=0.99,
            )
            allowed = {
                "0:maj", "2:min", "4:min",
                "5:maj", "7:maj", "9:min",
            }
            self.assertTrue(set(info["relative_chords"]).issubset(allowed))
            self.assertLessEqual(
                info["tracks"]["harmony_events"],
                8,
            )
            self.assertEqual(info["composer_version"], "0.5.3")
            self.assertEqual(info["style_profile"], "psytrance")
            self.assertAlmostEqual(
                info["tonal_lock_strength"],
                0.99,
                places=3,
            )

    def test_psytrance_groove_has_four_on_floor_kick(self):
        songs = [self.sample(), self.sample()]
        model = finalize_v05_model(
            build_style_model(songs, "Yanko"),
            songs,
            "psytrance",
        )
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "groove.mid"
            compose_to_midi(
                model,
                out,
                key="C",
                mode="major",
                bars=8,
                seed=77,
                tonal_lock_strength=1.0,
            )
            midi = MidiFile(out)
            kicks = []
            for track in midi.tracks:
                absolute = 0
                for msg in track:
                    absolute += msg.time
                    if (
                        msg.type == "note_on"
                        and getattr(msg, "channel", None) == 9
                        and getattr(msg, "note", None) == 36
                        and getattr(msg, "velocity", 0) > 0
                    ):
                        kicks.append(absolute / midi.ticks_per_beat)

            self.assertGreaterEqual(len(kicks), 28)
            phases = {
                round((beat % 4.0) * 4.0) % 16
                for beat in kicks
            }
            self.assertTrue(phases.issubset({0, 4, 8, 12}))

    def test_seed_is_reproducible(self):
        songs = [self.sample(), self.sample()]
        model = finalize_v05_model(
            build_style_model(songs, "Byaya"),
            songs,
            "psytrance",
        )
        with tempfile.TemporaryDirectory() as td:
            a = Path(td) / "a.mid"
            b = Path(td) / "b.mid"
            compose_to_midi(
                model,
                a,
                bars=8,
                seed=777,
                identity_strength=0.85,
                tonal_lock_strength=0.99,
            )
            compose_to_midi(
                model,
                b,
                bars=8,
                seed=777,
                identity_strength=0.85,
                tonal_lock_strength=0.99,
            )
            self.assertEqual(a.read_bytes(), b.read_bytes())


if __name__ == "__main__":
    unittest.main()
