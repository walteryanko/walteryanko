import json
from pathlib import Path
import tempfile
import unittest

from pcm.calibration import (ensure_labels, evaluate_calibration, format_report,
    load_labels, resolve_track, run_calibration, save_label, validate_labels)


class CalibrationTests(unittest.TestCase):
    def test_clean_install_has_no_personal_labels(self):
        with tempfile.TemporaryDirectory() as td:
            labels = load_labels(ensure_labels(Path(td) / "labels.json"))
            self.assertEqual(len(labels), 0)
            self.assertTrue(all(l["expected_mode"] == "minor" and l["expected_tonic"] is None for l in labels))

    def test_partial_mode_label_has_no_tonic_or_full_key_metric(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"F#"}])
        self.assertTrue(r["passed"])
        self.assertEqual(r["metrics"]["mode_accuracy"], 1.)
        self.assertIsNone(r["metrics"]["tonic_accuracy"])
        self.assertIsNone(r["metrics"]["full_key_accuracy"])
        self.assertEqual(r["tracks"][0]["tonic_result"], "NOT_LABELED")

    def test_partial_tonic_label_does_not_evaluate_mode(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_tonic":"Gb"}],
            [{"track":"a.wav", "detected_mode":"major", "detected_tonic":"F#"}])
        self.assertEqual(r["metrics"]["tonic_accuracy"], 1.)
        self.assertIsNone(r["metrics"]["mode_accuracy"])
        self.assertIsNone(r["metrics"]["full_key_accuracy"])

    def test_full_key_label_is_evaluated(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_tonic":"A", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"A"}])
        self.assertEqual(r["metrics"]["full_key_accuracy"], 1.)

    def test_mismatch_is_not_automatically_a_regression(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"major", "detected_tonic":"A"}])
        self.assertFalse(r["passed"])
        self.assertEqual(r["metrics"]["failed_track_count"], 1)
        self.assertEqual(r["metrics"]["regression_count"], 0)

    def test_previous_pass_becoming_fail_is_regression(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"major", "detected_tonic":"A"}],
            {"tracks":[{"track":"a.wav", "mode_result":"PASS"}]})
        self.assertEqual(r["metrics"]["regression_count"], 1)
        self.assertIn("REGRESSION", format_report(r))

    def test_missing_audio_never_passes_or_returns_100_percent(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}], [])
        self.assertFalse(r["passed"])
        self.assertIsNone(r["metrics"]["mode_accuracy"])
        self.assertEqual(r["metrics"]["missing_audio_count"], 1)
        self.assertEqual(r["tracks"][0]["mode_result"], "MISSING_AUDIO")
        self.assertIn("NOT EVALUATED", format_report(r))

    def test_forced_minor_cannot_pass_quality_gate(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"A", "forced_mode":True}])
        self.assertFalse(r["passed"])
        self.assertEqual(r["metrics"]["forced_mode_count"], 1)

    def test_silence_cannot_pass_mode_label_via_prior(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"C", "has_tonal_evidence":False}])
        self.assertFalse(r["passed"])

    def test_invalid_labels_are_rejected(self):
        for labels in ([{"track":"a", "expected_mode":"dorian"}],
                       [{"track":"a", "expected_tonic":"H"}],
                       [{"track":"a"}],
                       [{"track":"a", "expected_mode":"minor"}, {"track":"A", "expected_mode":"major"}]):
            with self.assertRaises(ValueError):
                validate_labels(labels)

    def test_save_preserves_other_and_existing_user_labels(self):
        with tempfile.TemporaryDirectory() as td:
            p = ensure_labels(Path(td) / "labels.json")
            save_label(p, "Fixture-A.wav", "minor", "F#")
            ensure_labels(p)
            labels = load_labels(p)
            self.assertEqual(len(labels), 1)
            self.assertEqual(next(l for l in labels if l["track"] == "Fixture-A.wav")["expected_tonic"], "F#")

    def test_duplicate_basename_is_not_arbitrarily_selected(self):
        with tempfile.TemporaryDirectory() as td:
            paths = [Path(td)/"a"/"song.wav", Path(td)/"b"/"song.wav"]
            for p in paths:
                p.parent.mkdir();p.write_bytes(b"test")
            with self.assertRaises(ValueError):
                resolve_track({"track":"song.wav"}, paths)
            self.assertEqual(resolve_track({"track":str(paths[1])}, paths), paths[1].resolve())

    def test_yanko_prefix_matches_the_confirmed_reference_without_renaming_audio(self):
        with tempfile.TemporaryDirectory() as td:
            paths = []
            labels = load_labels(ensure_labels(Path(td) / "labels.json"))
            labels = [{"track": "Fixture-A.wav", "expected_mode": "minor"}]
            for label in labels:
                path = Path(td) / ("Yanko - " + label["track"])
                path.touch(); paths.append(path)
            for label, path in zip(labels, paths):
                self.assertEqual(resolve_track(label, paths), path.resolve())

    def test_exact_title_wins_over_artist_prefix_alias(self):
        with tempfile.TemporaryDirectory() as td:
            paths = [Path(td)/"Fixture-B.wav", Path(td)/"Yanko - Fixture-B.wav"]
            for p in paths: p.touch()
            self.assertEqual(resolve_track({"track":"Fixture-B.wav"}, paths), paths[0].resolve())

    def test_ambiguous_artist_prefix_match_requires_explicit_path(self):
        with tempfile.TemporaryDirectory() as td:
            paths = [Path(td)/"a"/"Yanko - Fixture-B.wav", Path(td)/"b"/"Yanko - Fixture-B.wav"]
            for p in paths: p.parent.mkdir();p.touch()
            with self.assertRaises(ValueError):
                resolve_track({"track":"Fixture-B.wav"}, paths)

    def test_artist_prefix_does_not_match_a_remix_or_unrelated_artist(self):
        with tempfile.TemporaryDirectory() as td:
            paths = [Path(td)/"Yanko - Fixture-B remix.wav", Path(td)/"Other - Fixture-B.wav"]
            for p in paths: p.touch()
            self.assertIsNone(resolve_track({"track":"Fixture-B.wav"}, paths))

    def test_prior_selected_minor_with_ambiguous_mode_fails_quality_gate(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"A",
              "ambiguous":True, "ambiguous_mode":True, "ambiguous_tonic":False}])
        self.assertEqual(r["metrics"]["mode_accuracy"], 1.)
        self.assertFalse(r["passed"])
        self.assertEqual(r["metrics"]["unresolved_labeled_count"], 1)

    def test_unknown_tonic_ambiguity_does_not_fail_a_resolved_mode_label(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_mode":"minor"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"A",
              "ambiguous":True, "ambiguous_mode":False, "ambiguous_tonic":True}])
        self.assertTrue(r["passed"])

    def test_tonic_ambiguity_fails_a_tonic_label(self):
        r = evaluate_calibration([{"track":"a.wav", "expected_tonic":"A"}],
            [{"track":"a.wav", "detected_mode":"minor", "detected_tonic":"A",
              "ambiguous":True, "ambiguous_mode":False, "ambiguous_tonic":True}])
        self.assertFalse(r["passed"])

    def test_four_absent_tracks_generate_honest_persisted_report(self):
        with tempfile.TemporaryDirectory() as td:
            td = Path(td)
            def no_analysis(*args, **kwargs):
                self.fail("No audio should enter the analyzer")
            (td/"labels.json").write_text(json.dumps([{"track": f"Fixture-{i}.wav", "expected_mode": "minor"} for i in range(4)]))
            r = run_calibration([], td/"labels.json", td/"cache", td/"report", analyzer=no_analysis)
            self.assertEqual(r["metrics"]["missing_audio_count"], 4)
            self.assertIsNone(r["metrics"]["mode_accuracy"])
            self.assertTrue((td/"report"/"tonal_report.md").exists())
            self.assertEqual(json.loads((td/"report"/"tonal_report.json").read_text())["metrics"], r["metrics"])


if __name__ == "__main__":
    unittest.main()
