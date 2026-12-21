# Guard parity

Run `mise -E rust run test` under a heavy slot. The policy table runs in a single Rust process. The random comparison sends one batch of 256 commands to Python. The live checks exercise the executable in a temporary home with real Git and hook JSON.

Regenerate `cases.json.gz` with `python3 tests/guard/record.py` under a heavy slot after changing the Python tests or hook. This runs the fixture setup and policy table from `guard-bash.test.py`, plus the agy event and reply cases. The recorder checks each Python verdict before saving it. Inspect the JSON with `gzip -dc tests/guard/cases.json.gz | python3 -m json.tool`.

The first array contains command rows, denial reasons, files, Git query results and directories. Each row contains a case name, command, working directory and reason index. An empty reason means silent success. A null file denotes a nonregular file. The second array contains agy events with expected decisions and shared guard replies with expected decisions. The fixture roots are /fixture and /agy.

The installed hooks keep using Python. For a single comparison, pipe the Bash event to `orch guard` or the agy event to `orch guard --agy`. Commands in these events are inspected as data.
