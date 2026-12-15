import json
import pathlib
import sys
import tempfile
import unittest

SCRIPTS_DIR = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import waa_runner


class WaaRunnerTests(unittest.TestCase):
    def test_load_waa_tasks_from_smoke_file(self):
        smoke = SCRIPTS_DIR.parent / "perf" / "waa-smoke.json"
        tasks = waa_runner.load_waa_tasks(smoke)
        self.assertEqual(len(tasks), 3)
        self.assertEqual(tasks[0]["id"], "notepad_draft")
        self.assertEqual(tasks[0]["apps"], ["notepad.exe"])

    def test_load_waa_tasks_from_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "01.json").write_text(
                json.dumps(
                    {
                        "id": "calc_add",
                        "instruction": "compute 2 + 2",
                        "related_apps": ["calculatorapp.exe"],
                    }
                ),
                encoding="utf-8",
            )
            tasks = waa_runner.load_waa_tasks(root)
            self.assertEqual(len(tasks), 1)
            self.assertEqual(tasks[0]["id"], "calc_add")
            self.assertEqual(tasks[0]["apps"], ["calculatorapp.exe"])

    def test_summarize_pass_computes_rate_and_cost(self):
        summary = waa_runner.summarize_pass(
            [
                {
                    "outcome": "committed",
                    "wall_ms": 2000.0,
                    "model_calls": 2,
                    "input_tokens": 1000,
                    "output_tokens": 200,
                },
                {
                    "outcome": "committed",
                    "wall_ms": 0.0,
                    "model_calls": 0,
                    "input_tokens": 0,
                    "output_tokens": 0,
                },
            ]
        )
        self.assertEqual(summary["tasks"], 2)
        self.assertEqual(summary["committed"], 2)
        self.assertEqual(summary["success_rate"], 1.0)
        self.assertEqual(summary["mean_planner_calls"], 1.0)
        self.assertGreater(summary["estimated_usd"], 0.0)


if __name__ == "__main__":
    unittest.main()
