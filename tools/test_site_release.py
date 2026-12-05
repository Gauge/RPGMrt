import unittest
from pathlib import Path

from site_release import PACKAGES, fill


class DownloadPage(unittest.TestCase):
    def setUp(self):
        self.page = (Path(__file__).resolve().parent.parent / "site" / "index.html").read_text(
            encoding="utf-8"
        )

    @staticmethod
    def latest(program, version):
        return {
            "tag_name": f"v{version}",
            "assets": [
                {
                    "name": f"{program}-{version}{suffix}",
                    "size": 42_000_000,
                    "browser_download_url": f"https://example.invalid/{program}-{version}{suffix}",
                }
                for suffix in PACKAGES.values()
            ],
        }

    def test_old_latest_cannot_update_the_new_download_page(self):
        with self.assertRaises(ValueError):
            fill(self.page, self.latest("rpgmrt", "2.0.1"))

    def test_both_new_downloads_are_linked(self):
        rendered = fill(self.page, self.latest("rpgt", "3.0.0"))
        for suffix in PACKAGES.values():
            self.assertIn(f"https://example.invalid/rpgt-3.0.0{suffix}", rendered)
        self.assertIn("Free, version 3.0.0, 42 MB", rendered)
