import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from osworld_run import dollars, measure, summarize, tasks


def step(source: str, input_tokens: int, output_tokens: int, cache_read: int = 0) -> dict:
    return {
        "source": source,
        "actions": [{"kind": "invoke"}],
        "request_bytes": 1000,
        "observe_ms": 10.0,
        "plan_ms": 500.0,
        "act_ms": 20.0,
        "tokens": {"input": input_tokens, "output": output_tokens, "cache_read": cache_read, "cache_creation": 0} if source == "model" else None,
    }


class MeasureTests(unittest.TestCase):
    def test_tokens_steps_and_time_are_summed(self):
        run = {"outcome": "committed", "wall_ms": 4000.0, "steps": [step("model", 1000, 50, 200), step("memory", 0, 0), step("model", 2000, 70)]}
        row = measure(run)
        self.assertEqual(row["steps"], 3)
        self.assertEqual(row["planner_calls"], 2)
        self.assertEqual(row["tokens"], {"input": 3000, "output": 120, "cache_read": 200, "cache_creation": 0})
        self.assertEqual(row["request_bytes"], 3000)
        self.assertEqual(row["plan_ms"], 1500.0)

    def test_dollars_need_both_prices(self):
        tokens = {"input": 1_000_000, "output": 100_000, "cache_read": 1_000_000, "cache_creation": 0}
        self.assertIsNone(dollars(tokens, None, 10.0, None))
        self.assertAlmostEqual(dollars(tokens, 1.0, 10.0, 0.1), 1.0 + 1.0 + 0.1)
        self.assertAlmostEqual(dollars(tokens, 1.0, 10.0, None), 1.0 + 1.0 + 1.0)


class SummaryTests(unittest.TestCase):
    def test_success_per_dollar(self):
        rows = [
            {"score": 1.0, "steps": 4, "planner_calls": 3, "request_bytes": 4000, "wall_ms": 2000, "dollars": 0.02},
            {"score": 0.0, "steps": 6, "planner_calls": 6, "request_bytes": 6000, "wall_ms": 4000, "dollars": 0.03},
        ]
        summary = summarize(rows)
        self.assertEqual(summary["success_rate"], 0.5)
        self.assertAlmostEqual(summary["dollars"], 0.05)
        self.assertAlmostEqual(summary["successes_per_dollar"], 20.0)
        self.assertEqual(summary["mean_request_bytes_per_step"], 1000)

    def test_unpriced_runs_report_no_dollars(self):
        rows = [{"score": 1.0, "steps": 1, "planner_calls": 1, "request_bytes": 10, "wall_ms": 1, "dollars": None}]
        self.assertIsNone(summarize(rows)["dollars"])
        self.assertIsNone(summarize(rows)["successes_per_dollar"])


class TaskListTests(unittest.TestCase):
    def test_domain_filter_and_limit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "evaluation_examples").mkdir()
            (root / "evaluation_examples" / "test_all.json").write_text(json.dumps({"gimp": ["a", "b"], "os": ["c"]}))
            chosen = tasks(root, "evaluation_examples/test_all.json", "gimp", [], 1)
            self.assertEqual([(domain, task_id) for domain, task_id, _ in chosen], [("gimp", "a")])
            self.assertEqual(chosen[0][2], root / "evaluation_examples" / "examples" / "gimp" / "a.json")
            self.assertEqual(len(tasks(root, "evaluation_examples/test_all.json", "all", ["c"], 0)), 1)


if __name__ == "__main__":
    unittest.main()
