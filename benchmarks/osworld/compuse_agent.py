#!/usr/bin/env python3
import base64
import hashlib
import io
import json
import os
import re
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
from typing import Any

from PIL import Image

DEFAULT_BASE_URL = "https://api.fireworks.ai/inference/v1"
DEFAULT_MODEL = "accounts/fireworks/models/qwen4-max"
MAX_ATSPI_ELEMENTS = 80
INTERACTIVE_ATSPI_ROLES = {
    "push-button",
    "toggle-button",
    "menu-item",
    "check-menu-item",
    "radio-menu-item",
    "page-tab",
    "text",
    "entry",
    "check-box",
    "radio-button",
    "combo-box",
    "list-item",
    "table-cell",
    "link",
    "slider",
    "spin-button",
}

OSWORLD_SYSTEM_PROMPT = (
    "You are CompuseAgent operating an Ubuntu Linux desktop inside OSWorld. "
    "You receive the current desktop screenshot and a pruned list of interactive AT-SPI2 elements. "
    "Coordinates use a 0..1000 normalized scale where (0, 0) is top-left and (1000, 1000) is bottom-right. "
    "Respond with ONLY a single compact JSON object matching one of:\n"
    '{"action": "click", "x": <0..1000>, "y": <0..1000>}\n'
    '{"action": "double_click", "x": <0..1000>, "y": <0..1000>}\n'
    '{"action": "right_click", "x": <0..1000>, "y": <0..1000>}\n'
    '{"action": "type", "text": "...", "enter": <bool>}\n'
    '{"action": "hotkey", "keys": ["ctrl", "s"]}\n'
    '{"action": "scroll", "x": <0..1000>, "y": <0..1000>, "clicks": <int>}\n'
    '{"action": "drag", "x1": <0..1000>, "y1": <0..1000>, "x2": <0..1000>, "y2": <0..1000>}\n'
    '{"action": "wait"}\n'
    '{"action": "done"}\n'
    '{"action": "fail"}'
)


def prune_atspi_tree(xml_text: str, screen_w: int, screen_h: int) -> list[str]:
    if not xml_text or screen_w <= 0 or screen_h <= 0:
        return []
    try:
        root = ET.fromstring(xml_text)
    except ET.ParseError:
        return []
    lines: list[str] = []
    for node in root.iter():
        if len(lines) >= MAX_ATSPI_ELEMENTS:
            break
        role = node.tag.split("}")[-1].lower().replace("_", "-")
        if role == "password-text":
            continue
        attrs = {k.split("}")[-1].lower(): v for k, v in node.attrib.items()}
        if attrs.get("showing", "true").lower() == "false":
            continue
        if attrs.get("visible", "true").lower() == "false":
            continue
        name = (attrs.get("name") or "").strip()
        if role not in INTERACTIVE_ATSPI_ROLES and not name:
            continue
        pos = attrs.get("screencoord") or ""
        size = attrs.get("size") or ""
        pos_nums = [int(n) for n in re.findall(r"-?\d+", pos)]
        size_nums = [int(n) for n in re.findall(r"-?\d+", size)]
        if len(pos_nums) >= 2 and len(size_nums) >= 2:
            x, y, w, h = pos_nums[0], pos_nums[1], size_nums[0], size_nums[1]
            if w <= 0 or h <= 0:
                continue
            cx = max(0, min(1000, int(round((x + w / 2.0) * 1000.0 / screen_w))))
            cy = max(0, min(1000, int(round((y + h / 2.0) * 1000.0 / screen_h))))
            short_name = name[:60].replace("\n", " ")
            lines.append(f'- {role} "{short_name}" center=({cx},{cy})')
    return lines


def scale_norm(val: Any, dim: int) -> int:
    raw = float(val)
    if 0.0 <= raw <= 1.0 and raw % 1.0 != 0.0:
        px = raw * dim
    else:
        px = (raw / 1000.0) * dim
    return max(0, min(dim - 1, int(round(px))))


def action_json_to_pyautogui(plan: dict[str, Any], width: int, height: int) -> list[str]:
    kind = str(plan.get("action", "")).strip().lower()
    if kind == "done":
        return ["DONE"]
    if kind == "fail":
        return ["FAIL"]
    if kind == "wait":
        return ["WAIT"]
    if kind == "click":
        x = scale_norm(plan["x"], width)
        y = scale_norm(plan["y"], height)
        return [f"pyautogui.click({x}, {y})"]
    if kind == "double_click":
        x = scale_norm(plan["x"], width)
        y = scale_norm(plan["y"], height)
        return [f"pyautogui.doubleClick({x}, {y})"]
    if kind == "right_click":
        x = scale_norm(plan["x"], width)
        y = scale_norm(plan["y"], height)
        return [f"pyautogui.rightClick({x}, {y})"]
    if kind == "type":
        text = str(plan.get("text", ""))
        cmds = [f"pyautogui.write({text!r}, interval=0.02)"]
        if plan.get("enter"):
            cmds.append("pyautogui.press('enter')")
        return cmds
    if kind == "hotkey":
        keys = [str(k).strip().lower() for k in plan.get("keys", []) if str(k).strip()]
        if not keys:
            return ["WAIT"]
        if len(keys) == 1:
            return [f"pyautogui.press({keys[0]!r})"]
        args = ", ".join(repr(k) for k in keys)
        return [f"pyautogui.hotkey({args})"]
    if kind == "scroll":
        x = scale_norm(plan.get("x", 500), width)
        y = scale_norm(plan.get("y", 500), height)
        clicks = int(plan.get("clicks", -3))
        return [f"pyautogui.moveTo({x}, {y})", f"pyautogui.scroll({clicks})"]
    if kind == "drag":
        x1 = scale_norm(plan["x1"], width)
        y1 = scale_norm(plan["y1"], height)
        x2 = scale_norm(plan["x2"], width)
        y2 = scale_norm(plan["y2"], height)
        return [
            f"pyautogui.moveTo({x1}, {y1})",
            f"pyautogui.dragTo({x2}, {y2}, duration=0.35, button='left')",
        ]
    return ["WAIT"]


