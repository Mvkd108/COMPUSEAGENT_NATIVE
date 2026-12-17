#!/usr/bin/env python3
import argparse
import base64
import concurrent.futures
import functools
import hashlib
import io
import json
import math
import os
import re
import statistics
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

HF_ROWS_URL = "https://datasets-server.huggingface.co/rows"
DATASET_NAME = "HongxinLi/ScreenSpot_v2"
PRO_DATASET_NAME = "likaixin/ScreenSpot-Pro"
PRO_TREE_URL = "https://huggingface.co/api/datasets/likaixin/ScreenSpot-Pro/tree/main/annotations"
PRO_RESOLVE_BASE = "https://huggingface.co/datasets/likaixin/ScreenSpot-Pro/resolve/main"
WEB_SOURCES = frozenset({"forum", "gitlab", "shop", "tool"})
DEFAULT_BASE_URL = "https://api.fireworks.ai/inference/v1"
DEFAULT_MODEL = "accounts/fireworks/models/deepseek-v4p1-flash"

SYSTEM_PROMPT = (
    "You are a precision GUI grounding model. "
    "Locate the requested UI element in the screenshot. "
    "Coordinates use a 0 to 1000 normalized scale where (0, 0) is the top-left corner "
    "and (1000, 1000) is the bottom-right corner. "
    "Reply with ONLY the requested compact JSON object and nothing else."
)


def fetch_hf_rows(
    source: str,
    limit: int,
    offset: int,
    cache_dir: Path,
) -> list[dict[str, Any]]:
    cache_dir.mkdir(parents=True, exist_ok=True)
    matched: list[dict[str, Any]] = []
    cursor = offset
    page_size = 100
    while len(matched) < limit:
        cache_file = cache_dir / f"rows_{cursor}_{page_size}.json"
        if cache_file.exists():
            payload = json.loads(cache_file.read_text(encoding="utf-8"))
        else:
            params = urllib.parse.urlencode(
                {
                    "dataset": DATASET_NAME,
                    "config": "default",
                    "split": "test",
                    "offset": cursor,
                    "length": page_size,
                }
            )
            url = f"{HF_ROWS_URL}?{params}"
            req = urllib.request.Request(url, headers={"User-Agent": "compuse-eval/1.0"})
            with urllib.request.urlopen(req, timeout=30) as resp:
                payload = json.loads(resp.read().decode("utf-8"))
            cache_file.write_text(json.dumps(payload), encoding="utf-8")
        rows = payload.get("rows", [])
        if not rows:
            break
        for entry in rows:
            row = entry.get("row", {})
            if source == "all" or row.get("data_source") == source:
                matched.append(
                    {
                        "row_idx": entry.get("row_idx", cursor),
                        "file_name": row.get("file_name", ""),
                        "image_url": row["image"]["src"],
                        "width": int(row["image"]["width"]),
                        "height": int(row["image"]["height"]),
                        "bbox": [float(v) for v in row["bbox"]],
                        "instruction": str(row["instruction"]).strip(),
                        "data_type": str(row.get("data_type", "unknown")),
                        "data_source": str(row.get("data_source", "unknown")),
                    }
                )
                if len(matched) >= limit:
                    break
        cursor += len(rows)
        total = int(payload.get("num_rows_total", 0))
        if total and cursor >= total:
            break
    return matched


def fetch_screenspot_pro_rows(
    source: str,
    limit: int,
    offset: int,
    cache_dir: Path,
) -> list[dict[str, Any]]:
    cache_dir.mkdir(parents=True, exist_ok=True)
    tree_cache = cache_dir / "pro_annotations_tree.json"
    if tree_cache.exists():
        entries = json.loads(tree_cache.read_text(encoding="utf-8"))
    else:
        req = urllib.request.Request(PRO_TREE_URL, headers={"User-Agent": "compuse-eval/1.0"})
        with urllib.request.urlopen(req, timeout=30) as resp:
            entries = json.loads(resp.read().decode("utf-8"))
        tree_cache.write_text(json.dumps(entries), encoding="utf-8")

    ann_paths = sorted(
        e["path"]
        for e in entries
        if isinstance(e, dict)
        and str(e.get("path", "")).endswith(".json")
        and (source == "all" or f"_{source}.json" in str(e.get("path", "")))
    )

    per_app: list[list[dict[str, Any]]] = []
    for path in ann_paths:
        safe_name = path.replace("/", "_")
        ann_cache = cache_dir / safe_name
        if ann_cache.exists():
            items = json.loads(ann_cache.read_text(encoding="utf-8"))
        else:
            url = f"{PRO_RESOLVE_BASE}/{urllib.parse.quote(path)}"
            req = urllib.request.Request(url, headers={"User-Agent": "compuse-eval/1.0"})
            with urllib.request.urlopen(req, timeout=30) as resp:
                items = json.loads(resp.read().decode("utf-8"))
            ann_cache.write_text(json.dumps(items), encoding="utf-8")
        app_rows: list[dict[str, Any]] = []
        for idx, item in enumerate(items):
            img_size = item.get("img_size") or [1920, 1080]
            w, h = int(img_size[0]), int(img_size[1])
            bx = [float(v) for v in item["bbox"]]
            norm_bbox = [bx[0] / w, bx[1] / h, bx[2] / w, bx[3] / h]
            img_rel = str(item["img_filename"])
            img_url = f"{PRO_RESOLVE_BASE}/images/{urllib.parse.quote(img_rel)}"
            app_rows.append(
                {
                    "row_idx": idx,
                    "file_name": img_rel,
                    "image_url": img_url,
                    "width": w,
                    "height": h,
                    "bbox": norm_bbox,
                    "instruction": str(item["instruction"]).strip(),
                    "data_type": str(item.get("ui_type", "unknown")),
                    "data_source": str(item.get("platform", source)),
                    "application": str(item.get("application", "unknown")),
                }
            )
        if app_rows:
            per_app.append(app_rows)

    interleaved: list[dict[str, Any]] = []
    max_len = max((len(a) for a in per_app), default=0)
    seq = 0
    for i in range(max_len):
        for app_rows in per_app:
            if i < len(app_rows):
                row = dict(app_rows[i])
                row["row_idx"] = seq
                interleaved.append(row)
                seq += 1
    return interleaved[offset : offset + limit]


