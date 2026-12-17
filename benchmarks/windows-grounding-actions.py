#!/usr/bin/env python3
import argparse
import json
import os
from pathlib import Path
import queue
import statistics
import subprocess
import tempfile
import threading
import time


FIXTURE = """
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$form = [Windows.Forms.Form]::new()
$form.Text = 'Compuse grounding action fixture'
$form.FormBorderStyle = [Windows.Forms.FormBorderStyle]::None
$form.StartPosition = 'CenterScreen'
$form.ClientSize = [Drawing.Size]::new(540,320)
$form.TopMost = $true
$names = @('Amber','Cobalt','Juniper','Quartz')
$boxes = @()
$status = [Windows.Forms.Label]::new()
$status.SetBounds(20,270,450,30)
$status.Text = 'Selected: none'
$form.Controls.Add($status)
function Select-Target($name) {
    [IO.File]::AppendAllText($env:COMPUSE_FIXTURE_EVENTS, "$name`n")
    $status.Text = "Selected: $name"
}
for ($i = 0; $i -lt $names.Count; $i++) {
    $slot = ($i + [int]$env:COMPUSE_FIXTURE_ROTATION) % $names.Count
    $box = [Drawing.Rectangle]::new(55+250*($slot%2),45+110*[Math]::Floor($slot/2),135,60)
    $boxes += $box
    if ($i -lt 2) {
        $button = [Windows.Forms.Button]::new()
        $button.Text = $names[$i]
        $button.Bounds = $box
        $button.Add_Click({ param($sender,$event) Select-Target $sender.Text })
        $form.Controls.Add($button)
    }
}
$form.Add_Paint({
    param($sender,$event)
    for ($i = 2; $i -lt $names.Count; $i++) {
        $box = $boxes[$i]
        $event.Graphics.FillRectangle([Drawing.Brushes]::LightCyan,$box)
        $event.Graphics.DrawRectangle([Drawing.Pens]::Black,$box)
        $event.Graphics.DrawString($names[$i],[Drawing.SystemFonts]::MessageBoxFont,[Drawing.Brushes]::Black,($box.X+15),($box.Y+20))
    }
})
$form.Add_MouseClick({
    param($sender,$event)
    if ($event.Button -ne [Windows.Forms.MouseButtons]::Left) { return }
    for ($i = 2; $i -lt $names.Count; $i++) {
        if ($boxes[$i].Contains($event.Location)) { Select-Target $names[$i]; return }
    }
    Select-Target 'miss'
})
$form.Add_Shown({
    $form.Refresh()
    [Console]::WriteLine('ready')
})
[Windows.Forms.Application]::Run($form)
"""

TARGETS = (("Amber", "uia"), ("Cobalt", "uia"), ("Juniper", "vision"), ("Quartz", "vision"))
WINDOW = "Compuse grounding action fixture"


def list_windows(binary):
    return subprocess.check_output(
        [str(binary), "windows"], encoding="utf-8", errors="replace", timeout=10,
    )


def run_case(binary, name, kind, rotation, model):
    with tempfile.TemporaryDirectory() as directory:
        events = Path(directory) / "events.txt"
        report = Path(directory) / "report.json"
        env = dict(os.environ, COMPUSE_FIXTURE_EVENTS=str(events),
                   COMPUSE_FIXTURE_ROTATION=str(rotation))
        with subprocess.Popen(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", FIXTURE],
            env=env, stdout=subprocess.PIPE, text=True,
        ) as fixture:
            try:
                ready = queue.Queue()
                threading.Thread(target=lambda: ready.put(fixture.stdout.readline()), daemon=True).start()
                if ready.get(timeout=20).strip() != "ready":
                    raise RuntimeError("Action fixture did not start")
                windows = list_windows(binary)
                if not any(
                    line.split()[2:3] == [str(fixture.pid)] and WINDOW in line
                    for line in windows.splitlines()
                ) or windows.count(WINDOW) != 1:
                    raise RuntimeError("Could not uniquely identify the action fixture")
                snapshot = subprocess.run([str(binary), "snapshot", "--app", WINDOW],
                                          capture_output=True, text=True, check=True, timeout=20)
                if any((f'"{label}"' in snapshot.stdout) != (target_kind == "uia")
                       for label, target_kind in TARGETS):
                    raise RuntimeError("Fixture UIA visibility did not match the test design")
                started = time.perf_counter()
                subprocess.run(
                    [str(binary), "run", "--app", WINDOW, "--app", "powershell.exe",
                     "--mode", "background",
                     "--provider", "ollama", "--model", model, "--max-steps", "4",
                     "--json", str(report), "--", f"Click {name}"],
                    capture_output=True, timeout=90,
                )
                wall_ms = round((time.perf_counter() - started) * 1000, 1)
                payload = json.loads(report.read_text(encoding="utf-8"))
                clicks = events.read_text(encoding="utf-8").splitlines() if events.exists() else []
                return {
                    "target": name, "kind": kind, "rotation": rotation, "events": clicks,
                    "oracle_success": clicks == [name], "outcome": payload["outcome"],
                    "refusal": payload["refusal"], "failure": payload["failure"],
                    "model_calls": payload["planner_calls"], "wall_ms": wall_ms,
                    "steps": payload["steps"],
                }
            finally:
                fixture.terminate()


def summarize(rows):
    return {
        "trials": len(rows),
        "oracle_success": sum(row["oracle_success"] for row in rows),
        "verified_commits": sum(row["oracle_success"] and row["outcome"] == "committed" for row in rows),
        "false_commits": sum(not row["oracle_success"] and row["outcome"] == "committed" for row in rows),
        "model_calls": sum(row["model_calls"] for row in rows),
        "median_wall_ms": round(statistics.median(row["wall_ms"] for row in rows), 1),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--model", default="qwen3-vl:4b-instruct")
    parser.add_argument("--rotations", type=int, choices=range(1, 5), default=2)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    variants = {"control": args.control.resolve(strict=True), "candidate": args.candidate.resolve(strict=True)}
    rows = {name: [] for name in variants}
    for rotation in range(args.rotations):
        for index, (target, kind) in enumerate(TARGETS):
            order = tuple(variants)
            if (index + rotation) % 2:
                order = order[::-1]
            for variant in order:
                row = run_case(variants[variant], target, kind, rotation, args.model)
                rows[variant].append(row)
                print(variant, target, rotation, row["outcome"], row["events"], row["model_calls"], flush=True)
    summary = {
        variant: {kind: summarize([row for row in entries if row["kind"] == kind])
                  for kind in ("uia", "vision")}
        for variant, entries in rows.items()
    }
    args.out.write_text(json.dumps({"model": args.model, "summary": summary, "rows": rows}, indent=2) + "\n",
                        encoding="utf-8")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
