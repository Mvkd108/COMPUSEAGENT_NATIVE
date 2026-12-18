#!/usr/bin/env python3
import base64
import io
import json
import sys
import unittest
from unittest.mock import MagicMock, patch
from pathlib import Path

from PIL import Image

SCRIPTS_DIR = Path(__file__).resolve().parents[1]
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import screenspot_eval as sse


class ScreenSpotEvalTests(unittest.TestCase):
    def test_dump_replies_requires_an_output_path(self) -> None:
        stderr = io.StringIO()
        with patch("sys.stderr", stderr), self.assertRaises(SystemExit) as caught:
            sse.main(["--mode", "raw", "--dump-replies"])
        self.assertEqual(caught.exception.code, 2)
        self.assertIn("--dump-replies requires --out", stderr.getvalue())

    def test_vision_requests_keep_zero_temperature_and_pass_optional_seed(self) -> None:
        response = MagicMock()
        response.__enter__.return_value.read.return_value = (
            b'{"choices":[{"message":{"content":"{}"}}]}'
        )
        with patch.object(sse.urllib.request, "urlopen", return_value=response) as open_request:
            for seed in (None, 0, 42):
                sse.call_vision_model(
                    "test", "https://example.invalid/v1", "model", Image.new("RGB", (8, 8)),
                    "locate", seed=seed,
                )
                body = json.loads(open_request.call_args.args[0].data)
                self.assertEqual(body["temperature"], 0.0)
                self.assertEqual("seed" in body, seed is not None)
                self.assertEqual(body.get("seed"), seed)

    def test_raw_evaluation_can_use_a_smaller_image(self) -> None:
        response = MagicMock()
        response.__enter__.return_value.read.return_value = (
            b'{"choices":[{"message":{"content":"{\\"x\\":500,\\"y\\":500}"}}]}'
        )
        sample = {
            "row_idx": 0, "image_url": "dummy", "data_source": "windows",
            "data_type": "icon", "instruction": "Save", "bbox": [0.4, 0.4, 0.6, 0.6],
        }
        with (
            patch.object(sse, "load_image", return_value=Image.new("RGB", (16, 8))),
            patch.object(sse.urllib.request, "urlopen", return_value=response) as open_request,
        ):
            result = sse.evaluate_sample(
                sample, "raw", "test", "https://example.invalid/v1", "model",
                0.26, Path("."), max_dim=8,
            )
        body = json.loads(open_request.call_args.args[0].data)
        image = body["messages"][1]["content"][1]
        png = base64.b64decode(image["image_url"]["url"].split(",", 1)[1])
        self.assertEqual(Image.open(io.BytesIO(png)).size, (8, 4))
        self.assertTrue(result["hit"])

    def test_parse_point_json_and_fenced(self) -> None:
        self.assertEqual(sse.parse_point('{"x": 500, "y": 250}'), (0.5, 0.25))
        self.assertEqual(
            sse.parse_point('```json\n{"x": 950, "y": 175}\n```'),
            (0.95, 0.175),
        )
        self.assertEqual(sse.parse_point("x=120, y=880"), (0.12, 0.88))
        self.assertEqual(sse.parse_point("center at (300, 400)"), (0.3, 0.4))
        self.assertEqual(sse.parse_point('{"x": 0.42, "y": 0.75}'), (0.42, 0.75))
        self.assertIsNone(sse.parse_point("no coordinates here"))

    def test_recovers_only_an_unambiguous_unlabelled_y(self) -> None:
        self.assertEqual(sse.parse_point('{"x": 711, 278}'), (0.711, 0.278))
        self.assertEqual(sse.parse_point('{"x": 254, y": 318}'), (0.254, 0.318))
        for reply in (
            '{"x":711,278,100}', '{"y":278,711}', '{"x":711,278} (100,200)',
            '{"x":711,"x":100,"y":278}', '{"x":711,"y":278} {"x":100,"y":200}',
            '{"x":711,"y":278,"point_2d":[100,200]}', '{"x":711,1001}',
            '{"x":true,"y":278}', '{"x":NaN,"y":278}',
        ):
            with self.subTest(reply=reply):
                self.assertIsNone(sse.parse_point(reply))

    def test_explicit_point_spaces_and_formats(self) -> None:
        parse = sse.parse_explicit_point
        size = (960, 540)
        self.assertEqual(parse('{"x":1,"y":1}', "normalized", size, "xy"), (1, 1))
        self.assertEqual(parse('{"x":1,"y":1}', "relative-1000", size, "xy"), (0.001, 0.001))
        self.assertEqual(parse('{"x":480,"y":135}', "pixel", size, "xy"), (0.5, 0.25))
        fenced = '```json\n[{"point_2d":[233,466]}]\n```'
        self.assertEqual(parse(fenced, "relative-1000", size, "point-2d"), (0.233, 0.466))
        for reply in ("(500,250)", "click(start_box='(500,250)')", "Action: click(start_box='[400,200,600,300]')"):
            self.assertEqual(parse(reply, "relative-1000", size, "start-box"), (0.5, 0.25))
        for reply in ('{"point_2d":[1001,2]}', '{"point_2d":[true,2]}', '{"point_2d":[NaN,2]}', '{"x":233,466}'):
            self.assertIsNone(parse(reply, "relative-1000", size, "point-2d"))
        self.assertIsNone(parse("click(start_box='[500,250)')", "relative-1000", size, "start-box"))

    def test_pixel_zoom_uses_the_transmitted_size_at_each_stage(self) -> None:
        sample = {
            "row_idx": 0, "image_url": "dummy", "data_source": "windows",
            "data_type": "text", "instruction": "Save", "bbox": [0.54, 0.54, 0.56, 0.56],
        }
        with (
            patch.object(sse, "load_image", return_value=Image.new("RGB", (400, 200))),
            patch.object(sse, "call_vision_model", side_effect=[
                ('{"x":50,"y":25}', 2, 1), ('{"x":70,"y":42}', 2, 1),
            ]) as request,
        ):
            result = sse.evaluate_sample(
                sample, "zoom_raw", "test", "https://example.invalid/v1", "model",
                0.25, Path("."), max_dim=100, coord_space="pixel", dump_replies=True,
            )
        self.assertEqual([r["image_size"] for r in result["replies"]], [(100, 50), (100, 64)])
        self.assertIn("100 by 64", request.call_args.kwargs["system_prompt"])
        self.assertIn("cropped image", request.call_args.args[4])
        self.assertTrue(result["hit"])

    def test_crop_and_remap_preserves_center(self) -> None:
        crop = sse.compute_crop_box(0.5, 0.5, 1000, 500, 0.4)
        self.assertEqual(crop, (300, 150, 700, 350))
        gx, gy = sse.map_crop_point(0.5, 0.5, crop, 1000, 500)
        self.assertAlmostEqual(gx, 0.5, places=6)
        self.assertAlmostEqual(gy, 0.5, places=6)

    def test_zoom_edge_margin_only_refines_a_valid_edge_point(self) -> None:
        sample = {
            "row_idx": 0, "image_url": "dummy", "data_source": "windows",
            "data_type": "icon", "instruction": "Save", "bbox": [0.0, 0.45, 0.1, 0.55],
        }
        for reply, attempts, hit in (
            ('{"point_2d":[40,500]}', True, True),
            ('{"point_2d":[500,500]}', False, False),
            ('{"point_2d":[-1,500]}', False, False),
        ):
            with (
                self.subTest(reply=reply),
                patch.object(sse, "load_image", return_value=Image.new("RGB", (400, 400))),
                patch.object(sse, "call_vision_model", side_effect=[
                    (reply, 2, 1), ('{"point_2d":[500,500]}', 2, 1),
                ]) as request,
            ):
                result = sse.evaluate_sample(
                    sample, "zoom_raw", "test", "https://example.invalid/v1", "model",
                    0.2, Path("."), coord_space="relative-1000", point_format="point-2d",
                    dump_replies=True, zoom_edge_margin=0.05,
                )
                self.assertEqual(request.call_count, 1 + attempts)
                self.assertEqual(len(result["replies"]), 1 + attempts)
                self.assertEqual(result["zoom_attempted"], attempts)
                self.assertEqual(result["hit"], hit)

    def test_zoom_edge_margin_rejects_other_modes_and_out_of_range_fractions(self) -> None:
        for mode, margin in (("raw", "0.05"), ("zoom_raw", "0.51"), ("zoom_raw", "nan")):
            with self.subTest(mode=mode, margin=margin), patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit) as caught:
                sse.main(["--mode", mode, "--zoom-edge-margin", margin])
            self.assertEqual(caught.exception.code, 2)

    def test_zoom_verification_refines_and_requeries_on_a_negative(self) -> None:
        sample = {
            "row_idx": 0, "image_url": "dummy", "data_source": "windows",
            "data_type": "icon", "instruction": "Save", "bbox": [0.54, 0.54, 0.56, 0.56],
        }
        with (
            patch.object(sse, "load_image", return_value=Image.new("RGB", (400, 400))),
            patch.object(sse, "call_vision_model", side_effect=[
                ('{"x":250,"y":250}', 2, 1), ('{"found":\tfalse}', 2, 1),
                ('{"x":500,"y":500}', 2, 1), ('```json\n{"found":true,"x":750,"y":750}\n```', 2, 1),
            ]) as request,
        ):
            result = sse.evaluate_sample(sample, "zoom_verify", "test", "https://example.invalid/v1",
                                         "model", 0.2, Path("."))
        self.assertEqual(request.call_count, 4)
        self.assertFalse(result["coarse_hit"])
        self.assertTrue(result["hit"])

    def test_only_zoom_verification_accepts_the_found_field(self) -> None:
        self.assertIsNone(sse.parse_point('{"found":true,"x":750,"y":750}'))
        for reply in (
            '{"found":true,"x":750,"y":750,"extra":0}',
            '{"found":false,"x":750,"y":750}',
            '{"found":1,"x":750,"y":750}',
            '{"found":false,"found":true,"x":750,"y":750}',
        ):
            with self.subTest(reply=reply):
                self.assertEqual(sse.parse_zoom_verification(reply), (None, None))

    def test_crop_clamps_near_edge(self) -> None:
        crop = sse.compute_crop_box(0.98, 0.02, 1000, 500, 0.4)
        self.assertEqual(crop, (600, 0, 1000, 200))
        gx, gy = sse.map_crop_point(1.0, 0.0, crop, 1000, 500)
        self.assertAlmostEqual(gx, 1.0, places=6)
        self.assertAlmostEqual(gy, 0.0, places=6)

    def test_point_in_bbox(self) -> None:
        bbox = [0.9, 0.1, 0.99, 0.2]
        self.assertTrue(sse.point_in_bbox((0.95, 0.15), bbox))
        self.assertFalse(sse.point_in_bbox((0.89, 0.15), bbox))
        self.assertFalse(sse.point_in_bbox(None, bbox))

    def test_overlay_coordinate_grid_preserves_size(self) -> None:
        img = Image.new("RGB", (320, 180), (40, 40, 40))
        gridded = sse.overlay_coordinate_grid(img)
        self.assertEqual(gridded.size, (320, 180))
        self.assertEqual(gridded.mode, "RGB")

    def test_tiled_zoom_maps_tiles_and_refines_a_nearby_alternative(self) -> None:
        image = Image.new("RGB", (3840, 1080))
        points = iter([(0.5, 0.5), None, (0.5, 0.5), (0.1, 0.5), (0.6, 0.5), (0.5, 0.5)])
        sizes = []

        def predict(im, _prompt):
            sizes.append(im.size)
            return next(points)

        def choose(board, _prompt):
            self.assertEqual(board.size, (792, 290))
            return '{"choice": 2}'

        coarse, final = sse.tiled_zoom(image, "target", 0.26, predict, choose)
        self.assertEqual(coarse, (0.5, 0.5))
        self.assertEqual(final, (1920.5 / 3840, 0.5))
        self.assertEqual(sizes, [(3840, 1080), *[(1455, 1080)] * 3, (1996, 562), (998, 280)])

    def test_tiled_zoom_rejects_a_distant_alternative(self) -> None:
        image = Image.new("RGB", (3840, 1080))
        points = iter([(0.1, 0.5), (0.25, 0.5), None, (0.75, 0.5), None])
        coarse, final = sse.tiled_zoom(
            image, "target", 0.26, lambda *_: next(points), lambda *_: '{"choice": 2}'
        )
        self.assertEqual(coarse, (0.1, 0.5))
        self.assertEqual(final, (1455 * 0.25 / 3840, 0.5))

    def test_tiled_zoom_respects_explicit_rejection_but_not_unparseable_reply(self) -> None:
        image = Image.new("RGB", (3840, 1080))
        fallback = ((3840 - 1455 + 1455 * 0.75) / 3840, 0.5)
        for reply, expected in [
            ('{"choice": 0}', None),
            ('```json\n{"choice": 0}\n```', None),
            ('{"choice": 0.9}', fallback),
            ('{"choice": 2.0}', fallback),
            ('{"choice": 0e1}', fallback),
            ('{"choice": "0"}', fallback),
            ('{"choice": false}', fallback),
            ('{"choice": 100}', fallback),
            ("invalid reply", fallback),
        ]:
            with self.subTest(reply=reply):
                points = iter([(0.1, 0.5), None, None, (0.75, 0.5), None])
                coarse, final = sse.tiled_zoom(
                    image, "target", 0.26, lambda *_: next(points), lambda *_: reply
                )
                self.assertEqual(coarse, (0.1, 0.5))
                self.assertEqual(final, expected)

    def test_summarize_results(self) -> None:
        rows = [
            {
                "row_idx": 0,
                "data_source": "windows",
                "data_type": "icon",
                "predicted": [0.5, 0.5],
                "hit": True,
                "latency_ms": 500.0,
                "prompt_tokens": 1000,
                "completion_tokens": 12,
            },
            {
                "row_idx": 1,
                "data_source": "windows",
                "data_type": "text",
                "predicted": None,
                "hit": False,
                "latency_ms": 700.0,
                "prompt_tokens": 1100,
                "completion_tokens": 14,
            },
        ]
        summary = sse.summarize_results(rows, "zoom", "test-model", "windows")
        self.assertEqual(summary["accuracy_pct"], 50.0)
        self.assertEqual(summary["by_type"]["icon"]["accuracy_pct"], 100.0)
        self.assertEqual(summary["by_type"]["text"]["accuracy_pct"], 0.0)
        self.assertEqual(summary["mean_latency_ms"], 600.0)
        self.assertEqual(summary["by_platform"]["windows"]["accuracy_pct"], 50.0)

    def test_screenspot_v2_aggregates_web_sources_without_changing_rows(self) -> None:
        labels = ["forum", "gitlab", "shop", "tool", "ios"]
        rows = [
            {"data_source": label, "data_type": "icon", "hit": label != "shop",
             "latency_ms": 1, "prompt_tokens": 1, "completion_tokens": 1}
            for label in labels
        ]
        summary = sse.summarize_results(rows, "raw", "model", "all")
        self.assertEqual(summary["by_platform"], {
            "ios": {"total": 1, "hits": 1, "accuracy_pct": 100.0},
            "web": {"total": 4, "hits": 3, "accuracy_pct": 75.0},
        })
        self.assertEqual([row["data_source"] for row in summary["results"]], labels)


if __name__ == "__main__":
    unittest.main()
