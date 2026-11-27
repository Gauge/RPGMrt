"""Synthetic checks for the fake translator used by the explorer."""
from pathlib import Path
import os
import re
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from boot_check_support import ExplorerMarker, isolated


class ExplorerMarkerTest(unittest.TestCase):
    @unittest.skipUnless(sys.platform.startswith("linux"), "Linux namespace wrapper")
    def test_isolation_uses_the_private_runtime_without_desktop_display_variables(self):
        command = isolated(["true"])
        shell = command[command.index("-c") + 1]
        result = subprocess.run(
            ["sh", "-c", "mount() { :; }; mkdir() { :; }; " + shell, "sh", "env"],
            env=dict(PATH=os.defpath, DISPLAY=":42", WAYLAND_DISPLAY="desktop", WAYLAND_SOCKET="41"),
            capture_output=True,
            check=True,
            text=True,
        )
        environment = dict(line.split("=", 1) for line in result.stdout.splitlines())
        for name in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"):
            self.assertNotIn(name, environment)
        self.assertEqual(environment["XDG_RUNTIME_DIR"], "/tmp/rpgmrt-runtime")
        self.assertEqual(environment["PULSE_SERVER"], "unix:/dev/null")
        self.assertEqual(environment["PIPEWIRE_REMOTE"], "/dev/null")
        self.assertEqual(environment["ALSA_CONFIG_PATH"], "/dev/null")

    def test_marker_replaces_prose_but_keeps_placeholders_and_lines(self):
        marker = ExplorerMarker.__new__(ExplorerMarker)
        source = "§1§The lantern is lit.§2§\n\n庭にある扉が開いた。"
        answer = marker.marker(source, "")
        self.assertRegex(answer, r"^§1§⟦EN⟧[A-P]+§2§\n\n⟦EN⟧[A-P]+$")
        self.assertEqual(answer, marker.marker(source, ""))
        self.assertNotEqual(*re.findall(r"⟦EN⟧[A-P]+", answer))

    def test_short_labels_keep_an_id_at_most_one_over_the_source(self):
        marker = ExplorerMarker.__new__(ExplorerMarker)
        self.assertRegex(marker.marker("HP", ""), r"^⟦EN⟧[A-P]{3}$")
        self.assertRegex(marker.marker("§1§Lv§2§ 12", ""), r"^§1§⟦EN⟧[A-P]{3}§2§ 12$")
        self.assertRegex(marker.marker("Atk", ""), r"^⟦EN⟧[A-P]{4}$")
        self.assertRegex(marker.marker("검", ""), r"^⟦EN⟧[A-P]{2}$")
        self.assertRegex(marker.marker("Gold", ""), r"^⟦EN⟧[A-P]{12}$")
        self.assertNotEqual(marker.marker("HP", ""), marker.marker("MP", ""))
        marker.expansion = 40
        # Expansion keeps the same ID and still pads to the full stress size.
        self.assertRegex(marker.marker("HP", ""), r"^⟦EN⟧[A-P]{3} [ QVXKZJ]+$")
        self.assertEqual(len(marker.marker("HP", "")), 23)

    def test_marker_preserves_raw_retry_codes_and_digits(self):
        marker = ExplorerMarker.__new__(ExplorerMarker)
        answer = marker.marker(
            r"\C[2]Collect 10 bottles.\C[0]",
            "It contains these control codes: \\C[2], then \\C[0].\n",
        )
        self.assertRegex(answer, r"^\\C\[2\]⟦EN⟧[A-P]+ 10 ⟦EN⟧[A-P]+\\C\[0\]$")

    def test_expansion_preserves_identity_and_increases_length(self):
        marker = ExplorerMarker.__new__(ExplorerMarker)
        source = "§1§A description long enough to exceed the marker.\nGo 42§2§"
        regular = marker.marker(source, "")
        marker.expansion = 40
        expanded = marker.marker(source, "")
        self.assertEqual(re.findall(r"⟦EN⟧[A-P]+", regular), re.findall(r"⟦EN⟧[A-P]+", expanded))
        self.assertRegex(expanded, r"^§1§.*\n.* 42§2§$")
        self.assertRegex(expanded.splitlines()[0], r"^§1§⟦EN⟧[A-P]{12}(?: [QVXKZJ]+)+$")
        self.assertGreaterEqual(len(expanded.splitlines()[0]) - 3, 65)
        self.assertGreaterEqual(len(expanded.splitlines()[1]) - 6, 23)


if __name__ == "__main__":
    unittest.main()
