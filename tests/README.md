# Rust integration tests

Run `heavy-slot take orch-tests -- mise -E rust run test` from the checkout. Tests use temporary homes and stubbed service managers. Setup fixtures read the committed Git tree. Commit changes to install inputs before checking setup parity.

Use `mise -E rust run format` and `mise -E rust run lint` under the same slot discipline. See [guard fixtures](guard/README.md) for policy data.
