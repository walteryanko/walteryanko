import unittest

import numpy as np

from pcm.tonal_center import (TonalEvidence, extract_evidence, infer_tonal_center,
                              fundamental_chroma, suppress_harmonics)


def distribution(tonic, intervals=(0,), weights=None):
    result = np.zeros(12)
    for interval, weight in zip(intervals, weights or [1.] * len(intervals)):
        result[(tonic + interval) % 12] += weight
    return result


def triad_evidence(tonic, mode):
    evidence = TonalEvidence()
    evidence.add("harmony", distribution(tonic, (0, 3 if mode == "minor" else 4, 7), (4., 2., 2.)))
    evidence.add("bass", distribution(tonic))
    evidence.add("lead", distribution(tonic, (0, 3 if mode == "minor" else 4, 7)), .8)
    return evidence


def synth_triad(tonic_midi, mode, seconds=2., sr=22050, overtones=True):
    t = np.arange(int(sr * seconds)) / sr
    signal = np.zeros_like(t)
    for degree in (0, 3 if mode == "minor" else 4, 7):
        hz = 440. * 2. ** ((tonic_midi + degree - 69.) / 12.)
        for harmonic in range(1, 7 if overtones else 2):
            signal += .1 / harmonic * np.sin(2 * np.pi * hz * harmonic * t)
    return signal.astype(np.float32)


