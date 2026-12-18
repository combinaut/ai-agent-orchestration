"""Install the bundled agent glyphs for this user."""

import filecmp
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "coordinator/watchers"))

import icon_font  # noqa: E402


def install():
    source = Path(__file__).parent / "agents-plugin/font" / icon_font.FILE_NAME
    target = icon_font.installed_path()
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.is_symlink() or (target.exists() and not target.is_file()):
        raise ValueError(
            f"Refusing to install font over a symlink or special file: {target}"
        )
    if not target.exists() or not filecmp.cmp(source, target, shallow=False):
        shutil.copyfile(source, target)


if __name__ == "__main__":
    install()
