# Guard parity

Run `mise -E rust run test` under a heavy slot. The policy table runs in a single Rust process. The differential test checks 256 reproducible commands against saved decisions. The live checks exercise the executable in a temporary home with real Git and hook JSON.

Inspect the compressed policy table with `gzip -dc tests/guard/cases.json.gz | jq .`.

The first array contains command rows, denial reasons, files, Git query results and directories. Each row contains a case name, command, working directory and reason index. An empty reason means silent success. A null file denotes a nonregular file. The second array contains agy events with expected decisions and shared guard replies with expected decisions. The fixture roots are /fixture and /agy.

For a single comparison, pipe the Bash event to `orch guard` or the agy event to `orch guard --agy`. Commands in these events are inspected as data.