def parse_action_json(reply: str) -> dict[str, Any]:
    cleaned = reply.strip()
    match = re.search(r"\{[^{}]*\}", cleaned, flags=re.DOTALL)
    candidates = [match.group(0)] if match else []
    candidates.append(cleaned)
    for chunk in candidates:
        try:
            obj = json.loads(chunk)
            if isinstance(obj, dict) and "action" in obj:
                return obj
        except ValueError:
            pass
    return {"action": "wait"}


class CompuseOSWorldAgent:
    def __init__(
        self,
        model: str | None = None,
        base_url: str | None = None,
        api_key: str | None = None,
        reasoning_effort: str = "none",
        max_history: int = 8,
    ) -> None:
        self.model = model or os.environ.get("COMPUSE_OSWORLD_MODEL", DEFAULT_MODEL)
        self.base_url = base_url or os.environ.get("COMPUSE_OSWORLD_BASE_URL", DEFAULT_BASE_URL)
        if api_key:
            self.api_key = api_key
        elif "fireworks.ai" in self.base_url.lower():
            self.api_key = os.environ.get("FIREWORKS_API_KEY") or ""
        elif "openai.com" in self.base_url.lower():
            self.api_key = os.environ.get("OPENAI_API_KEY") or ""
        else:
            self.api_key = os.environ.get("COMPUSE_OSWORLD_API_KEY") or ""
        self.reasoning_effort = reasoning_effort
        self.max_history = max_history
        self.action_space = "pyautogui"
        self.history: list[str] = []
        self.last_frame_hash: str = ""
        self.stuck_count: int = 0
        self.last_error: str | None = None

    def reset(self, _logger: Any = None, **_kwargs: Any) -> None:
        self.history.clear()
        self.last_frame_hash = ""
        self.stuck_count = 0
        self.last_error = None

    def predict(self, instruction: str, obs: dict[str, Any]) -> tuple[str, list[str]]:
        raw_png = obs.get("screenshot")
        if not isinstance(raw_png, (bytes, bytearray)):
            return ("missing screenshot", ["WAIT"])
        img = Image.open(io.BytesIO(raw_png)).convert("RGB")
        width, height = img.size

        frame_hash = hashlib.sha256(raw_png).hexdigest()[:16]
        if frame_hash == self.last_frame_hash:
            self.stuck_count += 1
        else:
            self.stuck_count = 0
        self.last_frame_hash = frame_hash

        a11y_lines = prune_atspi_tree(str(obs.get("accessibility_tree") or ""), width, height)
        prompt_parts = [f"Goal: {instruction}"]
        if self.history:
            recent = self.history[-self.max_history :]
            prompt_parts.append("Recent actions:\n" + "\n".join(recent))
        if self.stuck_count >= 1:
            prompt_parts.append(
                "WARNING: The screen did not change after your previous action. "
                "Do not repeat the same click; try a different target, double_click, or hotkey."
            )
        if a11y_lines:
            prompt_parts.append("Interactive AT-SPI2 elements:\n" + "\n".join(a11y_lines))
        user_text = "\n\n".join(prompt_parts)

        data_url = "data:image/png;base64," + base64.b64encode(raw_png).decode("ascii")
        reply = self._call_model(user_text, data_url)
        plan = parse_action_json(reply)
        actions = action_json_to_pyautogui(plan, width, height)
        self.history.append(f"step {len(self.history) + 1}: {json.dumps(plan)} -> {actions}")
        return (reply, actions)

    def _call_model(self, user_text: str, image_data_url: str) -> str:
        endpoint = f"{self.base_url.rstrip('/')}/chat/completions"
        body: dict[str, Any] = {
            "model": self.model,
            "temperature": 0.0,
            "max_tokens": 512,
            "messages": [
                {"role": "system", "content": OSWORLD_SYSTEM_PROMPT},
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": user_text},
                        {"type": "image_url", "image_url": {"url": image_data_url}},
                    ],
                },
            ],
        }
        if self.reasoning_effort:
            body["reasoning_effort"] = self.reasoning_effort
        req = urllib.request.Request(
            endpoint,
            data=json.dumps(body).encode("utf-8"),
            headers={
                "Content-Type": "application/json",
                "Authorization": f"Bearer {self.api_key}",
            },
            method="POST",
        )
        self.last_error = None
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            return str(data["choices"][0]["message"]["content"])
        except urllib.error.HTTPError as exc:
            self.last_error = f"http_{exc.code}"
            return '{"action": "wait"}'
        except (urllib.error.URLError, TimeoutError, KeyError) as exc:
            self.last_error = type(exc).__name__
            return '{"action": "wait"}'
