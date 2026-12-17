#!/usr/bin/env python3
import io
import sys
import unittest
from pathlib import Path

from PIL import Image

WAA_DIR = Path(__file__).resolve().parents[2] / "benchmarks" / "waa"
if str(WAA_DIR) not in sys.path:
    sys.path.insert(0, str(WAA_DIR))

import compuse_agent as waa


class CompuseWaaAgentTests(unittest.TestCase):
    def test_prune_a11y_tree_filters_passwords_and_normalizes(self) -> None:
        xml = (
            '<Window Name="Settings">'
            '<Button Name="Save" screencoord="(900, 500, 100, 40)" />'
            '<Edit Name="Password" IsPassword="true" screencoord="(100, 100, 200, 30)" />'
            '<Button Name="Hidden" IsOffscreen="true" screencoord="(10, 10, 50, 20)" />'
            '</Window>'
        )
        lines = waa.prune_a11y_tree(xml, 1000, 1000)
        self.assertEqual(len(lines), 1)
        self.assertIn('button "Save" center=(950,520)', lines[0])

    def test_action_json_to_pyautogui(self) -> None:
        self.assertEqual(
            waa.action_json_to_pyautogui({"action": "click", "x": 500, "y": 250}, 1920, 1080),
            ["pyautogui.click(960, 270)"],
        )
        self.assertEqual(
            waa.action_json_to_pyautogui({"action": "type", "text": "hello", "enter": True}, 1920, 1080),
            ["pyautogui.write('hello', interval=0.02)", "pyautogui.press('enter')"],
        )
        self.assertEqual(
            waa.action_json_to_pyautogui({"action": "hotkey", "keys": ["ctrl", "s"]}, 1920, 1080),
            ["pyautogui.hotkey('ctrl', 's')"],
        )
        self.assertEqual(
            waa.action_json_to_pyautogui({"action": "done"}, 1920, 1080),
            ["DONE"],
        )

    def test_predict_detects_stuck_frame(self) -> None:
        buf = io.BytesIO()
        Image.new("RGB", (100, 100), (10, 20, 30)).save(buf, format="PNG")
        png = buf.getvalue()

        seen_prompts: list[str] = []

        class StubAgent(waa.CompuseWaaAgent):
            def _call_model(self, user_text: str, image_data_url: str) -> str:
                seen_prompts.append(user_text)
                return '{"action": "click", "x": 500, "y": 500}'

        agent = StubAgent(api_key="test")
        _, actions1 = agent.predict("click ok", {"screenshot": png})
        _, actions2 = agent.predict("click ok", {"screenshot": png})
        self.assertEqual(actions1, ["pyautogui.click(50, 50)"])
        self.assertEqual(actions2, ["pyautogui.click(50, 50)"])
        self.assertNotIn("WARNING:", seen_prompts[0])
        self.assertIn("WARNING:", seen_prompts[1])
        agent.reset()
        self.assertEqual(agent.history, [])
        self.assertEqual(agent.stuck_count, 0)

    def test_prune_a11y_tree_supports_pywinauto_screencoord_and_size(self) -> None:
        xml = (
            '<desktop xmlns:st="uri:deskat:state.at-spi.gnome.org" '
            'xmlns:cp="uri:deskat:component.at-spi.gnome.org">'
            '<button name="Start Timer" st:enabled="true" st:visible="true" '
            'cp:screencoord="(600, 400)" cp:size="(80, 40)" />'
            '<button name="Invisible" st:enabled="true" st:visible="false" '
            'cp:screencoord="(100, 100)" cp:size="(80, 40)" />'
            '</desktop>'
        )
        lines = waa.prune_a11y_tree(xml, 1280, 800)
        self.assertEqual(len(lines), 1)
        self.assertIn('button "Start Timer" center=(500,525)', lines[0])

    def test_click_type_and_zoom_click(self) -> None:
        cmds = waa.action_json_to_pyautogui(
            {"action": "click_type", "x": 500, "y": 500, "text": "hello", "clear": True, "enter": True},
            1000,
            1000,
        )
        self.assertEqual(
            cmds,
            [
                "pyautogui.click(500, 500)",
                "pyautogui.hotkey('ctrl', 'a')",
                "pyautogui.press('backspace')",
                "pyautogui.write('hello', interval=0.02)",
                "pyautogui.press('enter')",
            ],
        )

        buf = io.BytesIO()
        Image.new("RGB", (1280, 800), (40, 40, 40)).save(buf, format="PNG")
        png = buf.getvalue()
        calls: list[str] = []

        class ZoomStub(waa.CompuseWaaAgent):
            def _call_model(self, user_text: str, image_data_url: str) -> str:
                calls.append(user_text)
                if len(calls) == 1:
                    return '{"thought": "tiny icon", "action": "zoom_click", "x": 200, "y": 100}'
                return '{"action": "click", "x": 205, "y": 102}'

        agent = ZoomStub(api_key="test")
        _, actions = agent.predict("click icon", {"screenshot": png})
        self.assertEqual(len(calls), 2)
        self.assertIn("3x zoomed crop", calls[1])
        self.assertEqual(actions, ["pyautogui.click(262, 82)"])


if __name__ == "__main__":
    unittest.main()
