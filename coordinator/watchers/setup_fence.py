"""Writer fence shared by setup and undo."""

import os
import sys
from pathlib import Path


def check_writable():
    root = Path(os.environ.get("ORCH_HOME") or Path.home() / ".orch")
    journal = root / "setup/journal"
    if (journal / "services").is_file() and not (journal / "complete").is_file():
        print("Orchestration data is moving. Finish setup or undo.", file=sys.stderr)
        raise SystemExit(os.EX_CANTCREAT)
