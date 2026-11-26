import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from engines.piper_engine import PiperEngine


class PiperPairTests(unittest.TestCase):
    def test_catalogue_ignores_incomplete_pairs_and_keeps_working_voices(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "piper"
            root.mkdir()
            engine = PiperEngine(folder, command=[sys.executable])
            for name in ("broken", "missing", "голос"):
                (root / (name + ".onnx")).write_bytes(b"test")
            (root / "broken.onnx.json").write_text("[]")
            (root / "голос.onnx.json").write_text(json.dumps({"audio": {"sample_rate": 22050}, "phoneme_id_map": {}}))
            self.assertEqual([voice["id"] for voice in engine.list_voices()], ["piper:голос"])
            with self.assertRaisesRegex(ValueError, "PIPER_PAIR"):
                engine.synthesize("Hi", "piper:missing", "unused.wav", 1, 0, lambda _: None)

    def test_absent_runtime_has_an_actionable_reason(self):
        engine = PiperEngine()
        with patch.object(engine, "_command", return_value=None):
            self.assertIn("PIPER_RUNTIME_MISSING", engine.unavailable_reason())
