"""Exercise the training worker without creating a Tk window."""
from pathlib import Path
from queue import Queue
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import main
from pcm.calibration import load_labels, resource_path


class CalibrationFlowTests(unittest.TestCase):
    def test_four_prefixed_pilot_tracks_run_calibration_before_model_training(self):
        labels=[{"track": f"Fixture-{i}.wav", "expected_mode":"minor"} for i in range(4)]
        with tempfile.TemporaryDirectory() as td:
            paths=[Path(td)/("Yanko - "+label["track"]) for label in labels]
            for path in paths:path.touch()
            worker=SimpleNamespace(worker_q=Queue(),project={})
            report={"passed":False,"quality_gate":"FAIL_OR_INCOMPLETE"}
            with patch("main.load_labels",return_value=labels),patch("main.run_calibration",return_value=report) as calibration, \
                 patch("pcm.source_analysis.analyze_source_aware") as analyzer,patch("main.build_style_model") as builder:
                main.PCMApp._train_worker(worker,paths,"Yanko","neural",90.,"psytrance","mostly_minor")
            calibration.assert_called_once()
            analyzer.assert_not_called();builder.assert_not_called()
            self.assertEqual(worker.worker_q.get(),("diagnostic_report",report))
            kind,message=worker.worker_q.get()
            self.assertEqual(kind,"error");self.assertIn("Calibration Set",message)

    def test_large_corpus_cannot_silently_skip_missing_calibration_references(self):
        labels=[{"track": f"Fixture-{i}.wav", "expected_mode":"minor"} for i in range(4)]
        worker=SimpleNamespace(worker_q=Queue(),project={})
        with patch("main.load_labels",return_value=labels),patch("main.run_calibration",return_value={"passed":False}) as calibration, \
             patch("main.build_style_model") as builder:
            main.PCMApp._train_worker(worker,[f"unknown-{i}.wav" for i in range(66)],"Yanko","dsp",90.,"psytrance","auto")
        calibration.assert_called_once();builder.assert_not_called()


if __name__=="__main__":
    unittest.main()
