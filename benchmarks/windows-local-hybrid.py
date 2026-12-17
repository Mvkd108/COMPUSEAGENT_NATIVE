#!/usr/bin/env python3
import argparse
import json
import queue
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

from PIL import ImageGrab

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from screenspot_eval import call_vision_model, parse_explicit_point, point_in_bbox


FIXTURE = """
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing,UIAutomationClient,UIAutomationTypes
$form = [Windows.Forms.Form]::new()
$form.Text = 'Compuse grounding fixture'
$form.FormBorderStyle = [Windows.Forms.FormBorderStyle]::None
$form.ClientSize = [Drawing.Size]::new(600,400)
$form.StartPosition = 'CenterScreen'
$form.TopMost = $true
$targets = @()
for ($i = 0; $i -lt 12; $i++) {
    $button = [Windows.Forms.Button]::new()
    $button.Text = @('Apply','Preview','Sort','Group','Refresh','Details','Archive','Filter','Export','Import','Rename','Duplicate')[$i]
    $button.Size = [Drawing.Size]::new(135,56)
    $button.Location = [Drawing.Point]::new(13+149*($i%4),35+120*[Math]::Floor($i/4))
    if ($i % 2 -eq 0) {
        $form.Controls.Add($button)
    }
    $targets += $button
}
$form.Add_Paint({
    param($sender,$e)
    $font = [Drawing.SystemFonts]::MessageBoxFont
    for ($i = 1; $i -lt $targets.Count; $i += 2) {
        $button = $targets[$i]
        $e.Graphics.FillRectangle([Drawing.Brushes]::White,$button.Bounds)
        $e.Graphics.DrawRectangle([Drawing.Pens]::Black,$button.Bounds)
        $e.Graphics.DrawString($button.Text,$font,[Drawing.Brushes]::Black,($button.Left+12),($button.Top+20))
    }
})
$form.Add_Shown({
    $form.Refresh()
    $origin = $form.PointToScreen([Drawing.Point]::Empty)
    $boxes = @(foreach ($button in $targets) {
        @{label=$button.Text;box=@($button.Left,$button.Top,$button.Right,$button.Bottom)}
    })
    $setup = @{hwnd=$form.Handle.ToInt64();rect=@($origin.X,$origin.Y,($origin.X+$form.ClientSize.Width),($origin.Y+$form.ClientSize.Height));targets=$boxes}
    [Console]::WriteLine(($setup | ConvertTo-Json -Compress -Depth 5))
})
[Windows.Forms.Application]::Run($form)
"""

OBSERVE = """
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$clock = [Diagnostics.Stopwatch]::StartNew()
$root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]::new(HANDLE))
$condition = [System.Windows.Automation.Condition]::TrueCondition
$items = @(foreach ($el in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)) {
    $current = $el.Current
    if ($current.Name -and -not $current.IsPassword -and -not $current.IsOffscreen -and $current.IsEnabled -and -not $current.BoundingRectangle.IsEmpty) {
        $r = $current.BoundingRectangle
        @{label=$current.Name;box=@($r.Left,$r.Top,$r.Right,$r.Bottom)}
    }
})
@{items=$items;observe_ms=$clock.Elapsed.TotalMilliseconds} | ConvertTo-Json -Compress -Depth 5
"""


def unique_center(items, label, rect):
    matches = [item["box"] for item in items if item["label"].casefold() == label.casefold()]
    if len(matches) != 1:
        return None
    x1, y1, x2, y2 = matches[0]
    left, top, right, bottom = rect
    if not (left <= x1 < x2 <= right and top <= y1 < y2 <= bottom):
        return None
    return ((x1 + x2 - 2 * left) / (2 * (right - left)),
            (y1 + y2 - 2 * top) / (2 * (bottom - top)))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    powershell = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command"]
    model = "qwen3-vl:4b-instruct"
    with subprocess.Popen(powershell + [FIXTURE], stdout=subprocess.PIPE, text=True) as fixture:
        try:
            output = queue.Queue()
            threading.Thread(target=lambda: output.put(fixture.stdout.readline()), daemon=True).start()
            setup = json.loads(output.get(timeout=20))
            rect = setup["rect"]
            observation = json.loads(subprocess.check_output(
                powershell + [OBSERVE.replace("HANDLE", str(setup["hwnd"]))], text=True, timeout=20,
            ))
            start = time.perf_counter()
            image = ImageGrab.grab(window=setup["hwnd"]).convert("RGB")
            capture_ms = (time.perf_counter() - start) * 1000
        finally:
            fixture.terminate()
    width, height = image.size
    if (width, height) != (rect[2] - rect[0], rect[3] - rect[1]):
        raise ValueError("Captured fixture size does not match its UIA coordinate space")
    expected = sum(target["label"] in {item["label"] for item in observation["items"]} for target in setup["targets"])
    if expected != len(setup["targets"]) // 2:
        raise ValueError(f"Expected six discoverable controls; got {expected}")

    def predict(label, seed):
        reply, _, _ = call_vision_model(
            "ollama", "http://127.0.0.1:11434/v1", model, image,
            f"Locate the center of this UI element in this screenshot: {label}",
            "", seed=seed, system_prompt=(
                'Locate the requested UI element. Use relative coordinates from 0 to 1000 '
                'on each axis (not pixels), measured from the top-left. '
                'Return only JSON in the format {"point_2d": [x, y]}.'
            ),
        )
        return parse_explicit_point(reply, "relative-1000", image.size, "point-2d")

    rows = []
    for seed in (42, 17, 73):
        for index, target in enumerate(setup["targets"]):
            label = target["label"]
            x1, y1, x2, y2 = target["box"]
            bbox = (x1 / width, y1 / height, x2 / width, y2 / height)
            uia = unique_center(observation["items"], label, rect)
            results = {}
            for mode in (("vision", "hybrid") if index % 2 == 0 else ("hybrid", "vision")):
                start = time.perf_counter()
                point = uia if mode == "hybrid" and uia is not None else predict(label, seed)
                results[f"{mode}_ms"] = round((time.perf_counter() - start) * 1000, 1)
                results[f"{mode}_hit"] = point_in_bbox(point, bbox)
            rows.append({
                "target": label, "seed": seed, "uia_hit": point_in_bbox(uia, bbox),
                "hybrid_model_call": uia is None, **results,
            })
    result = {
        "model": model, "rows": rows, "capture_ms": round(capture_ms, 1),
        "uia_observe_ms": round(observation["observe_ms"], 1),
        "vision_median_ms_excluding_observation": round(statistics.median(r["vision_ms"] for r in rows), 1),
        "hybrid_median_ms_excluding_observation": round(statistics.median(r["hybrid_ms"] for r in rows), 1),
        **{key: sum(row[key] for row in rows) for key in ("uia_hit", "vision_hit", "hybrid_hit", "hybrid_model_call")},
    }
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print({key: value for key, value in result.items() if key != "rows"})


if __name__ == "__main__":
    main()