def load_image(url: str, cache_dir: Path, retries: int = 3) -> Image.Image:
    img_dir = cache_dir / "images"
    img_dir.mkdir(parents=True, exist_ok=True)
    digest = hashlib.sha256(url.encode("utf-8")).hexdigest()[:24]
    cached = img_dir / f"{digest}.png"
    if cached.exists():
        return Image.open(cached).convert("RGB")
    last_err: Exception | None = None
    for attempt in range(retries + 1):
        req = urllib.request.Request(url, headers={"User-Agent": "compuse-eval/1.0"})
        try:
            with urllib.request.urlopen(req, timeout=45) as resp:
                raw = resp.read()
            img = Image.open(io.BytesIO(raw)).convert("RGB")
            img.save(cached, format="PNG")
            return img
        except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError, OSError) as exc:
            last_err = exc
            if attempt < retries:
                time.sleep(1.5 * (attempt + 1))
    raise RuntimeError(f"image download failed after retries: {last_err}")


def overlay_coordinate_grid(image: Image.Image) -> Image.Image:
    base = image.convert("RGBA")
    w, h = base.size
    overlay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)
    for step in range(100, 1000, 100):
        x = int(round(w * step / 1000.0))
        y = int(round(h * step / 1000.0))
        draw.line([(x, 0), (x, h)], fill=(0, 210, 255, 105), width=1)
        draw.line([(0, y), (w, y)], fill=(0, 210, 255, 105), width=1)
        label = str(step)
        draw.rectangle([(x + 2, 2), (x + 26, 15)], fill=(0, 0, 0, 185))
        draw.text((x + 4, 3), label, fill=(255, 255, 0, 255))
        draw.rectangle([(2, y + 2), (26, y + 15)], fill=(0, 0, 0, 185))
        draw.text((4, y + 3), label, fill=(255, 255, 0, 255))
    return Image.alpha_composite(base, overlay).convert("RGB")


def resize_for_request(image: Image.Image, max_dim: int) -> Image.Image:
    w, h = image.size
    if max(w, h) > max_dim:
        scale = max_dim / float(max(w, h))
        return image.resize(
            (max(1, int(round(w * scale))), max(1, int(round(h * scale)))),
            Image.Resampling.LANCZOS,
        )
    return image


def image_to_data_url(image: Image.Image, max_dim: int = 2560) -> str:
    image = resize_for_request(image, max_dim)
    buf = io.BytesIO()
    image.save(buf, format="PNG", optimize=True)
    encoded = base64.b64encode(buf.getvalue()).decode("ascii")
    return f"data:image/png;base64,{encoded}"


