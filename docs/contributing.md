# Contributing

Install the Rust toolchain and development tools listed in [`mise.rust.toml`](../mise.rust.toml). Install Git, `jq` and a C compiler to build the bundled SQLite library.

```sh
MISE_ENV=rust mise run format
MISE_ENV=rust mise run lint
MISE_ENV=rust mise run deny
MISE_ENV=rust mise run test
```

Open a pull request against `main`. Use a Conventional Commit title. Both macOS and Ubuntu run the full Rust suite. See [CI and releases](ci.md).
