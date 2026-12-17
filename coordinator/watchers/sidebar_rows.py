"""Herdr row tokens shared by the panel and the settings preview."""

from sidebar_states import mark

SWATCHES = {
    "Blue": "#4889d4",
    "Violet": "#a56bdb",
    "Ochre": "#b27b36",
    "Green": "#569737",
    "Pink": "#d45191",
    "Indigo": "#747cdb",
    "Cyan": "#318fa8",
    "Teal": "#23867e",
}
VENDORS = "claude codex opencode omp cline mastracode kimi kilo maki pi hermes cursor copilot deepseek gemini gpt qwen".split()
TOKEN_LIMIT = 80
GLYPHS = {name: chr(0xE1A0 + index) for index, name in enumerate(VENDORS)}
GLYPHS["agy"] = "\ue1b2"
OPTIONS = {
    "label": ("Row label", ("Name", "Tab", "Both")),
    "icons": ("Vendor icons", ("Font", "Text", "Off")),
    "indent": ("Worker indent", (2, 4, 0)),
    "bands": ("Group colours", (True, False)),
    "headers": ("Group headings", (False, True)),
    "gap": ("Group spacing", (True, False)),
    "tree": ("Worktree branches", (True, False)),
    "trim": ("Short names", (True, False)),
    "marks": ("State marks", (True, False)),
    "animate": ("Animate work", (True, False)),
    "hold_done": ("Done tick", ("until seen", 6, 30, 0)),
    "hold_question": ("Keep question until work resumes", (True, False)),
    "grace": ("Idle grace (seconds)", (2.5, 0, 1, 5)),
    "fresh": ("Fresh for (minutes)", (15, 30, 60, 0, 5)),
    "stale": ("Fade after (minutes)", (480, 720, 1440, 90, 120, 240)),
    "palette": ("Panel background", ("Plum", "Herdr", "Slate")),
    "theme": ("Appearance", ("System", "Light", "Dark")),
    "path": ("Tab bar path", ("Compact", "Full", "Off")),
    "branch": ("Tab bar branch", (True, False)),
    "extras": ("Tab bar to-do and pane tokens", (True, False)),
}


def settings(values):
    return {
        key: values[key] if values.get(key) in choices else choices[0]
        for key, (_, choices) in OPTIONS.items()
    }


def swatch(groups, owner):
    names = list(SWATCHES)
    index = groups.order.index(owner) if owner in groups.order else -1
    chosen = groups.colors.get(owner)
    return chosen if chosen in SWATCHES else names[index % len(names)]


def icon(agent, choice):
    vendor = (agent.get("agent") or "").lower().split("-")[0]
    if not vendor or choice == "Off":
        return ""
    if choice == "Font":
        vendor = "gpt" if vendor == "codex" else vendor
        if vendor in GLYPHS:
            return GLYPHS[vendor]
    return vendor[:3].title()


def session_title(agent, tab, pane, workspace):
    role = agent.get("tokens", {}).get("role")
    if role == "worker":
        return None
    terminal = agent.get("terminal_title_stripped") or agent.get("terminal_title")
    label = tab if tab and not tab.isdecimal() else None
    for title in (terminal, label, pane, agent.get("name"), workspace):
        if title and (
            title == "Coordinator" or title.startswith(("Architect::", "PR::"))
        ):
            return title
    if role in ("architect", "coordinator"):
        return terminal or label or pane
    return None


def row_name(agent, workspace, tab, options, session=None):
    name = (
        session
        or agent.get("name")
        or agent.get("title")
        or agent.get("terminal_title_stripped")
        or workspace
    )
    if options["trim"]:
        name = (
            name.removeprefix("Worker::").removeprefix(workspace + " - ") or workspace
        )
    if tab and options["label"] == "Tab":
        return tab
    if tab and options["label"] == "Both" and tab != name:
        return f"{tab} · {name}"
    return name


def tokens(agent, groups, tab, status, now, options, first=False, gap=False, pane=None):
    key = agent["workspace_id"]
    owner = groups.owners.get(key, key)
    colour = swatch(groups, owner)
    indent = " " * options["indent"] if owner != key else ""
    if options["tree"] and key in groups.worktrees:
        indent += "└─ "
    band = ("█" if owner == key else "│") if options["bands"] else ""
    workspace = groups.labels[key]
    session = session_title(agent, tab, pane, workspace) if key == owner else None
    label = row_name(agent, workspace, tab, options, session)
    title = " ".join(filter(None, [mark(status, now, options), label]))
    return {
        "side_gap": "⠀" if gap and options["gap"] else None,
        "side_group": groups.labels[owner][:TOKEN_LIMIT]
        if first and options["headers"]
        else None,
        "side_" + colour.lower(): band + indent + "\u200b" if band or indent else None,
        "side_icon": icon(agent, options["icons"]) or None,
        "side_" + status: title[:TOKEN_LIMIT],
    }
