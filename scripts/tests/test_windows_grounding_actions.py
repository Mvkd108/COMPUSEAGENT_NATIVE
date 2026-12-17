import importlib.util
from pathlib import Path
import unittest


SPEC = importlib.util.spec_from_file_location(
    "windows_grounding_actions",
    Path(__file__).resolve().parents[2] / "benchmarks/windows-grounding-actions.py",
)
grounding = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(grounding)


class WindowsGroundingActionsTests(unittest.TestCase):
    def test_scores_oracle_success_separately_from_agent_commit(self):
        rows = [
            {"oracle_success": True, "outcome": "committed", "model_calls": 0, "wall_ms": 100},
            {"oracle_success": True, "outcome": "indeterminate", "model_calls": 3, "wall_ms": 500},
            {"oracle_success": False, "outcome": "committed", "model_calls": 2, "wall_ms": 400},
        ]
        self.assertEqual(grounding.summarize(rows), {
            "trials": 3, "oracle_success": 2, "verified_commits": 1, "false_commits": 1,
            "model_calls": 5, "median_wall_ms": 400,
        })
