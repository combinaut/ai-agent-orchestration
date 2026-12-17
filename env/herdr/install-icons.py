"""Install the bundled agent glyphs for this user."""

import shutil
import sys
from pathlib import Path


def install():
    source = Path(__file__).parent / "agents-plugin/font/HerdrAgentIconsMax-Regular.ttf"
    directory = "Library/Fonts" if sys.platform == "darwin" else ".local/share/fonts"
    target = Path.home() / directory / source.name
    target.parent.mkdir(parents=True, exist_ok=True)
    if not target.exists() or target.read_bytes() != source.read_bytes():
        if target.is_symlink():
            raise ValueError(f"Refusing to overwrite font symlink {target}")
        shutil.copyfile(source, target)


if __name__ == "__main__":
    install()
