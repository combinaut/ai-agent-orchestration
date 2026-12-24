# Explore orch

Start with the setup wizard, then use the settings panel to choose which popups and shortcuts to enable.

![Setup showing completed answers and the next model question](assets/screens/setup.png)

Open **Order & colours** under **Sidebar** to order architects and choose group colours. Each group shows its worker count.

![Sidebar settings showing architect order and worker counts](assets/screens/sidebar-settings.png)

![Settings for to-do, usage and update popups](assets/screens/settings.png)

## Manage work

Type your request in the Coordinator pane. In Herdr 0.9.5 or later, each colour band in **Agents** groups an architect with its [workers](workers.md). An orange **?** means an agent is waiting for input, a gold spinner means work is in progress, and a green **✓** means it’s done. Idle workers fade while they wait.

![Herdr sidebar with four groups of agents beside the Coordinator’s checkout test prompt](assets/screens/herdr-sidebar.png)

Answer questions from architects or set reminders. The updater lists available changes and lets you install them or defer the update.

![To-do list with questions and a queued answer](assets/screens/todo.png)

![Updater showing release changes, model and tool updates, and reminder controls](assets/screens/updater.png)

## Track AI usage

Check how much quota remains. If a provider is likely to run out, the warning offers to switch new workers until the reset.

![AI usage with remaining quotas and reset times for three providers](assets/screens/ai-usage.png)

![Warning with a suggestion to switch new workers to Codex](assets/screens/usage-warning.png)

## Customize the status line

Select **Status line** in the settings list and press **Enter**. Press **Space** to toggle a block or **Shift+↑/↓** to move it. The preview shows the selected blocks in order.

![Status line editor with block choices, ordering controls and a coloured preview](assets/screens/status-line-settings.png)

The status line sits below the Claude Code composer, showing the model, remaining context, repository, branch, and provider usage. The context indicator changes colour as the window fills.

![Claude Code chat and composer with the orch status line below it](assets/screens/status-line.png)

## Regenerate the gallery

Use Node.js 24 with npm, Git, mise and JetBrainsMonoNL Nerd Font Mono.
Set `SCREEN_FONTS` to the directory containing `JetBrainsMonoNLNerdFontMono-Regular.ttf` and `JetBrainsMonoNLNerdFontMono-Bold.ttf` if they are outside `~/Library/Fonts`.
Install `oxipng` for compression.

From the repository root, run the following command after checking machine capacity.

```sh
heavy-slot take orch-screens -- env MISE_ENV=rust mise run screens
```

The task builds orch and captures nine 2400 × 1440 PNGs in `docs/assets/screens/`.
The Herdr sidebar image is a separate capture from an isolated Herdr session with demo agents and a simulated Coordinator composer.
It runs orch in a temporary home with simulated tools and a local Git source.
Set `SCREEN_MANIFEST` to the path of the selected checkout’s `Cargo.toml` and `CARGO_TARGET_DIR` to a local build directory when using another checkout.
Set `SCREEN_ONLY=settings`, `SCREEN_ONLY=sidebar-settings` or `SCREEN_ONLY=status-line-settings` to regenerate one Settings image.
Use `SCREEN_ONLY=setup` for the questions, `SCREEN_ONLY=setup-plan` for the plan or `SCREEN_ONLY=setup-done` for the completion screen.
The setup screen reports the host platform and Git version. Times reflect the capture clock.
If a screen times out, check its last terminal output against the expected text in [capture.cjs](assets/screens/capture.cjs).
