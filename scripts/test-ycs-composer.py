"""Synthetic, offline package tests. Personal DNA/corpus never enters CI."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
PYTHON = ROOT / "runtime/python/python.exe" if sys.platform == "win32" else Path(sys.executable)


def worker(request):
    result = subprocess.run(
        [str(PYTHON), "-I", str(ROOT / "composer/worker.py")],
        input=json.dumps(request).encode(), capture_output=True, timeout=60,
        cwd=tempfile.gettempdir(), check=True,
    )
    return json.loads(result.stdout)


class ComposerPackageTests(unittest.TestCase):
    def test_isolated_independent_generation_is_deterministic_and_editable(self):
        request = {"op": "compose", "intent": {"bars": 4, "seed": 123}, "collection": "DORIAN"}
        first = worker(request)
        self.assertTrue(first["ok"], first)
        self.assertEqual(first, worker(request))
        tracks = first["result"]["tracks"]
        self.assertTrue(tracks)
        self.assertTrue(any(t["notes"] for t in tracks))
        self.assertFalse(first["result"]["receipt"]["personal_model"])
        self.assertIsNone(first["result"]["receipt"]["dna_sha256"])
        self.assertTrue(all(0 <= n["pitch"] <= 127 and n["length"] > 0 for t in tracks for n in t["notes"]))

    def test_unapproved_model_is_rejected_and_never_modified(self):
        with tempfile.TemporaryDirectory(prefix="YCS model ação ") as temporary:
            path = Path(temporary) / "candidate.json"
            data = b'{"schema":"symbolic-composer-dna-v1"}'
            path.write_bytes(data)
            result = worker({"op": "verify", "dna_path": str(path)})
            self.assertFalse(result["ok"])
            self.assertIn("Golden", result["error"])
            self.assertEqual(path.read_bytes(), data)

    def test_unknown_composition_parameters_are_rejected(self):
        result = worker({"op": "compose", "intent": {"bars": 4, "train": True}})
        self.assertFalse(result["ok"])
        self.assertIn("não reconhecidos", result["error"])

    def test_independent_mode_ignores_a_selected_model_without_touching_it(self):
        with tempfile.TemporaryDirectory(prefix="YCS independent ") as temporary:
            path = Path(temporary) / "selected-model.json"
            data = b'{"schema":"symbolic-composer-dna-v1","unapproved":true}'
            path.write_bytes(data)
            result = worker({"op": "compose", "dna_path": str(path), "independent": True,
                             "intent": {"bars": 4, "seed": 123}})
            self.assertTrue(result["ok"], result)
            self.assertFalse(result["result"]["receipt"]["personal_model"])
            self.assertIsNone(result["result"]["receipt"]["dna_sha256"])
            self.assertEqual(path.read_bytes(), data)


if __name__ == "__main__":
    unittest.main(verbosity=2)
