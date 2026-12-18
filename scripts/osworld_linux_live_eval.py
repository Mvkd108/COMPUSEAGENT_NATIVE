#!/usr/bin/env python3
import argparse
import ast
import http.server
import json
import os
import re
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO_ROOT / "benchmarks" / "osworld"))
import compuse_agent as osworld

TASKS = [
    {
        "id": "form_submit",
        "instruction": "Type 'Release v1.0' into the Title box, type 'Linux native' into Notes, and click Submit.",
        "html": """<!doctype html><html><body style="font-family:sans-serif;padding:40px;font-size:20px">
        <h1>Project Ticket</h1>
        <label>Title: <input id="title" style="font-size:20px;width:300px"></label><br><br>
        <label>Notes: <input id="notes" style="font-size:20px;width:300px"></label><br><br>
        <button id="submit" style="font-size:22px;padding:10px 24px" onclick="send()">Submit</button>
        <div id="status"></div>
        <script>
        function send(){
          fetch('/verify',{method:'POST',body:JSON.stringify({id:'form_submit',title:document.getElementById('title').value,notes:document.getElementById('notes').value})});
          document.getElementById('status').innerText='SUBMITTED';
        }
        </script></body></html>""",
        "check": lambda d: d.get("title", "").strip() == "Release v1.0" and d.get("notes", "").strip() == "Linux native",
    },
    {
        "id": "settings_toggle",
        "instruction": "Check both 'Enable Dark Mode' and 'Desktop Alerts', then click 'Save Settings'.",
        "html": """<!doctype html><html><body style="font-family:sans-serif;padding:40px;font-size:22px">
        <h1>System Preferences</h1>
        <label><input type="checkbox" id="dark" style="width:24px;height:24px"> Enable Dark Mode</label><br><br>
        <label><input type="checkbox" id="alerts" style="width:24px;height:24px"> Desktop Alerts</label><br><br>
        <button style="font-size:22px;padding:10px 24px" onclick="save()">Save Settings</button>
        <div id="status"></div>
        <script>
        function save(){
          fetch('/verify',{method:'POST',body:JSON.stringify({id:'settings_toggle',dark:document.getElementById('dark').checked,alerts:document.getElementById('alerts').checked})});
          document.getElementById('status').innerText='SAVED';
        }
        </script></body></html>""",
        "check": lambda d: d.get("dark") is True and d.get("alerts") is True,
    },
    {
        "id": "wizard_multistep",
        "instruction": "Click 'Continue' to go to step 2, enter 'compuse-linux' in the Workspace Name field, and click 'Finish'.",
        "html": """<!doctype html><html><body style="font-family:sans-serif;padding:40px;font-size:22px">
        <div id="step1"><h1>Setup Wizard - Step 1</h1><p>Click Continue to configure your workspace.</p>
        <button style="font-size:22px;padding:10px 24px" onclick="next()">Continue</button></div>
        <div id="step2" style="display:none"><h1>Setup Wizard - Step 2</h1>
        <label>Workspace Name: <input id="ws" style="font-size:20px;width:300px"></label><br><br>
        <button style="font-size:22px;padding:10px 24px" onclick="finish()">Finish</button></div>
        <div id="status"></div>
        <script>
        function next(){document.getElementById('step1').style.display='none';document.getElementById('step2').style.display='block';}
        function finish(){
          fetch('/verify',{method:'POST',body:JSON.stringify({id:'wizard_multistep',ws:document.getElementById('ws').value})});
          document.getElementById('status').innerText='FINISHED';
        }
        </script></body></html>""",
        "check": lambda d: d.get("ws", "").strip() == "compuse-linux",
    },
    {
        "id": "counter_target",
        "instruction": "Click the '+1' button three times so Count reaches 3, then click 'Confirm Count'.",
        "html": """<!doctype html><html><body style="font-family:sans-serif;padding:40px;font-size:24px">
        <h1>Counter</h1>
        <p>Count: <span id="cnt">0</span></p>
        <button style="font-size:24px;padding:12px 28px" onclick="inc()">+1</button>
        <button style="font-size:24px;padding:12px 28px;margin-left:20px" onclick="done()">Confirm Count</button>
        <div id="status"></div>
        <script>
        let c=0;
        function inc(){c++;document.getElementById('cnt').innerText=String(c);}
        function done(){
          fetch('/verify',{method:'POST',body:JSON.stringify({id:'counter_target',count:c})});
          document.getElementById('status').innerText='CONFIRMED '+c;
        }
        </script></body></html>""",
        "check": lambda d: d.get("count") == 3,
    },
    {
        "id": "search_open",
        "instruction": "Select 'quarterly-report.pdf' from the file list and click 'Open File'.",
        "html": """<!doctype html><html><body style="font-family:sans-serif;padding:40px;font-size:22px">
        <h1>File Manager</h1>
        <select id="files" size="4" style="font-size:22px;width:360px">
          <option value="notes.txt">notes.txt</option>
          <option value="quarterly-report.pdf">quarterly-report.pdf</option>
          <option value="budget.csv">budget.csv</option>
          <option value="readme.md">readme.md</option>
        </select><br><br>
        <button style="font-size:22px;padding:10px 24px" onclick="openFile()">Open File</button>
        <div id="status"></div>
        <script>
        function openFile(){
          const v=document.getElementById('files').value;
          fetch('/verify',{method:'POST',body:JSON.stringify({id:'search_open',file:v})});
          document.getElementById('status').innerText='OPENED '+v;
        }
        </script></body></html>""",
        "check": lambda d: d.get("file") == "quarterly-report.pdf",
    },
]


