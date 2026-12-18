#!/usr/bin/env python3
import base64
import hashlib
import io
import json
import os
import re
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from typing import Any

from PIL import Image, ImageDraw

DEFAULT_BASE_URL = "https://api.fireworks.ai/inference/v1"
DEFAULT_MODEL = "accounts/fireworks/models/qwen4-max"
MAX_A11Y_ELEMENTS = 120
INTERACTIVE_ROLES = {
    "button",
    "togglebutton",
    "toggleswitch",
    "dropdownbutton",
    "hyperlinkbutton",
    "menuitem",
    "tabitem",
    "edit",
    "textbox",
    "richeditbox",
    "numberbox",
    "checkbox",
    "radiobutton",
    "combobox",
    "listitem",
    "treeitem",
    "hyperlink",
    "slider",
    "document",
    "splitbutton",
    "spinbutton",
    "dataitem",
    "toolbar",
    "menu",
}

WAA_SYSTEM_PROMPT = (
    "You are CompuseAgent operating a Windows 11 desktop inside WindowsAgentArena. "
    "You receive the current desktop screenshot and a pruned list of visible Windows UIA elements with exact 0..1000 centers. "
    "Coordinates use a 0..1000 normalized scale where (0, 0) is top-left and (1000, 1000) is bottom-right.\n"
    "RULES:\n"
    "1. Prefer exact UIA element centers and Windows keyboard shortcuts (Ctrl+S, Ctrl+Shift+S, Ctrl+A, Ctrl+O, Ctrl+H, Ctrl+F, Ctrl+L, Ctrl+, Win+I) over guessing pixels.\n"
    "2. Use click_type to click an input field, optionally clear it (clear: true), type text, and optionally press Enter in a single step.\n"
    "3. For tiny toolbar icons (e.g. Paint colors/shapes, LibreOffice fill color, small dropdown arrows), use zoom_click with approximate (x, y) to zoom 3x and click with pixel precision.\n"
    "4. SAVE BEFORE DONE: Whenever you edit or create a file in LibreOffice Writer/Calc, Notepad, Paint, or VS Code, you MUST save it to disk (Ctrl+S or File -> Save As) and visually verify no unsaved '*' or open Save dialog remains BEFORE returning done.\n"
    "5. In Save As dialogs, click the File name field with clear: true and type the full target path (e.g. C:\\Users\\Docker\\Downloads\\file.png or C:\\Users\\Docker\\Desktop\\file.txt) with enter: true.\n"
    "6. In LibreOffice Calc, click the top-left Name Box to jump to a cell (e.g. B2), enter a formula (e.g. =TEXT(A2,\"0000000\")), then select the full target range in the Name Box (e.g. B2:B20) before pressing Ctrl+D to fill down, and press Ctrl+S before done.\n"
    "7. In Windows Calculator Date Calculation, click the month/year header in the calendar popup to jump years/months quickly; to save an answer to Desktop, press Win+R, type notepad, press Enter, type the exact result, press Ctrl+S, and save to C:\\Users\\Docker\\Desktop\\<filename>.\n"
    "8. In LibreOffice Writer, use Format -> Text -> lowercase for case conversion, Table -> Convert -> Text to Table for comma-separated text, and Ctrl+S before done.\n"
    "9. Before returning done, verify every requirement in the Goal is visibly completed on screen.\n"
    "Respond with ONLY a single compact JSON object containing a 1-sentence \"thought\" and one of:\n"
    "{\"thought\": \"...\", \"action\": \"click\", \"x\": <0..1000>, \"y\": <0..1000>}\n"
    "{\"thought\": \"...\", \"action\": \"zoom_click\", \"x\": <0..1000>, \"y\": <0..1000>}\n"
    "{\"thought\": \"...\", \"action\": \"double_click\", \"x\": <0..1000>, \"y\": <0..1000>}\n"
    "{\"thought\": \"...\", \"action\": \"right_click\", \"x\": <0..1000>, \"y\": <0..1000>}\n"
    "{\"thought\": \"...\", \"action\": \"click_type\", \"x\": <0..1000>, \"y\": <0..1000>, \"text\": \"...\", \"clear\": <bool>, \"enter\": <bool>}\n"
    "{\"thought\": \"...\", \"action\": \"type\", \"text\": \"...\", \"enter\": <bool>}\n"
    "{\"thought\": \"...\", \"action\": \"hotkey\", \"keys\": [\"ctrl\", \"s\"]}\n"
    "{\"thought\": \"...\", \"action\": \"scroll\", \"x\": <0..1000>, \"y\": <0..1000>, \"clicks\": <int>}\n"
    "{\"thought\": \"...\", \"action\": \"drag\", \"x1\": <0..1000>, \"y1\": <0..1000>, \"x2\": <0..1000>, \"y2\": <0..1000>}\n"
    "{\"thought\": \"...\", \"action\": \"wait\"}\n"
    "{\"thought\": \"...\", \"action\": \"done\"}\n"
    "{\"thought\": \"...\", \"action\": \"fail\"}"
)


