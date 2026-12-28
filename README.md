```text
  ▄▀█ █   ▄▀█ █▀▀ █▀▀ █▄ █ ▀█▀
  █▀█ █   █▀█ █▄█ ██▄ █ ▀█  █

  █▀█ █▀█ █▀▀ █ █ █▀▀ █▀ ▀█▀ █▀█ ▄▀█ ▀█▀ █ █▀█ █▄ █
  █▄█ █▀▄ █▄▄ █▀█ ██▄ ▄█  █  █▀▄ █▀█  █  █ █▄█ █ ▀█

  one Coordinator · many architects · workers in panes you can watch

     Coordinator ─┬─ Architect ─┬─ worker  (Claude)
                  │             └─ worker  (Codex)
                  └─ Architect ─── worker  (Claude)
```

# Agent Orchestration Kit

Website: [orch.combinaut.com](https://orch.combinaut.com)

Run a whole team of AI coding agents from one terminal. You give the Coordinator a goal, and follow the work in Herdr.

- Work on several changes at once. Each worker gets its own pane and Git worktree.
- See who needs an answer and respond from one to-do list.
- Follow pull requests and CI results without polling GitHub.
- Set limits on risky shell commands with the [Bash guard](docs/bash-guard.md).

<!-- rumdl-disable MD033 -->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/organigram-dark.svg">
  <img src="docs/assets/organigram-light.svg" alt="You direct the Coordinator, who routes work to one architect per initiative. Architects dispatch Claude, Codex, or Gemini workers, each in its own Herdr pane and worktree. The guard checks every shell command sent by agent hooks. Watchers report pull request updates, CI results, and worker events to the architect.">
</picture>
<!-- rumdl-enable MD033 -->

Which model gets the next task? The architect picks the best fit. Haiku is a Claude tier for well-defined, low-risk tasks. When two families are equally suited, the one with less weekly usage gets the work. [See how model selection works](docs/models.md).

## Quick start

### 1. Install or update

```sh
curl -fsSL https://orch.combinaut.com/install | bash
```

Run the same line to update or resume setup. To remove the kit, run `orch uninstall`. If you migrated from the shell and Python kit, keep the old checkout for existing sessions. Its default location is `~/.claude/ai-agent-orchestration`. Uninstall offers to restore the old kit if setup saved the originals.

### 2. Set up

In the [setup wizard](docs/installer.md#2-set-up), select your AI tools, review the plan and apply it. Restart your terminal and Herdr if prompted. The [installation guide](docs/installer.md) covers setup checks.

![Setup model picker with Claude Opus 5.6 selected as the default](docs/assets/screens/setup.png)

### 3. Start working

Press Enter at the end of setup to start. To start later, run this from your terminal or a Herdr pane.

```sh
orch start
```

Herdr opens with Claude Code running `/coordinate`. If the Coordinator is already running, Herdr focuses it. If asked to sign in, run `claude auth login` and retry.

To start manually, run `herdr`, launch `claude` in a pane and enter `/coordinate` at the Claude Code prompt.

Tell the [Coordinator](skills/coordinate/SKILL.md) what you want to accomplish. For example:

```text
Find out why the checkout test fails and have a second agent review the fix.
```

The Coordinator hands each new goal to an architect. The architect opens in its own Herdr workspace
and starts workers that appear under it in the sidebar.

**?** waiting for you · spinner: working · **✓** done

![Herdr sidebar with groups of agents beside the Coordinator’s checkout test prompt](docs/assets/screens/herdr-sidebar.png)

## Working with architects

- Talk only to the Coordinator or an architect. You can watch worker panes while their architect starts, briefs and answers the workers.
- Each goal has an architect in its own Herdr workspace. Talk to it directly in its pane or through the Coordinator.
- The architect plans the work, starts workers, arranges an independent review by another AI family when available, and opens pull requests as needed.
- The architect asks before expanding scope or merging a named PR. Pushes and PRs can proceed when your request already authorizes them.
- Questions from architects also appear in the to-do list. Press **prefix+t** in Herdr to open it.
- The architect keeps an initiative page and writes a handoff so a fresh session can pick up where it left off.

See the [architecture guide](docs/architecture.md) for more on architect roles and handoffs.

## To-do list

Questions for you appear in the [to-do list](docs/todo.md). Press **prefix+t** in Herdr to open it, select a question and press **a** to answer.

![To-do list with a queued answer](docs/assets/screens/todo.png)

## Settings

Press **prefix+shift+s** in Herdr to open settings. Use **↑/↓** to select a page, **→** or **Enter** to focus it, and **←** to return to the list. **Tab** switches focus between the list and the page. Press **a** to apply all pending changes.

Under **Sidebar**, open **Order & colours** to move an architect with **Shift+↑/↓** or choose from 16 colours with **c**. Use **Rows**, **Marks & timing**, and **Theme & tab bar** for the rest of the sidebar display options.

![Herdr sidebar settings for architect order and group colours](docs/assets/screens/sidebar-settings.png)

In **Status line**, press **Space** to toggle a block or **Shift+↑/↓** to move it in the preview.

![Status line editor and preview](docs/assets/screens/status-line-settings.png)

In **Panels**, press **Space** to toggle a popup or warning.

![Panel settings for to-do items, usage and updates](docs/assets/screens/settings.png)

In **Doctor**, inspect health checks, preview fixes with **Enter**, and request AI advice with **i**.

The status line sits below the Claude Code composer and its context indicator changes colour as the window fills.

![Claude Code session with the orch status line below the composer](docs/assets/screens/status-line.png)

See [settings](docs/settings.md) for named pages and editing keys.

## Track AI usage

Press **prefix+shift+u** in Herdr to compare [remaining quotas and reset times](docs/usage.md) across enabled providers.

![AI usage by provider](docs/assets/screens/ai-usage.png)

If a provider is likely to run out, the quota warning offers to switch new workers to another provider until the reset.

![Quota warning with a suggested provider switch](docs/assets/screens/usage-warning.png)

## Update orch

In [Settings](#settings), open **Update** to check for a release and read its notes. Press **u** to install an available update. When the update popup opens automatically, press **r** to set a reminder.

![Updater with release notes and reminder options](docs/assets/screens/updater.png)

## Guides

- [Installation and setup](docs/installer.md), [AI usage](docs/usage.md) and [the screen gallery](docs/screens.md)
- [Settings](docs/settings.md), [Bash guard](docs/bash-guard.md) and [watchers](docs/watchers.md)
- [Updating](docs/updater.md), [CI and releases](docs/ci.md) and [contributing](docs/contributing.md)
- [Architecture and component guides](docs/architecture.md)
