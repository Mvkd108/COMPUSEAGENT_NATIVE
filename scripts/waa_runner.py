#!/usr/bin/env python3
import argparse
import json
import pathlib
import subprocess
import sys
import tempfile
import time


def load_waa_tasks(path):
    target = pathlib.Path(path)
    if target.is_dir():
        tasks = []
        for file_path in sorted(target.rglob("*.json")):
            data = json.loads(file_path.read_text(encoding="utf-8"))
            if isinstance(data, dict) and "instruction" in data:
                tasks.append(normalize_task(data, file_path.stem))
        return tasks
    data = json.loads(target.read_text(encoding="utf-8"))
    if isinstance(data, list):
        return [normalize_task(item, f"task-{idx}") for idx, item in enumerate(data)]
    if isinstance(data, dict) and "tasks" in data:
        return [
            normalize_task(item, f"task-{idx}")
            for idx, item in enumerate(data["tasks"])
        ]
    raise ValueError(f"unsupported WAA suite format in {path}")


def normalize_task(item, fallback_id):
    apps = item.get("apps") or item.get("related_apps") or ["notepad.exe"]
    if isinstance(apps, str):
        apps = [apps]
    return {
        "id": str(item.get("id", fallback_id)),
        "instruction": str(item["instruction"]),
        "apps": [str(app) for app in apps],
        "max_steps": int(item.get("max_steps", 8)),
    }


def summarize_pass(results, input_cost_per_m=0.20, output_cost_per_m=0.60):
    total = len(results)
    if total == 0:
        return {
            "tasks": 0,
            "committed": 0,
            "success_rate": 0.0,
            "mean_wall_ms": 0.0,
            "mean_planner_calls": 0.0,
            "input_tokens": 0,
            "output_tokens": 0,
            "estimated_usd": 0.0,
        }
    committed = sum(1 for r in results if r.get("outcome") == "committed")
    wall_ms = sum(float(r.get("wall_ms", 0.0)) for r in results)
    calls = sum(int(r.get("model_calls", 0)) for r in results)
    in_tok = sum(int(r.get("input_tokens", 0)) for r in results)
    out_tok = sum(int(r.get("output_tokens", 0)) for r in results)
    usd = (in_tok / 1_000_000.0) * input_cost_per_m + (
        out_tok / 1_000_000.0
    ) * output_cost_per_m
    return {
        "tasks": total,
        "committed": committed,
        "success_rate": round(committed / total, 4),
        "mean_wall_ms": round(wall_ms / total, 1),
        "mean_planner_calls": round(calls / total, 2),
        "input_tokens": in_tok,
        "output_tokens": out_tok,
        "estimated_usd": round(usd, 6),
    }


def run_single_task(compuse_bin, task, memory_path, provider, model):
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tmp:
        report_path = pathlib.Path(tmp.name)
    cmd = [str(compuse_bin), "run"]
    for app in task["apps"]:
        cmd.extend(["--app", app])
    if provider:
        cmd.extend(["--provider", provider])
    if model:
        cmd.extend(["--model", model])
    cmd.extend(["--mode", "background"])
    cmd.extend(["--max-steps", str(task["max_steps"])])
    cmd.extend(["--memory", str(memory_path)])
    cmd.extend(["--json", str(report_path)])
    cmd.extend(["--", task["instruction"]])

    started = time.perf_counter()
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    elapsed_ms = (time.perf_counter() - started) * 1000.0

    record = {
        "id": task["id"],
        "exit_code": proc.returncode,
        "outcome": "failed",
        "wall_ms": round(elapsed_ms, 1),
        "model_calls": 0,
        "input_tokens": 0,
        "output_tokens": 0,
    }
    if report_path.exists():
        try:
            payload = json.loads(report_path.read_text(encoding="utf-8"))
            record["outcome"] = payload.get("outcome", "failed")
            record["wall_ms"] = float(payload.get("wall_ms", elapsed_ms))
            steps = payload.get("steps", [])
            planner_calls = payload.get("planner_calls")
            record["model_calls"] = (
                int(planner_calls)
                if planner_calls is not None
                else sum(1 for s in steps if s.get("source") != "memory")
            )
            record["input_tokens"] = sum(
                int((s.get("tokens") or {}).get("input", 0)) for s in steps
            )
            record["output_tokens"] = sum(
                int((s.get("tokens") or {}).get("output", 0)) for s in steps
            )
        except json.JSONDecodeError:
            pass
        report_path.unlink(missing_ok=True)
    return record


def main(argv=None):
    parser = argparse.ArgumentParser(description="Compuse WindowsAgentArena runner")
    parser.add_argument("--suite", required=True)
    parser.add_argument("--compuse", default="compuse")
    parser.add_argument("--provider", default="fireworks")
    parser.add_argument("--model", default="")
    parser.add_argument("--passes", type=int, default=2)
    parser.add_argument("--out", default="")
    args = parser.parse_args(argv)

    tasks = load_waa_tasks(args.suite)
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as mem_tmp:
        memory_path = pathlib.Path(mem_tmp.name)
    memory_path.unlink(missing_ok=True)

    passes = []
    for pass_idx in range(1, max(1, args.passes) + 1):
        results = [
            run_single_task(
                args.compuse, task, memory_path, args.provider, args.model
            )
            for task in tasks
        ]
        summary = summarize_pass(results)
        passes.append({"pass": pass_idx, "summary": summary, "tasks": results})
        print(
            f"Pass {pass_idx}: success_rate={summary['success_rate'] * 100:.1f}% "
            f"calls={summary['mean_planner_calls']:.2f} "
            f"wall={summary['mean_wall_ms']:.1f}ms "
            f"est=${summary['estimated_usd']:.5f}"
        )

    memory_path.unlink(missing_ok=True)
    report = {"suite": args.suite, "provider": args.provider, "passes": passes}
    if args.model:
        report["model"] = args.model
    if args.out:
        pathlib.Path(args.out).write_text(
            json.dumps(report, indent=2) + "\n", encoding="utf-8"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
