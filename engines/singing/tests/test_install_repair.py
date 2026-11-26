import hashlib
from pathlib import Path
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from setup_singing import install_archive


class RepairTests(unittest.TestCase):
    def test_partial_install_repairs_only_pinned_files(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            archive = root / "bank.zip"
            required = {"dictionary.yaml": b"words", "ds/model.onnx": b"fixture"}
            with zipfile.ZipFile(archive, "w") as output:
                for name, content in required.items():
                    output.writestr(name, content)
            data = archive.read_bytes()
            assets = {"models/test/" + name: hashlib.sha256(value).hexdigest() for name, value in required.items()}
            args = (root, "test", archive.as_uri(), len(data), hashlib.sha256(data).hexdigest(), assets)
            install_archive(*args)
            target = root / "models/test"
            (target / "local.txt").write_text("keep me")
            (target / "dictionary.yaml").unlink()
            (target / "ds/model.onnx").write_bytes(b"corrupt")
            install_archive(*args)
            self.assertEqual((target / "local.txt").read_text(), "keep me")
            for name, expected in required.items():
                self.assertEqual((target / name).read_bytes(), expected)
            archive.unlink()
            install_archive(*args)  # A verified installation stays usable offline.
