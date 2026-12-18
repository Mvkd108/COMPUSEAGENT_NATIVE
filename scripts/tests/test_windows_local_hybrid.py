import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location(
    "windows_local_hybrid", Path(__file__).resolve().parents[2] / "benchmarks/windows-local-hybrid.py",
)
hybrid = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hybrid)


class WindowsLocalHybridTests(unittest.TestCase):
    def test_creates_output_parent_before_starting_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "missing" / "nested" / "result.json"

            def start_fixture(*args, **kwargs):
                self.assertTrue(out.parent.is_dir())
                raise RuntimeError("fixture not started")

            with (
                patch("sys.argv", ["windows-local-hybrid.py", "--out", str(out)]),
                patch.object(hybrid.subprocess, "Popen", side_effect=start_fixture),
                self.assertRaisesRegex(RuntimeError, "fixture not started"),
            ):
                hybrid.main()

    def test_unique_contained_match_can_skip_vision(self):
        rect = (100, 200, 300, 400)
        target = {"label": "Apply", "box": (115, 225, 135, 275)}
        self.assertEqual(hybrid.unique_center([target], "apply", rect), (0.125, 0.25))
        self.assertIsNone(hybrid.unique_center([target, target], "apply", rect))
        self.assertIsNone(hybrid.unique_center([target], "preview", rect))
        self.assertIsNone(hybrid.unique_center([target], "apply", (120, 200, 300, 400)))