def parse_bbox_or_point(text: str) -> tuple[tuple[float, float] | None, tuple[float, float, float, float] | None]:
    cleaned = text.strip()
    fenced = re.search(r"\{[^{}]*\}", cleaned, flags=re.DOTALL)
    candidates = [fenced.group(0)] if fenced else []
    candidates.append(cleaned)
    for chunk in candidates:
        try:
            obj = json.loads(chunk)
            if isinstance(obj, dict) and "bbox" in obj and isinstance(obj["bbox"], list) and len(obj["bbox"]) == 4:
                x1, y1 = normalize_xy(float(obj["bbox"][0]), float(obj["bbox"][1]))
                x2, y2 = normalize_xy(float(obj["bbox"][2]), float(obj["bbox"][3]))
                if x2 < x1:
                    x1, x2 = x2, x1
                if y2 < y1:
                    y1, y2 = y2, y1
                return (((x1 + x2) / 2.0, (y1 + y2) / 2.0), (x1, y1, x2, y2))
        except (ValueError, TypeError):
            pass
    match_box = re.search(
        r"\[\s*([0-9]+(?:\.[0-9]+)?)\s*,\s*([0-9]+(?:\.[0-9]+)?)\s*,\s*([0-9]+(?:\.[0-9]+)?)\s*,\s*([0-9]+(?:\.[0-9]+)?)\s*\]",
        cleaned,
    )
    if match_box:
        x1, y1 = normalize_xy(float(match_box.group(1)), float(match_box.group(2)))
        x2, y2 = normalize_xy(float(match_box.group(3)), float(match_box.group(4)))
        if x2 < x1:
            x1, x2 = x2, x1
        if y2 < y1:
            y1, y2 = y2, y1
        return (((x1 + x2) / 2.0, (y1 + y2) / 2.0), (x1, y1, x2, y2))
    pt = parse_point(cleaned)
    return (pt, None)


def unwrap_point_reply(text: str) -> str:
    cleaned = text.strip()
    fence = re.fullmatch(r"```(?:json)?\s*(.*?)\s*```", cleaned, flags=re.DOTALL)
    return fence[1] if fence else cleaned


def point_reply_object(text: str) -> dict | None:
    try:
        pairs = json.loads(text, object_pairs_hook=tuple)
    except ValueError:
        return None
    if not isinstance(pairs, tuple):
        return None
    obj = dict(pairs)
    return obj if len(obj) == len(pairs) else None


def point_from_coordinates(x: Any, y: Any) -> tuple[float, float] | None:
    if type(x) not in (float, int) or type(y) not in (float, int) or not (0 <= x <= 1000 and 0 <= y <= 1000):
        return None
    return normalize_xy(x, y)


def parse_point(text: str) -> tuple[float, float] | None:
    cleaned = unwrap_point_reply(text)
    number = r"[0-9]+(?:\.[0-9]+)?"
    for pattern in (
        rf'\{{\s*"x"\s*:\s*({number})\s*,\s*({number})\s*\}}',
        rf'\{{\s*"x"\s*:\s*({number})\s*,\s*y"\s*:\s*({number})\s*\}}',
        rf'"?x"?\s*[:=]\s*({number})\s*[,;]\s*"?y"?\s*[:=]\s*({number})',
        rf"(?:center at\s*)?\(\s*({number})\s*,\s*({number})\s*\)",
    ):
        if match := re.fullmatch(pattern, cleaned, flags=re.IGNORECASE):
            x, y = map(float, match.groups())
            return point_from_coordinates(x, y)
    obj = point_reply_object(cleaned)
    return point_from_coordinates(obj["x"], obj["y"]) if obj is not None and obj.keys() == {"x", "y"} else None


def parse_zoom_verification(text: str) -> tuple[bool | None, tuple[float, float] | None]:
    obj = point_reply_object(unwrap_point_reply(text))
    if obj is not None:
        if obj.keys() == {"found"} and obj["found"] is False:
            return False, None
        if obj.keys() == {"found", "x", "y"} and obj["found"] is True:
            point = point_from_coordinates(obj["x"], obj["y"])
            if point is not None:
                return True, point
    return None, parse_point(text)


def normalize_xy(x: float, y: float) -> tuple[float, float]:
    if 0.0 <= x <= 1.0 and 0.0 <= y <= 1.0 and (x % 1.0 != 0.0 or y % 1.0 != 0.0):
        nx, ny = x, y
    else:
        nx, ny = x / 1000.0, y / 1000.0
    return (max(0.0, min(1.0, nx)), max(0.0, min(1.0, ny)))


def parse_explicit_point(
    text: str, coord_space: str, size: tuple[int, int], point_format: str
) -> tuple[float, float] | None:
    if point_format == "start-box":
        match = re.fullmatch(
            r"""(?:Action:\s*)?click\(start_box=(['"])([\[(])([^\]\)]+)([\])])\1\)""",
            text.strip(),
        )
        bare = re.fullmatch(r"\(([^()]+)\)", text.strip())
        if match and (match[2], match[4]) in (("[", "]"), ("(", ")")):
            values = match[3]
        elif bare:
            values = bare[1]
        else:
            return None
        try:
            point = [float(value) for value in values.split(",")]
        except ValueError:
            return None
    else:
        cleaned = re.sub(r"^\x60\x60\x60(?:json)?\s*(.*?)\s*\x60\x60\x60$", r"\1", text.strip(), flags=re.DOTALL)
        try:
            obj = json.loads(cleaned)
        except ValueError:
            return None
        if isinstance(obj, list) and len(obj) == 1:
            obj = obj[0]
        if not isinstance(obj, dict):
            return None
        point = obj.get("point_2d") if point_format == "point-2d" else [obj.get("x"), obj.get("y")]

    if not isinstance(point, list) or len(point) not in ((2, 4) if point_format == "start-box" else (2,)):
        return None
    width, height = {"relative-1000": (1000, 1000), "normalized": (1, 1), "pixel": size}[coord_space]
    normalized = []
    for x, y in zip(point[::2], point[1::2]):
        if type(x) not in (int, float) or type(y) not in (int, float) or not (0 <= x <= width and 0 <= y <= height):
            return None
        normalized.append((x / width, y / height))
    return (sum(x for x, _ in normalized) / len(normalized), sum(y for _, y in normalized) / len(normalized))


