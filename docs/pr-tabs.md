# Orch Tabs

The Chrome extension groups PR tabs and can open views for repositories on the machine. Set up an authenticated GitHub CLI, then run `orch setup` with a Chrome profile present to register the native host.

Open `chrome://extensions`, enable Developer mode and load `chrome/pr-tabs/extension` from the kit checkout as an unpacked extension. `orch setup --print-repo-path` prints the checkout path. Reload the extension after updating the kit.

Configure repository choices in `[pr_tabs]` in the [global settings](settings.md). The extension uses the local GitHub CLI through the native host.