class TonalCenterTests(unittest.TestCase):
    def test_same_tonic_a_major_and_a_minor(self):
        for mode in ("major", "minor"):
            r = infer_tonal_center(triad_evidence(9, mode), "mostly_minor", "psytrance")
            self.assertEqual((r["tonic_pc"], r["mode"]), (9, mode))

    def test_a_major_and_fsharp_minor_are_independent_centers(self):
        for tonic, mode in ((9, "major"), (6, "minor")):
            r = infer_tonal_center(triad_evidence(tonic, mode), "balanced")
            self.assertEqual((r["tonic_pc"], r["mode"]), (tonic, mode))

    def test_all_tonics_both_modes_transpose(self):
        for tonic in range(12):
            for mode in ("major", "minor"):
                with self.subTest(tonic=tonic, mode=mode):
                    r = infer_tonal_center(triad_evidence(tonic, mode), "mostly_minor")
                    self.assertEqual((r["tonic_pc"], r["mode"]), (tonic, mode))
                    self.assertEqual(len(r["tonic_candidates"]), 12)
                    self.assertEqual(len(r["key_candidates"]), 24)

    def test_relative_major_minor_ambiguity_is_reported(self):
        e = TonalEvidence()
        e.add("harmony", distribution(9, (0, 2, 4, 5, 7, 9, 11)))
        r = infer_tonal_center(e, "balanced")
        self.assertTrue(r["ambiguous_tonic"])

    def test_prior_does_not_change_tonic_ranking(self):
        e = triad_evidence(9, "major")
        rankings = [infer_tonal_center(e, p)["tonic_candidates"]
                    for p in ("mostly_minor", "minor_only", "balanced")]
        self.assertEqual(rankings[0], rankings[1])
        self.assertEqual(rankings[0], rankings[2])

    def test_strong_major_overcomes_prior(self):
        r = infer_tonal_center(triad_evidence(9, "major"), "mostly_minor")
        self.assertEqual(r["mode"], "major")
        self.assertLess(r["mode_diagnostics"]["minor"], .1)

    def test_strong_minor_detected_with_balanced_prior(self):
        self.assertEqual(infer_tonal_center(triad_evidence(9, "minor"), "balanced")["mode"], "minor")

    def test_mostly_minor_decides_open_fifth_without_false_confidence(self):
        e = TonalEvidence()
        e.add("bass", distribution(9))
        e.add("harmony", distribution(9, (0, 7)))
        r = infer_tonal_center(e, "mostly_minor")
        self.assertEqual(r["mode"], "minor")
        self.assertTrue(r["ambiguous_mode"])
        self.assertEqual(r["mode_confidence"], 0.)

    def test_balanced_prior_is_neutral(self):
        e = TonalEvidence()
        e.add("bass", distribution(9))
        e.add("harmony", distribution(9, (0, 7)))
        r = infer_tonal_center(e, "balanced")
        self.assertEqual(r["mode_diagnostics"]["minor"], .5)
        self.assertEqual(r["mode_diagnostics"]["prior_log_odds_minor"], 0.)

    def test_minor_only_is_explicitly_forced(self):
        r = infer_tonal_center(triad_evidence(9, "major"), "minor_only")
        self.assertEqual(r["mode"], "minor")
        self.assertTrue(r["mode_diagnostics"]["forced"])

    def test_auto_uses_style_not_track_name(self):
        e = TonalEvidence()
        e.add("bass", distribution(9))
        self.assertEqual(infer_tonal_center(e, "auto", "psytrance")["mode_prior"], "mostly_minor")
        self.assertEqual(infer_tonal_center(e, "auto", "general")["mode_prior"], "balanced")

    def test_no_or_flat_evidence_is_ambiguous(self):
        for values in (np.zeros(12), np.ones(12)):
            e = TonalEvidence()
            e.add("harmony", values)
            r = infer_tonal_center(e)
            self.assertTrue(r["ambiguous"])
            self.assertFalse(r["has_tonal_evidence"])
            self.assertEqual(r["confidence"], 0.)

    def test_bass_dominates_misleading_harmonic_root(self):
        e = TonalEvidence()
        e.add("bass", distribution(6))
        e.add("harmony", distribution(9, (0, 4, 7)))
        self.assertEqual(infer_tonal_center(e)["tonic_pc"], 6)

    def test_downbeats_can_establish_tonic(self):
        e = TonalEvidence()
        e.add("global", distribution(0))
        e.add("downbeats", distribution(4))
        self.assertEqual(infer_tonal_center(e)["tonic_pc"], 4)

    def test_lead_endings_can_establish_tonic(self):
        e = TonalEvidence()
        e.add("global", distribution(0))
        e.add("lead_endings", distribution(9))
        self.assertEqual(infer_tonal_center(e)["tonic_pc"], 9)

    def test_pedal_can_establish_tonic(self):
        e = TonalEvidence()
        e.add("global", distribution(0))
        e.add("pedal", distribution(2))
        self.assertEqual(infer_tonal_center(e)["tonic_pc"], 2)

    def test_harmonic_residual_removes_false_major_third_partial(self):
        raw = np.zeros((84, 16))
        raw[9] = 1.
        raw[21] = .5
        raw[28] = .3
        raw[37] = .16  # fifth partial = C# over A, not a chord third
        corrected = suppress_harmonics(raw)
        self.assertLess(corrected[37].mean(), .01)
        self.assertEqual(corrected[9].mean(), 1.)

    def test_real_synthetic_audio_preserves_strong_major_and_minor(self):
        sr = 22050
        for mode in ("major", "minor"):
            audio = synth_triad(45, mode)
            bass = .3 * np.sin(2 * np.pi * 110 * np.arange(len(audio)) / sr).astype(np.float32)
            e = extract_evidence(audio, bass, sr, [], [],
                                 [{"midi": 45, "start_s": 0., "duration_s": 2.}],
                                 140., bass_confidence=.9)
            r = infer_tonal_center(e, "mostly_minor")
            self.assertEqual((r["tonic_pc"], r["mode"]), (9, mode))

    def test_audio_pedal_overtones_are_not_strong_major_evidence(self):
        sr = 22050
        t = np.arange(sr*2) / sr
        audio = sum(.2/k * np.sin(2*np.pi*110*k*t) for k in range(1,7)).astype(np.float32)
        c, raw, _ = fundamental_chroma(audio, sr)
        e = TonalEvidence()
        e.add("harmony", c.sum(axis=1)); e.add("bass", distribution(9))
        r = infer_tonal_center(e, "mostly_minor")
        self.assertEqual((r["tonic_pc"], r["mode"]), (9, "minor"))
        self.assertTrue(r["ambiguous_mode"])
        self.assertLess(e.get("harmony")[1], (raw.sum(axis=1)/raw.sum())[1])

    def test_silence_and_nonfinite_values_do_not_crash(self):
        e = TonalEvidence()
        e.add("harmony", [np.nan, np.inf] + [0.] * 10)
        r = infer_tonal_center(e)
        self.assertEqual(r["confidence"], 0.)
        self.assertTrue(r["ambiguous"])
        with self.assertRaises(ValueError):
            e.add("bass", [1, 2])
        with self.assertRaises(ValueError):
            infer_tonal_center(e, "force_the_expected_answer")


if __name__ == "__main__":
    unittest.main()
