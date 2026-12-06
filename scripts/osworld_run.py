import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

GAVE_UP = "planner_gave_up"


def tasks(osworld: Path, meta: str, domain: str, only: list[str], limit: int) -> list[tuple[str, str, Path]]:
    listing = json.loads((osworld / meta).read_text(encoding="utf-8"))
    chosen = []
    for name, ids in sorted(listing.items()):
        if domain != "all" and name != domain:
            continue
        for task_id in ids:
            if only and task_id not in only:
                continue
            chosen.append((name, task_id, osworld / "evaluation_examples" / "examples" / name / f"{task_id}.json"))
    return chosen[:limit] if limit else chosen


def dollars(tokens: dict, price_input: float | None, price_output: float | None, price_cache_read: float | None) -> float | None:
    if price_input is None or price_output is None:
        return None
    cache_price = price_input if price_cache_read is None else price_cache_read
    return (
        tokens["input"] * price_input
        + tokens["cache_read"] * cache_price
        + tokens["cache_creation"] * price_input
        + tokens["output"] * price_output
    ) / 1_000_000


def measure(run: dict) -> dict:
    steps = run.get("steps", [])
    tokens = {"input": 0, "output": 0, "cache_read": 0, "cache_creation": 0}
    for step in steps:
        for key in tokens:
            tokens[key] += (step.get("tokens") or {}).get(key) or 0
    model_steps = [step for step in steps if step.get("source") == "model"]
    return {
        "outcome": run.get("outcome"),
        "refusal": run.get("refusal"),
        "failure": run.get("failure"),
        "steps": len(steps),
        "planner_calls": len(model_steps),
        "actions": sum(len(step.get("actions", [])) for step in steps),
        "tokens": tokens,
        "request_bytes": sum(step.get("request_bytes", 0) for step in steps),
        "observe_ms": sum(step.get("observe_ms", 0) for step in steps),
        "plan_ms": sum(step.get("plan_ms", 0) for step in steps),
        "act_ms": sum(step.get("act_ms", 0) for step in steps),
        "wall_ms": run.get("wall_ms", 0),
    }


def summarize(rows: list[dict]) -> dict:
    count = len(rows)
    if count == 0:
        return {"tasks": 0}
    scored = sum(row["score"] for row in rows)
    priced = [row["dollars"] for row in rows if row.get("dollars") is not None]
    total_dollars = sum(priced) if len(priced) == count else None
    return {
        "tasks": count,
        "success_rate": scored / count,
        "mean_steps": sum(row["steps"] for row in rows) / count,
        "mean_planner_calls": sum(row["planner_calls"] for row in rows) / count,
        "mean_request_bytes_per_step": sum(row["request_bytes"] for row in rows) / max(1, sum(row["steps"] for row in rows)),
        "mean_wall_s": sum(row["wall_ms"] for row in rows) / count / 1000,
        "dollars": total_dollars,
        "dollars_per_task": None if total_dollars is None else total_dollars / count,
        "successes_per_dollar": None if not total_dollars else scored / total_dollars,
    }


def run_one(env, arguments, domain: str, task_id: str, path: Path, results: Path) -> dict:
    example = json.loads(path.read_text(encoding="utf-8"))
    env.reset(task_config=example)
    time.sleep(arguments.settle_seconds)
    report_path = results / f"{domain}-{task_id}.json"
    command = [
        arguments.compuse, "run",
        "--backend", "desktop-env",
        "--server", f"http://{env.vm_ip}:{env.server_port}",
        "--app", "desktop:ubuntu",
        "--benchmark-vm",
        "--max-steps", str(arguments.max_steps),
        "--provider", arguments.provider,
        "--json", str(report_path),
    ]
    if arguments.model:
        command += ["--model", arguments.model]
    if arguments.base_url:
        command += ["--base-url", arguments.base_url]
    command.append(example["instruction"])
    started = time.monotonic()
    completed = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=arguments.task_timeout)
    run = json.loads(report_path.read_text(encoding="utf-8")) if report_path.exists() else {"outcome": "failed", "failure": f"exit {completed.returncode}"}
    row = measure(run)
    env.step("FAIL" if row["refusal"] == GAVE_UP else "DONE")
    row.update({
        "domain": domain,
        "id": task_id,
        "score": float(env.evaluate()),
        "driver_wall_s": time.monotonic() - started,
        "dollars": dollars(row["tokens"], arguments.price_input, arguments.price_output, arguments.price_cache_read),
    })
    return row


def parse(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run compuse on OSWorld tasks; OSWorld sets up and scores each task.")
    parser.add_argument("--osworld", type=Path, required=True)
    parser.add_argument("--compuse", default="compuse")
    parser.add_argument("--meta", default="evaluation_examples/test_all.json")
    parser.add_argument("--domain", default="all")
    parser.add_argument("--task", action="append", default=[])
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--max-steps", type=int, default=50)
    parser.add_argument("--provider", default="anthropic")
    parser.add_argument("--model")
    parser.add_argument("--base-url")
    parser.add_argument("--price-input", type=float, help="USD per million input tokens, from your provider's price list")
    parser.add_argument("--price-output", type=float, help="USD per million output tokens")
    parser.add_argument("--price-cache-read", type=float, help="USD per million cached input tokens")
    parser.add_argument("--provider-name", default="docker")
    parser.add_argument("--path-to-vm")
    parser.add_argument("--headless", action="store_true")
    parser.add_argument("--settle-seconds", type=int, default=60)
    parser.add_argument("--task-timeout", type=int, default=3600)
    parser.add_argument("--results", type=Path, default=Path("osworld-results"))
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    arguments = parse(argv)
    sys.path.insert(0, str(arguments.osworld.resolve()))
    from desktop_env.desktop_env import DesktopEnv

    arguments.results.mkdir(parents=True, exist_ok=True)
    env = DesktopEnv(
        provider_name=arguments.provider_name,
        path_to_vm=arguments.path_to_vm,
        action_space="pyautogui",
        headless=arguments.headless,
        os_type="Ubuntu",
        require_a11y_tree=True,
    )
    rows = []
    lines = arguments.results / "tasks.jsonl"
    try:
        for domain, task_id, path in tasks(arguments.osworld, arguments.meta, arguments.domain, arguments.task, arguments.limit):
            try:
                row = run_one(env, arguments, domain, task_id, path, arguments.results)
            except Exception as error:
                row = measure({"outcome": "failed", "failure": type(error).__name__})
                row.update({"domain": domain, "id": task_id, "score": 0.0, "dollars": None, "driver_error": str(error)[:500]})
            rows.append(row)
            with lines.open("a", encoding="utf-8") as handle:
                handle.write(json.dumps(row) + "\n")
            print(f"{domain}/{task_id}: score {row['score']:.2f}, {row['steps']} steps, {row['outcome']}", flush=True)
    finally:
        env.close()
    summary = summarize(rows)
    (arguments.results / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
