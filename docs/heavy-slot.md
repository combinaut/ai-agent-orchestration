# Heavy jobs

Use `orch slot` for work that shares machine capacity, such as builds, tests and browser runs. `heavy_slots.max` sets the number of jobs the machine admits. Its default is four. The pool reclaims records for jobs that have exited.

```sh
orch slot list
orch slot count
orch slot take kit-tests -- cargo test --locked
```

`orch slot take` waits for a free slot and releases it when the command exits. Use `orch slot stop` for a job you own.
