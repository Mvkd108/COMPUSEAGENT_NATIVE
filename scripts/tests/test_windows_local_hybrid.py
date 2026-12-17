import importlib.util
import unittest
from pathlib import Path


SPEC = importlib.util.spec_from_file_location(
    "windows_local_hybrid", Path(__file__).resolve().parents[2] / "benchmarks/windows-local-hybrid.py",
)
hybrid = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hybrid)


class WindowsLocalHybridTests(unittest.TestCase):
    def test_unique_contained_match_can_skip_vision(self):
        rect = (100, 200, 300, 400)
        target = {"label": "Apply", "box": (115, 225, 135, 275)}
        self.assertEqual(hybrid.unique_center([target], "apply", rect), (0.125, 0.25))
        self.assertIsNone(hybrid.unique_center([target, target], "apply", rect))
        self.assertIsNone(hybrid.unique_center([target], "preview", rect))
        self.assertIsNone(hybrid.unique_center([target], "apply", (120, 200, 300, 400)))
