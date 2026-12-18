"""Where the bundled sidebar icon font lives for this user."""

import sys
from pathlib import Path

FILE_NAME = "HerdrSidebarIcons-Regular.ttf"


def installed_path():
    directory = "Library/Fonts" if sys.platform == "darwin" else ".local/share/fonts"
    return Path.home() / directory / FILE_NAME
