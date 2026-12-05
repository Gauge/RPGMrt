#!/usr/bin/env python3
"""Point the download page at the newest release.

Reads GitHub's "latest release" JSON on stdin and rewrites the page named on
the command line: direct download links, the version and the download size.
"""
import json
import re
import sys

PACKAGES = {"windows": "-windows-x86_64.zip", "linux": "-linux-x86_64.tar.gz"}


def fill(page, release):
    version = release["tag_name"].removeprefix("v")
    facts = {}
    for system, suffix in PACKAGES.items():
        name = f"rpgt-{version}{suffix}"
        matches = [asset for asset in release["assets"] if asset["name"] == name]
        if len(matches) != 1:
            raise ValueError(f"the latest release must include exactly one {name}")
        asset = matches[0]
        facts[system] = f"Free, version {version}, {round(asset['size'] / 1e6)} MB"
        page, links = re.subn(
            rf'(data-os="{system}"[^>]*? href=")[^"]*',
            lambda m: m[1] + asset["browser_download_url"],
            page,
        )
        if not links:
            raise ValueError(f"the page has no {system} download link")
    page, found = re.subn(
        r'data-release="windows">[^<]*',
        f'data-linux="{facts["linux"]}">{facts["windows"]}',
        page,
    )
    if found != 1:
        raise ValueError("the page has no release details line")
    return page


if __name__ == "__main__":
    path = sys.argv[1]
    with open(path, encoding="utf-8") as file:
        filled = fill(file.read(), json.load(sys.stdin))
    with open(path, "w", encoding="utf-8") as file:
        file.write(filled)
