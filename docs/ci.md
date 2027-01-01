# CI and releases

CI runs on macOS and Linux for pull requests, main-branch pushes and manual dispatches. Lint jobs on both platforms check formatting, Rust lint rules, Clippy with warnings denied, dependency advisories and licenses, and run [lint.sh](../.github/scripts/lint.sh) for ShellCheck, shfmt, rumdl, offline link checks with Lychee and a test render of the Homebrew formula (macOS also requires `brew style`). Test jobs run `cargo-nextest` (one Linux job with doctests and the tests of the `remote` feature, and three hash-partitioned macOS jobs), plus live Herdr integration tests on both platforms and checks of the Chromium extension and the remote web app when their inputs change. Both committed builds, `chrome/pr-tabs/extension` and `web/remote/dist`, must match their sources. The committed web app also runs in WebKit and Chromium under the Content Security Policy of the server. The third macOS partition builds and stages the Apple silicon release on macOS 15, checks its version and opens a watcher database. Merge Gate requires every active job to succeed. The workflow caches Cargo downloads and compiled targets.

Release Please opens a release PR that updates the Cargo version, lockfile and changelog. Merging the release PR creates a draft. The build matrix runs on Apple silicon Macs and native ARM64 and x86_64 Linux hosts. Each build runs `orch --version` against the release tag before staging the asset. Publishing waits for all three verified binaries and checksums.

Each binary is named `orch-<Rust target>`. Each checksum file is named `orch-<Rust target>.sha256` and contains the lowercase SHA-256 hex digest, two spaces and the binary filename. The direct installer and updater read the first field.

The Homebrew job opens a formula update PR in `combinaut/homebrew-tap`. It needs `HOMEBREW_TAP_TOKEN` with contents and pull-request write access to that repository. With the secret absent, the job records that it skipped the tap update. The formula becomes available after the tap PR lands.

If a build or upload fails, the release remains a draft. Re-run the failed jobs in the original run to finish publishing that draft.

The **Publish site** workflow builds the project page, the docs and both installers when `site/`, `docs/` or `get.sh` change, and deploys from `main` only. To build locally, put mdBook 0.5.4 and Lychee on your `PATH`, run `sh site/build.sh _site` with a new output folder, then serve it from its root.
