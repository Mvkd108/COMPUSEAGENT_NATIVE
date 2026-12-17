import importlib.util
import io
import pathlib
import unittest

from PIL import Image

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "osworld_compuse_agent",
    REPO_ROOT / "benchmarks" / "osworld" / "compuse_agent.py",
)
assert SPEC is not None and SPEC.loader is not None
osworld = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(osworld)


class CompuseOSWorldAgentTests(unittest.TestCase):
    def test_prunes_atspi_and_skips_passwords(self) -> None:
        xml = (
            '<desktop>'
            '<password-text name="Secret" screencoord="(10, 20)" size="(100, 30)" showing="true"/>'
            '<push-button name="Save" screencoord="(100, 200)" size="(80, 40)" showing="true"/>'
            '<push-button name="Hidden" screencoord="(10, 10)" size="(50, 20)" showing="false"/>'
            '</desktop>'
        )
        lines = osworld.prune_atspi_tree(xml, 1000, 1000)
        self.assertEqual(len(lines), 1)
        self.assertIn('push-button "Save"', lines[0])
        self.assertIn("center=(140,220)", lines[0])

    def test_action_translation_and_stuck_warning(self) -> None:
        buf = io.BytesIO()
        Image.new("RGB", (1920, 1080), (15, 30, 45)).save(buf, format="PNG")
        png = buf.getvalue()
        prompts: list[str] = []
        test_case = self

        class StubAgent(osworld.CompuseOSWorldAgent):
            def _call_model(self, user_text: str, image_data_url: str) -> str:
                prompts.append(user_text)
                test_case.assertTrue(image_data_url.startswith("data:image/png;base64,"))
                return '{"action": "click", "x": 500, "y": 500}'

        agent = StubAgent()
        _, actions1 = agent.predict("Open terminal", {"screenshot": png, "accessibility_tree": ""})
        self.assertEqual(actions1, ["pyautogui.click(960, 540)"])
        _, actions2 = agent.predict("Open terminal", {"screenshot": png, "accessibility_tree": ""})
        self.assertEqual(actions2, ["pyautogui.click(960, 540)"])
        self.assertIn("WARNING: The screen did not change", prompts[1])


if __name__ == "__main__":
    unittest.main()