def compute_crop_box(
    cx_norm: float,
    cy_norm: float,
    width: int,
    height: int,
    crop_frac: float,
) -> tuple[int, int, int, int]:
    crop_w = max(64, int(round(width * crop_frac)))
    crop_h = max(64, int(round(height * crop_frac)))
    cx = int(round(cx_norm * width))
    cy = int(round(cy_norm * height))
    x0 = max(0, min(width - crop_w, cx - crop_w // 2))
    y0 = max(0, min(height - crop_h, cy - crop_h // 2))
    x1 = min(width, x0 + crop_w)
    y1 = min(height, y0 + crop_h)
    return (x0, y0, x1, y1)


def map_crop_point(
    rx_norm: float,
    ry_norm: float,
    crop_box: tuple[int, int, int, int],
    width: int,
    height: int,
) -> tuple[float, float]:
    x0, y0, x1, y1 = crop_box
    gx = (x0 + rx_norm * (x1 - x0)) / float(width)
    gy = (y0 + ry_norm * (y1 - y0)) / float(height)
    return (max(0.0, min(1.0, gx)), max(0.0, min(1.0, gy)))


def point_in_bbox(point: tuple[float, float] | None, bbox: list[float]) -> bool:
    if point is None or len(bbox) != 4:
        return False
    px, py = point
    x1, y1, x2, y2 = bbox
    return x1 <= px <= x2 and y1 <= py <= y2


def call_vision_model(
    api_key: str,
    base_url: str,
    model: str,
    image: Image.Image,
    user_prompt: str,
    reasoning_effort: str = "none",
    retries: int = 4,
    *,
    seed: int | None = None,
    max_dim: int = 2560,
    system_prompt: str = SYSTEM_PROMPT,
) -> tuple[str, int, int]:
    endpoint = f"{base_url.rstrip('/')}/chat/completions"
    body: dict[str, Any] = {
        "model": model,
        "temperature": 0.0,
        "max_tokens": 2048,
        "messages": [
            {"role": "system", "content": system_prompt},
            {
                "role": "user",
                "content": [
                    {"type": "text", "text": user_prompt},
                    {"type": "image_url", "image_url": {"url": image_to_data_url(image, max_dim)}},
                ],
            },
        ],
    }
    if reasoning_effort:
        body["reasoning_effort"] = reasoning_effort
    if seed is not None:
        body["seed"] = seed
    encoded = json.dumps(body).encode("utf-8")
    last_err: Exception | None = None
    for attempt in range(retries + 1):
        req = urllib.request.Request(
            endpoint,
            data=encoded,
            headers={
                "Content-Type": "application/json",
                "Authorization": f"Bearer {api_key}",
            },
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            msg = data["choices"][0]["message"]["content"]
            usage = data.get("usage", {})
            return (
                str(msg),
                int(usage.get("prompt_tokens", 0)),
                int(usage.get("completion_tokens", 0)),
            )
        except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError, KeyError) as exc:
            last_err = exc
            if attempt < retries:
                time.sleep(1.5 * (attempt + 1))
    raise RuntimeError(f"vision model call failed: {last_err}")


def tiled_zoom(
    image: Image.Image,
    instruction: str,
    crop_frac: float,
    predict: Callable[[Image.Image, str], tuple[float, float] | None],
    request: Callable[[Image.Image, str], str],
) -> tuple[tuple[float, float] | None, tuple[float, float] | None]:
    width, height = image.size
    result_format = 'Return JSON {"x": <0..1000>, "y": <0..1000>}'
    coarse_prompt = f"Target UI element: {instruction}\n{result_format} for its exact center."
    crop_prompt = (
        f"This is a zoomed-in crop around the target UI element: {instruction}\n"
        f"{result_format} for the exact center of the target element inside THIS zoomed crop."
    )
    find_prompt = (
        f"Locate the exact requested UI element: {instruction}\n"
        'If visible, return JSON {"x": <0..1000>, "y": <0..1000>} for its center. '
        'If not visible, return JSON {"found": false}. Do not substitute another control.'
    )

    def distance(a, b):
        return math.hypot((a[0] - b[0]) * width, (a[1] - b[1]) * height)

    def region(box, prompt, zoom=False):
        cropped = image.crop(box)
        if zoom:
            cw, ch = cropped.size
            cropped = cropped.resize((cw * 2, ch * 2), Image.Resampling.LANCZOS)
        point = predict(cropped, prompt)
        return map_crop_point(*point, box, width, height) if point is not None else None

    def refine(center, fraction, prompt):
        return region(compute_crop_box(*center, width, height, fraction), prompt, True)

    coarse = predict(image, coarse_prompt)
    count = max(2, math.ceil(width / height / 1.5))
    tile_width = round(width / (count - (count - 1) * 0.18))
    options = []
    for i in range(count):
        left = round(i * (width - tile_width) / (count - 1))
        point = region((left, 0, left + tile_width, height), find_prompt)
        if point is not None:
            options.append(point)
    center = (
        min(options, key=lambda p: distance(p, coarse))
        if options and coarse is not None
        else next(iter(options), coarse)
    )
    if center is None:
        return coarse, None
    final = refine(center, crop_frac, crop_prompt) or center
    candidates = [final]
    for point in [coarse, *options]:
        if point is not None and all(distance(point, candidate) > 24 for candidate in candidates):
            candidates.append(point)
    if len(candidates) == 1:
        return coarse, final

    cell = 264
    board = Image.new("RGB", (cell * len(candidates), cell + 26), "white")
    draw = ImageDraw.Draw(board)
    for i, point in enumerate(candidates):
        x, y = round(point[0] * width), round(point[1] * height)
        tile = image.crop((x - 66, y - 66, x + 66, y + 66)).resize((cell, cell))
        board.paste(tile, (i * cell, 26))
        draw.text((i * cell + 12, 4), str(i + 1), fill="black")
        middle = i * cell + cell // 2
        draw.rectangle(
            (middle - 14, 26 + cell // 2 - 14, middle + 14, 26 + cell // 2 + 14),
            outline="cyan",
            width=1,
        )
    question = (
        f"Target: {instruction}\nThese labeled closeups show candidate locations. "
        "The cyan square marks the candidate center in each closeup. "
        'Which marked candidate is the exact target? Reply with JSON {"choice": <label>}, '
        'or {"choice": 0} if none is correct.'
    )
    reply = request(board, question)
    match = re.search(r"\{[^{}]*\}", reply)
    try:
        choice = json.loads(match[0]) if match else {}
    except ValueError:
        choice = {}
    selected = choice.get("choice")
    if type(selected) is not int:
        return coarse, final
    if selected == 0:
        return coarse, None
    if 1 < selected <= len(candidates):
        alternative = candidates[selected - 1]
        if distance(alternative, final) <= width / 3:
            final = refine(alternative, crop_frac / 2, find_prompt) or alternative
    return coarse, final


def evaluate_sample(
    sample: dict[str, Any],
    mode: str,
    api_key: str,
    base_url: str,
    model: str,
    crop_frac: float,
    cache_dir: Path,
    reasoning_effort: str = "none",
    seed: int | None = None,
    max_dim: int = 2560,
    coord_space: str | None = None,
    point_format: str = "xy",
    dump_replies: bool = False,
    zoom_edge_margin: float | None = None,
) -> dict[str, Any]:
    started = time.perf_counter()
    image = load_image(sample["image_url"], cache_dir)
    w, h = image.size
    prompt_tokens = 0
    completion_tokens = 0
    instruction = sample["instruction"]
    coarse_point: tuple[float, float] | None = None
    request_model = functools.partial(
        call_vision_model, api_key, base_url, model,
        reasoning_effort=reasoning_effort, seed=seed, max_dim=max_dim,
    )
    replies = []
    zoom_attempted = False

    def predict_point(im: Image.Image, prompt: str, cropped: bool = False) -> tuple[float, float] | None:
        nonlocal prompt_tokens, completion_tokens
        if coord_space is not None:
            im = resize_for_request(im, max_dim)
            iw, ih = im.size
            scale = {
                "relative-1000": "relative coordinates from 0 to 1000 on each axis (not pixels)",
                "normalized": "normalized coordinates from 0 to 1 on each axis (not pixels)",
                "pixel": f"pixel coordinates within the {iw} by {ih} image",
            }[coord_space]
            schema = {
                "xy": 'Return only a JSON object with numeric "x" and "y" fields.',
                "point-2d": 'Return only JSON in the format {"point_2d": [x, y]}.',
                "start-box": "Return only Action: click(start_box='[x, y]') as a location prediction.",
            }[point_format]
            system = f"Locate the requested UI element. Use {scale}, measured from the top-left. {schema}"
            context = "in this cropped image" if cropped else "in this screenshot"
            prompt = f"Locate the center of this UI element {context}: {instruction}"
            reply, pt, ct = request_model(im, prompt, system_prompt=system)
            point = parse_explicit_point(reply, coord_space, im.size, point_format)
        else:
            reply, pt, ct = request_model(im, prompt)
            point = parse_point(reply)
        if dump_replies:
            replies.append({"reply": reply, "point": point, "image_size": resize_for_request(im, max_dim).size})
        prompt_tokens += pt
        completion_tokens += ct
        return point

    if mode == "raw":
        user_prompt = (
            f"Target UI element: {instruction}\n"
            "Return JSON {\"x\": <0..1000>, \"y\": <0..1000>} for its exact center."
        )
        final_point = predict_point(image, user_prompt)
    elif mode == "grid":
        gridded = overlay_coordinate_grid(image)
        user_prompt = (
            f"Target UI element: {instruction}\n"
            "Use the cyan 0..1000 coordinate grid lines and yellow axis labels "
            "to locate its exact center. Return JSON {\"x\": <0..1000>, \"y\": <0..1000>}."
        )
        reply, pt, ct = request_model(gridded, user_prompt)
        prompt_tokens += pt
        completion_tokens += ct
        final_point = parse_point(reply)
    elif mode == "zoom":
        gridded = overlay_coordinate_grid(image)
        stage1_prompt = (
            f"Target UI element: {instruction}\n"
            "Use the cyan 0..1000 coordinate grid lines and yellow axis labels "
            "to locate its center. Return JSON {\"x\": <0..1000>, \"y\": <0..1000>}."
        )
        reply1, pt1, ct1 = request_model(gridded, stage1_prompt)
        prompt_tokens += pt1
        completion_tokens += ct1
        coarse_point = parse_point(reply1)
        final_point = coarse_point
        if coarse_point is not None:
            crop_box = compute_crop_box(coarse_point[0], coarse_point[1], w, h, crop_frac)
            cropped = image.crop(crop_box)
            cw, ch = cropped.size
            zoomed = cropped.resize((cw * 2, ch * 2), Image.Resampling.LANCZOS)
            zoomed_grid = overlay_coordinate_grid(zoomed)
            stage2_prompt = (
                f"This is a zoomed-in crop around the target UI element: {instruction}\n"
                "Use the cyan 0..1000 local coordinate grid on THIS zoomed crop to pinpoint "
                "the exact center of the target element. "
                "Return JSON {\"x\": <0..1000>, \"y\": <0..1000>}."
            )
            reply2, pt2, ct2 = request_model(zoomed_grid, stage2_prompt)
            prompt_tokens += pt2
            completion_tokens += ct2
            refined = parse_point(reply2)
            if refined is not None:
                final_point = map_crop_point(refined[0], refined[1], crop_box, w, h)
    elif mode == "zoom_raw":
        stage1_prompt = (
            f"Target UI element: {instruction}\n"
            "Return JSON {\"x\": <0..1000>, \"y\": <0..1000>} for its exact center."
        )
        coarse_point = predict_point(image, stage1_prompt)
        final_point = coarse_point
        if coarse_point is not None and (
            zoom_edge_margin is None
            or min(*coarse_point, 1.0 - coarse_point[0], 1.0 - coarse_point[1]) <= zoom_edge_margin
        ):
            zoom_attempted = True
            crop_box = compute_crop_box(coarse_point[0], coarse_point[1], w, h, crop_frac)
            cropped = image.crop(crop_box)
            cw, ch = cropped.size
            zoomed = cropped.resize((cw * 2, ch * 2), Image.Resampling.LANCZOS)
            stage2_prompt = (
                f"This is a zoomed-in crop around the target UI element: {instruction}\n"
                "Return JSON {\"x\": <0..1000>, \"y\": <0..1000>} for the exact center "
                "of the target element inside THIS zoomed crop."
            )
            refined = predict_point(zoomed, stage2_prompt, cropped=True)
            if refined is not None:
                final_point = map_crop_point(refined[0], refined[1], crop_box, w, h)
    elif mode == "zoom_verify":
        stage1_prompt = (
            f"Target UI element: {instruction}\n"
            "Return JSON {\"x\": <0..1000>, \"y\": <0..1000>} for its exact center."
        )
        reply1, pt1, ct1 = request_model(image, stage1_prompt)
        prompt_tokens += pt1
        completion_tokens += ct1
        coarse_point = parse_point(reply1)
        final_point = coarse_point
        for retry_idx in range(2):
            if coarse_point is None:
                break
            crop_box = compute_crop_box(coarse_point[0], coarse_point[1], w, h, crop_frac)
            cropped = image.crop(crop_box)
            cw, ch = cropped.size
            zoomed = cropped.resize((cw * 2, ch * 2), Image.Resampling.LANCZOS) if max(cw, ch) < 1024 else cropped
            stage2_prompt = (
                f"This is a zoomed-in crop around the target UI element: {instruction}\n"
                "First verify if the exact requested element is genuinely visible inside THIS crop. "
                "If it IS visible, return JSON {\"found\": true, \"x\": <0..1000>, \"y\": <0..1000>} for its center in THIS crop. "
                "If it is NOT visible here, return JSON {\"found\": false}."
            )
            reply2, pt2, ct2 = request_model(zoomed, stage2_prompt)
            prompt_tokens += pt2
            completion_tokens += ct2
            found, refined = parse_zoom_verification(reply2)
            if found is False:
                if retry_idx == 0:
                    bx, by = int(round(coarse_point[0] * 1000)), int(round(coarse_point[1] * 1000))
                    re_prompt = (
                        f"Target UI element: {instruction}\n"
                        f"A zoomed check around ({bx}, {by}) confirmed the element is NOT there. "
                        "Search the rest of the screenshot carefully (especially opposite toolbars: top vs bottom, left vs right) "
                        "and return JSON {\"x\": <0..1000>, \"y\": <0..1000>}."
                    )
                    reply_re, ptr, ctr = request_model(image, re_prompt)
                    prompt_tokens += ptr
                    completion_tokens += ctr
                    coarse_point = parse_point(reply_re)
                    final_point = coarse_point
                    continue
                break
            if refined is not None:
                final_point = map_crop_point(refined[0], refined[1], crop_box, w, h)
            break
    elif mode == "adaptive_zoom":
        stage1_prompt = (
            f"Target UI element: {instruction}\n"
            "Return ONLY a JSON object with the tight bounding box on a 0..1000 normalized scale: "
            "{\"bbox\": [x1, y1, x2, y2]}."
        )
        reply1, pt1, ct1 = request_model(image, stage1_prompt)
        prompt_tokens += pt1
        completion_tokens += ct1
        coarse_point, coarse_box = parse_bbox_or_point(reply1)
        final_point = coarse_point
        is_small = False
        if coarse_box is not None:
            bw = coarse_box[2] - coarse_box[0]
            bh = coarse_box[3] - coarse_box[1]
            is_small = bw < 0.10 and bh < 0.10
        if coarse_point is not None and is_small:
            crop_box = compute_crop_box(coarse_point[0], coarse_point[1], w, h, crop_frac)
            cropped = image.crop(crop_box)
            cw, ch = cropped.size
            zoomed = cropped.resize((cw * 2, ch * 2), Image.Resampling.LANCZOS)
            stage2_prompt = (
                f"This is a zoomed-in crop around the target UI element: {instruction}\n"
                "Return ONLY a JSON object with the tight bounding box inside THIS zoomed crop "
                "on a 0..1000 normalized scale: {\"bbox\": [x1, y1, x2, y2]}."
            )
            reply2, pt2, ct2 = request_model(zoomed, stage2_prompt)
            prompt_tokens += pt2
            completion_tokens += ct2
            refined, _ = parse_bbox_or_point(reply2)
            if refined is not None:
                final_point = map_crop_point(refined[0], refined[1], crop_box, w, h)
    elif mode == "tiles-local":
        def request(im: Image.Image, prompt: str) -> str:
            nonlocal prompt_tokens, completion_tokens
            reply, pt, ct = request_model(im, prompt)
            prompt_tokens += pt
            completion_tokens += ct
            return reply

        def predict(im: Image.Image, prompt: str) -> tuple[float, float] | None:
            return parse_point(request(im, prompt))

        coarse_point, final_point = tiled_zoom(image, instruction, crop_frac, predict, request)
    else:
        raise ValueError(f"unsupported mode: {mode}")

    elapsed_ms = (time.perf_counter() - started) * 1000.0
    hit = point_in_bbox(final_point, sample["bbox"])
    coarse_hit = point_in_bbox(coarse_point, sample["bbox"]) if coarse_point is not None else None
    return {
        "row_idx": sample["row_idx"],
        "data_source": sample["data_source"],
        "data_type": sample["data_type"],
        "instruction": instruction,
        "bbox": sample["bbox"],
        "predicted": list(final_point) if final_point is not None else None,
        "coarse_hit": coarse_hit,
        **({"zoom_attempted": zoom_attempted} if zoom_edge_margin is not None else {}),
        **({"replies": replies} if dump_replies else {}),
        "hit": hit,
        "latency_ms": round(elapsed_ms, 1),
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
    }


def accuracy_by_group(results: list[dict[str, Any]], group: Callable[[dict[str, Any]], str]) -> dict[str, dict[str, Any]]:
    counts: dict[str, list[int]] = {}
    for row in results:
        count = counts.setdefault(group(row), [0, 0])
        count[0] += 1
        count[1] += bool(row["hit"])
    return {
        label: {"total": total, "hits": hits, "accuracy_pct": round(100.0 * hits / total, 2)}
        for label, (total, hits) in sorted(counts.items())
    }


def summarize_results(
    results: list[dict[str, Any]],
    mode: str,
    model: str,
    source: str,
    benchmark: str = DATASET_NAME,
) -> dict[str, Any]:
    total = len(results)
    hits = sum(1 for r in results if r["hit"])
    parsed = sum(1 for r in results if r.get("predicted") is not None)
    def platform(row: dict[str, Any]) -> str:
        label = row["data_source"].lower()
        return "web" if benchmark == DATASET_NAME and label in WEB_SOURCES else label

    latencies = [float(r["latency_ms"]) for r in results]
    total_prompt = sum(int(r["prompt_tokens"]) for r in results)
    total_completion = sum(int(r["completion_tokens"]) for r in results)
    return {
        "benchmark": benchmark,
        "source": source,
        "mode": mode,
        "model": model,
        "total": total,
        "parsed": parsed,
        "hits": hits,
        "accuracy_pct": round(100.0 * hits / total, 2) if total else 0.0,
        "by_type": accuracy_by_group(results, lambda row: row["data_type"]),
        "by_platform": accuracy_by_group(results, platform),
        "mean_latency_ms": round(statistics.mean(latencies), 1) if latencies else 0.0,
        "p50_latency_ms": round(statistics.median(latencies), 1) if latencies else 0.0,
        "total_prompt_tokens": total_prompt,
        "total_completion_tokens": total_completion,
        "results": results,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="ScreenSpot public grounding benchmark")
    parser.add_argument(
        "--dataset",
        choices=["screenspot-v2", "screenspot-pro"],
        default="screenspot-v2",
    )
    parser.add_argument("--source", default="windows")
    parser.add_argument("--limit", type=int, default=30)
    parser.add_argument("--offset", type=int, default=0)
    parser.add_argument(
        "--mode",
        choices=["raw", "grid", "zoom", "zoom_raw", "zoom_verify", "adaptive_zoom", "tiles-local"],
        default="adaptive_zoom",
    )
    parser.add_argument("--model", default=DEFAULT_MODEL)
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--crop-frac", type=float, default=0.36)
    parser.add_argument("--zoom-edge-margin", type=float, help="Only refine coarse points within this fraction of an image edge")
    parser.add_argument("--reasoning-effort", default="none")
    parser.add_argument("--seed", type=int)
    parser.add_argument("--max-dim", type=int, default=2560)
    parser.add_argument("--coord-space", choices=["relative-1000", "pixel", "normalized"])
    parser.add_argument("--point-format", choices=["xy", "point-2d", "start-box"])
    parser.add_argument("--dump-replies", action="store_true")
    parser.add_argument("--cache-dir", default=".artifacts/screenspot_cache")
    parser.add_argument("--out", default="")
    args = parser.parse_args(argv)
    if args.max_dim < 1:
        parser.error("--max-dim must be positive")
    if args.zoom_edge_margin is not None and (
        args.mode != "zoom_raw" or not 0 <= args.zoom_edge_margin <= 0.5
    ):
        parser.error("--zoom-edge-margin requires zoom_raw and a fraction between 0 and 0.5")
    if (args.coord_space or args.dump_replies) and args.mode not in ("raw", "zoom_raw"):
        parser.error("--coord-space and --dump-replies support raw and zoom_raw only")
    if args.point_format and not args.coord_space:
        parser.error("--point-format requires --coord-space")
    if args.dump_replies and not args.out:
        parser.error("--dump-replies requires --out")

    api_key = os.environ.get("FIREWORKS_API_KEY") or os.environ.get("OPENAI_API_KEY")
    if not api_key:
        print("error: FIREWORKS_API_KEY or OPENAI_API_KEY must be set", file=sys.stderr)
        return 2

    cache_dir = Path(args.cache_dir)
    if args.dataset == "screenspot-pro":
        benchmark_name = PRO_DATASET_NAME
        samples = fetch_screenspot_pro_rows(args.source, args.limit, args.offset, cache_dir)
    else:
        benchmark_name = DATASET_NAME
        samples = fetch_hf_rows(args.source, args.limit, args.offset, cache_dir)
    if not samples:
        print("error: no samples matched", file=sys.stderr)
        return 1

    results: list[dict[str, Any]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        futures = {
            pool.submit(
                evaluate_sample,
                sample,
                args.mode,
                api_key,
                args.base_url,
                args.model,
                args.crop_frac,
                cache_dir,
                args.reasoning_effort,
                args.seed,
                args.max_dim,
                args.coord_space,
                args.point_format or "xy",
                args.dump_replies,
                args.zoom_edge_margin,
            ): sample
            for sample in samples
        }
        for future in concurrent.futures.as_completed(futures):
            results.append(future.result())

    results.sort(key=lambda r: r["row_idx"])
    summary = summarize_results(results, args.mode, args.model, args.source, benchmark_name)
    if args.seed is not None:
        summary["seed"] = args.seed
    summary.update(max_dim=args.max_dim, crop_frac=args.crop_frac)
    if args.coord_space:
        summary.update(coord_space=args.coord_space, point_format=args.point_format or "xy")
    if args.zoom_edge_margin is not None:
        summary.update(
            zoom_edge_margin=args.zoom_edge_margin,
            zoom_attempted=sum(r["zoom_attempted"] for r in results),
        )
    if args.out:
        out_path = Path(args.out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print(
        json.dumps(
            {k: v for k, v in summary.items() if k != "results"},
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