def compute_dhash(img: Image.Image) -> int:
    gray = img.convert("L").resize((9, 8), Image.Resampling.BILINEAR)
    pixels = list(gray.getdata())
    bits = 0
    for row in range(8):
        offset = row * 9
        for col in range(8):
            if pixels[offset + col] < pixels[offset + col + 1]:
                bits |= 1 << (row * 8 + col)
    return bits


def hamming_distance(a: int, b: int) -> int:
    return (a ^ b).bit_count()


def _extract_rect(attrs: dict[str, str]) -> tuple[int, int, int, int] | None:
    for key in ("boundingrectangle", "screencoord"):
        raw = attrs.get(key) or ""
        nums = [int(n) for n in re.findall(r"-?\d+", raw)]
        if len(nums) >= 4:
            return (nums[0], nums[1], nums[2], nums[3])
    coord_nums = [int(n) for n in re.findall(r"-?\d+", attrs.get("screencoord") or "")]
    size_nums = [int(n) for n in re.findall(r"-?\d+", attrs.get("size") or "")]
    if len(coord_nums) >= 2 and len(size_nums) >= 2:
        return (coord_nums[0], coord_nums[1], size_nums[0], size_nums[1])
    return None


def prune_a11y_tree(xml_text: str, screen_w: int, screen_h: int) -> list[str]:
    if not xml_text or screen_w <= 0 or screen_h <= 0:
        return []
    try:
        root = ET.fromstring(xml_text)
    except ET.ParseError:
        return []
    primary: list[str] = []
    secondary: list[str] = []
    seen: set[tuple[str, str, int, int]] = set()
    for node in root.iter():
        attrs = {k.split("}")[-1].lower(): v for k, v in node.attrib.items()}
        if attrs.get("ispassword", "").lower() == "true":
            continue
        if attrs.get("isoffscreen", "").lower() == "true":
            continue
        if attrs.get("visible", "").lower() == "false":
            continue
        if attrs.get("enabled", "").lower() == "false":
            continue
        role = node.tag.split("}")[-1].lower()
        name = (attrs.get("name") or "").strip()
        is_interactive = role in INTERACTIVE_ROLES
        if not is_interactive and not name:
            continue
        rect = _extract_rect(attrs)
        if rect is None:
            continue
        x, y, w, h = rect
        if w <= 0 or h <= 0:
            continue
        if x + w <= 0 or y + h <= 0 or x >= screen_w or y >= screen_h:
            continue
        cx = max(0, min(1000, int(round((x + w / 2.0) * 1000.0 / screen_w))))
        cy = max(0, min(1000, int(round((y + h / 2.0) * 1000.0 / screen_h))))
        short_name = name[:60].replace("\n", " ")
        dedup_key = (role, short_name, cx // 4, cy // 4)
        if dedup_key in seen:
            continue
        seen.add(dedup_key)
        extra_parts: list[str] = []
        val = (attrs.get("value") or "").strip()
        if val and val != name:
            extra_parts.append(f'val="{val[:40].replace(chr(10), " ")}"')
        for flag in ("selected", "checked", "expanded", "focused"):
            if attrs.get(flag, "").lower() == "true":
                extra_parts.append(flag)
        suffix = (" " + " ".join(extra_parts)) if extra_parts else ""
        line = f'- {role} "{short_name}" center=({cx},{cy}){suffix}'
        if is_interactive:
            primary.append(line)
        else:
            secondary.append(line)
    combined = primary[:MAX_A11Y_ELEMENTS]
    remaining = MAX_A11Y_ELEMENTS - len(combined)
    if remaining > 0:
        combined.extend(secondary[:remaining])
    return combined


def scale_norm(val: Any, dim: int) -> int:
    raw = float(val)
    if 0.0 <= raw <= 1.0 and raw % 1.0 != 0.0:
        px = raw * dim
    else:
        px = (raw / 1000.0) * dim
    return max(0, min(dim - 1, int(round(px))))


def render_zoom_crop(
    img: Image.Image, norm_x: float, norm_y: float
) -> tuple[bytes, tuple[int, int, int, int]]:
    width, height = img.size
    cx = scale_norm(norm_x, width)
    cy = scale_norm(norm_y, height)
    crop_w = min(width, 280)
    crop_h = min(height, 200)
    left = max(0, min(width - crop_w, cx - crop_w // 2))
    top = max(0, min(height - crop_h, cy - crop_h // 2))
    right = left + crop_w
    bottom = top + crop_h
    cropped = img.crop((left, top, right, bottom)).resize(
        (crop_w * 3, crop_h * 3), Image.Resampling.NEAREST
    )
    draw = ImageDraw.Draw(cropped)
    zw, zh = cropped.size
    for step in range(1, 4):
        gx = (zw * step) // 4
        gy = (zh * step) // 4
        draw.line([(gx, 0), (gx, zh)], fill=(255, 64, 64), width=1)
        draw.line([(0, gy), (zw, gy)], fill=(255, 64, 64), width=1)
        nx = int(round((left + crop_w * step / 4.0) * 1000.0 / width))
        ny = int(round((top + crop_h * step / 4.0) * 1000.0 / height))
        draw.text((gx + 3, 4), f"x={nx}", fill=(255, 255, 0))
        draw.text((4, gy + 3), f"y={ny}", fill=(255, 255, 0))
    buf = io.BytesIO()
    cropped.save(buf, format="PNG")
    return (buf.getvalue(), (left, top, right, bottom))


def action_json_to_pyautogui(plan: dict[str, Any], width: int, height: int) -> list[str]:
    kind = str(plan.get("action", "")).strip().lower()
    if kind == "done":
        return ["DONE"]
    if kind == "fail":
        return ["FAIL"]
    if kind == "wait":
        return ["WAIT"]
    if kind in ("click", "zoom_click"):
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
    if kind == "click_type":
        x = scale_norm(plan["x"], width)
        y = scale_norm(plan["y"], height)
        text = str(plan.get("text", ""))
        cmds = [f"pyautogui.click({x}, {y})"]
        if plan.get("clear"):
            cmds.append("pyautogui.hotkey('ctrl', 'a')")
            cmds.append("pyautogui.press('backspace')")
        if text:
            cmds.append(f"pyautogui.write({text!r}, interval=0.02)")
        if plan.get("enter"):
            cmds.append("pyautogui.press('enter')")
        return cmds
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
    if cleaned.startswith("```"):
        cleaned = re.sub(r"^```[a-zA-Z]*\s*", "", cleaned)
        cleaned = re.sub(r"\s*```$", "", cleaned).strip()
    candidates = [cleaned]
    start = cleaned.find("{")
    end = cleaned.rfind("}")
    if start != -1 and end > start:
        candidates.insert(0, cleaned[start : end + 1])
    for match in re.finditer(r"\{[^{}]*\}", cleaned, flags=re.DOTALL):
        candidates.append(match.group(0))
    for chunk in candidates:
        try:
            obj = json.loads(chunk)
            if isinstance(obj, dict) and "action" in obj:
                return obj
        except ValueError:
            pass
    return {"action": "wait"}


def _resolve_api_key(base_url: str, explicit_key: str | None) -> str:
    if explicit_key:
        return explicit_key
    host = (urllib.parse.urlparse(base_url).hostname or "").lower()
    if host == "fireworks.ai" or host.endswith(".fireworks.ai"):
        return os.environ.get("FIREWORKS_API_KEY") or ""
    if host == "openai.com" or host.endswith(".openai.com"):
        return os.environ.get("OPENAI_API_KEY") or ""
    return os.environ.get("COMPUSE_WAA_API_KEY") or ""


class CompuseWaaAgent:
    def __init__(
        self,
        model: str | None = None,
        base_url: str | None = None,
        api_key: str | None = None,
        reasoning_effort: str = "none",
        max_history: int = 10,
    ) -> None:
        self.model = model or os.environ.get("COMPUSE_WAA_MODEL", DEFAULT_MODEL)
        self.base_url = base_url or os.environ.get("COMPUSE_WAA_BASE_URL", DEFAULT_BASE_URL)
        self.api_key = _resolve_api_key(self.base_url, api_key)
        self.reasoning_effort = reasoning_effort
        self.max_history = max_history
        self.action_space = "pyautogui"
        self.history: list[str] = []
        self.last_frame_hash: str = ""
        self.last_dhash: int | None = None
        self.stuck_count: int = 0

    def reset(self, **_kwargs: Any) -> None:
        self.history.clear()
        self.last_frame_hash = ""
        self.last_dhash = None
        self.stuck_count = 0

    def predict(self, instruction: str, obs: dict[str, Any]) -> tuple[str, list[str]]:
        raw_png = obs.get("screenshot")
        if not isinstance(raw_png, (bytes, bytearray)):
            return ("missing screenshot", ["WAIT"])
        img = Image.open(io.BytesIO(raw_png)).convert("RGB")
        width, height = img.size

        frame_hash = hashlib.sha256(raw_png).hexdigest()[:16]
        dhash = compute_dhash(img)
        is_same = frame_hash == self.last_frame_hash or (
            self.last_dhash is not None and hamming_distance(dhash, self.last_dhash) <= 1
        )
        if is_same:
            self.stuck_count += 1
        else:
            self.stuck_count = 0
        self.last_frame_hash = frame_hash
        self.last_dhash = dhash

        a11y_lines = prune_a11y_tree(str(obs.get("accessibility_tree") or ""), width, height)
        prompt_parts = [f"Goal: {instruction}"]
        if self.history:
            recent = self.history[-self.max_history :]
            prompt_parts.append("Recent actions:\n" + "\n".join(recent))
        if self.stuck_count >= 1:
            prompt_parts.append(
                "WARNING: The screen did not meaningfully change after your previous action. "
                "Reflect on why it failed. Do NOT repeat the same click; use a UIA element center, "
                "zoom_click, double_click, or a keyboard shortcut instead."
            )
        if a11y_lines:
            prompt_parts.append("Visible Windows UIA elements:\n" + "\n".join(a11y_lines))
        user_text = "\n\n".join(prompt_parts)

        data_url = "data:image/png;base64," + base64.b64encode(raw_png).decode("ascii")
        reply = self._call_model(user_text, data_url)
        plan = parse_action_json(reply)
        if str(plan.get("action", "")).strip().lower() == "zoom_click" and "x" in plan and "y" in plan:
            crop_png, (left, top, right, bottom) = render_zoom_crop(img, plan["x"], plan["y"])
            x_min = int(round(left * 1000.0 / width))
            y_min = int(round(top * 1000.0 / height))
            x_max = int(round(right * 1000.0 / width))
            y_max = int(round(bottom * 1000.0 / height))
            zoom_prompt = (
                f"Goal: {instruction}\n"
                f"This is a 3x zoomed crop covering global coordinates x={x_min}..{x_max}, y={y_min}..{y_max}. "
                f"Red grid lines are labeled with global 0..1000 coordinates. "
                f"Return ONLY JSON: {{\"action\": \"click\", \"x\": <{x_min}..{x_max}>, \"y\": <{y_min}..{y_max}>}}"
            )
            zoom_url = "data:image/png;base64," + base64.b64encode(crop_png).decode("ascii")
            zoom_reply = self._call_model(zoom_prompt, zoom_url)
            zoom_plan = parse_action_json(zoom_reply)
            zoom_kind = str(zoom_plan.get("action", "")).strip().lower()
            if zoom_kind == "click" and "x" in zoom_plan and "y" in zoom_plan:
                try:
                    zx = float(zoom_plan["x"])
                    zy = float(zoom_plan["y"])
                except (TypeError, ValueError):
                    zx, zy = -1.0, -1.0
                if x_min <= zx <= x_max and y_min <= zy <= y_max:
                    plan = {"action": "click", "x": zx, "y": zy}
                    reply = f"{reply} -> zoom: {zoom_reply}"
                else:
                    plan = {"action": "wait"}
                    reply = f"{reply} -> zoom out of crop: {zoom_reply}"
            else:
                plan = {"action": "wait"}
                reply = f"{reply} -> zoom aborted: {zoom_reply}"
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
                {"role": "system", "content": WAA_SYSTEM_PROMPT},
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
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            return str(data["choices"][0]["message"]["content"])
        except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError, KeyError):
            return '{"action": "wait"}'