def start_isolated_xvfb() -> tuple[subprocess.Popen[bytes], str]:
    xvfb = shutil.which("Xvfb")
    if not xvfb:
        raise RuntimeError("Xvfb is required so live evaluation stays isolated from the host desktop")
    for display_num in range(90, 140):
        lock = Path(f"/tmp/.X{display_num}-lock")
        if lock.exists():
            continue
        display = f":{display_num}"
        proc = subprocess.Popen(
            [xvfb, display, "-screen", "0", "1280x800x24", "-nolisten", "tcp"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        time.sleep(0.5)
        if proc.poll() is None:
            return proc, display
    raise RuntimeError("could not allocate an isolated Xvfb display")


def run_xdotool(cmd_str: str, env: dict[str, str]) -> None:
    if cmd_str in ("DONE", "FAIL", "WAIT"):
        return
    m = re.match(r"pyautogui\.click\((\d+),\s*(\d+)\)", cmd_str)
    if m:
        subprocess.run(["xdotool", "mousemove", m.group(1), m.group(2), "click", "1"], env=env, check=False)
        return
    m = re.match(r"pyautogui\.doubleClick\((\d+),\s*(\d+)\)", cmd_str)
    if m:
        subprocess.run(["xdotool", "mousemove", m.group(1), m.group(2), "click", "--repeat", "2", "1"], env=env, check=False)
        return
    m = re.match(r"pyautogui\.rightClick\((\d+),\s*(\d+)\)", cmd_str)
    if m:
        subprocess.run(["xdotool", "mousemove", m.group(1), m.group(2), "click", "3"], env=env, check=False)
        return
    m = re.match(r"pyautogui\.moveTo\((\d+),\s*(\d+)\)", cmd_str)
    if m:
        subprocess.run(["xdotool", "mousemove", m.group(1), m.group(2)], env=env, check=False)
        return
    m = re.match(r"pyautogui\.dragTo\((\d+),\s*(\d+)", cmd_str)
    if m:
        subprocess.run(["xdotool", "mousedown", "1", "mousemove", m.group(1), m.group(2), "mouseup", "1"], env=env, check=False)
        return
    m = re.match(r"pyautogui\.scroll\((-?\d+)\)", cmd_str)
    if m:
        amount = int(m.group(1))
        button = "4" if amount > 0 else "5"
        clicks = max(1, min(10, abs(amount)))
        subprocess.run(["xdotool", "click", "--repeat", str(clicks), button], env=env, check=False)
        return
    m = re.match(r"pyautogui\.write\((.+),\s*interval=", cmd_str)
    if m:
        try:
            text = ast.literal_eval(m.group(1))
        except (ValueError, SyntaxError):
            return
        if isinstance(text, str):
            subprocess.run(["xdotool", "type", "--delay", "15", "--clearmodifiers", "--", text], env=env, check=False)
        return
    m = re.match(r"pyautogui\.press\('([^']+)'\)", cmd_str)
    if m:
        key_map = {"enter": "Return", "backspace": "BackSpace", "tab": "Tab", "esc": "Escape"}
        subprocess.run(["xdotool", "key", "--clearmodifiers", key_map.get(m.group(1), m.group(1))], env=env, check=False)
        return
    m = re.match(r"pyautogui\.hotkey\((.+)\)", cmd_str)
    if m:
        keys = [k.strip().strip("'\"") for k in m.group(1).split(",")]
        key_map = {"ctrl": "ctrl", "shift": "shift", "alt": "alt", "enter": "Return"}
        combo = "+".join(key_map.get(k, k) for k in keys)
        subprocess.run(["xdotool", "key", "--clearmodifiers", combo], env=env, check=False)


def capture_root_png(env: dict[str, str]) -> bytes:
    proc = subprocess.run(["import", "-window", "root", "png:-"], env=env, stdout=subprocess.PIPE, check=True)
    return proc.stdout


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", default=None)
    parser.add_argument("--max_steps", type=int, default=10)
    args = parser.parse_args()

    agent = osworld.CompuseOSWorldAgent(model=args.model)

    xvfb_proc, isolated_display = start_isolated_xvfb()
    iso_env = dict(os.environ)
    iso_env["DISPLAY"] = isolated_display
    iso_env.pop("WAYLAND_DISPLAY", None)
    iso_env["XDG_SESSION_TYPE"] = "x11"

    state: dict[str, dict] = {}
    pages = {t["id"]: t["html"] for t in TASKS}

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format: str, *a: object) -> None:
            return

        def do_GET(self) -> None:
            tid = self.path.lstrip("/")
            if tid in pages:
                body = pages[tid].encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.end_headers()
                self.wfile.write(body)
            else:
                self.send_response(404)
                self.end_headers()

        def do_POST(self) -> None:
            length = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(length)
            try:
                data = json.loads(raw.decode("utf-8"))
                state[data["id"]] = data
            except Exception:
                pass
            self.send_response(200)
            self.end_headers()

    httpd = socketserver.TCPServer(("127.0.0.1", 0), Handler)
    port = httpd.server_address[1]
    threading.Thread(target=httpd.serve_forever, daemon=True).start()

    passed = 0
    results = []
    try:
        for task in TASKS:
            tid = task["id"]
            state.pop(tid, None)
            agent.reset()
            with tempfile.TemporaryDirectory() as profile_dir:
                chrome = subprocess.Popen(
                    [
                        "google-chrome",
                        f"--user-data-dir={profile_dir}",
                        "--disable-gpu",
                        "--ozone-platform=x11",
                        "--no-first-run",
                        "--no-default-browser-check",
                        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                        "--window-position=0,0",
                        "--window-size=1280,800",
                        f"http://127.0.0.1:{port}/{tid}",
                    ],
                    env=iso_env,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                time.sleep(2.5)
                if chrome.poll() is not None:
                    raise SystemExit(f"Chrome exited prematurely with code {chrome.returncode} during {tid}")
                t0 = time.monotonic()
                steps_taken = 0
                try:
                    for step in range(1, args.max_steps + 1):
                        steps_taken = step
                        png = capture_root_png(iso_env)
                        reply, actions = agent.predict(task["instruction"], {"screenshot": png, "accessibility_tree": ""})
                        if agent.last_error:
                            raise SystemExit(f"Model API failure during {tid}: {agent.last_error}")
                        if actions == ["DONE"] or actions == ["FAIL"]:
                            break
                        for cmd in actions:
                            run_xdotool(cmd, iso_env)
                            time.sleep(0.15)
                        time.sleep(0.4)
                finally:
                    chrome.terminate()
                    try:
                        chrome.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        chrome.kill()
                elapsed = round(time.monotonic() - t0, 2)
                ok = tid in state and bool(task["check"](state[tid]))
                if ok:
                    passed += 1
                results.append({"id": tid, "passed": ok, "steps": steps_taken, "elapsed_s": elapsed})
                print(f"[OSWorld-Linux] {tid:18s} passed={ok} steps={steps_taken} elapsed={elapsed}s")
    finally:
        httpd.shutdown()
        xvfb_proc.terminate()
        try:
            xvfb_proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            xvfb_proc.kill()

    print(f"OSWorld Linux Live Score: {passed}/{len(TASKS)} ({100.0 * passed / len(TASKS):.1f}%)")


if __name__ == "__main__":
    main()
