"""Herdr row tokens shared by the panel and the settings preview."""

from sidebar_states import mark

SWATCHES = {
    "Blue": "#4889d4",
    "Violet": "#a56bdb",
    "Ochre": "#b27b36",
    "Green": "#569737",
    "Pink": "#c831c8",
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
    "bands": ("Group colours", (True, False)),
    "headers": ("Group headings", (False, True)),
    "gap": ("Group spacing", (True, False)),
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
    terminal = agent.get("terminal_title_stripped") or agent.get("terminal_title")
    label = tab if tab and not tab.isdecimal() else None
    for title in (terminal, label, pane, agent.get("name"), workspace):
        if title and (
            title == "Coordinator" or title.startswith(("Architect::", "PR::"))
        ):
            return title
    if role in ("architect", "coordinator"):
        return terminal or label or pane or agent.get("name")
    return worker_title(agent, tab, pane)


def worker_title(agent, tab, pane):
    title = agent.get("terminal_title_stripped") or agent.get("terminal_title")
    if title and title.startswith("Architect::"):
        title = None
    label = tab if tab and not tab.isdecimal() else None
    return agent.get("title") or title or label or pane or agent.get("name")


def row_name(name, workspace, tab, options):
    name = name or workspace
    if options["trim"]:
        name = (
            name.removeprefix("Worker::").removeprefix(workspace + " - ") or workspace
        )
    if tab and options["label"] == "Tab":
        return tab
    if tab and options["label"] == "Both" and tab != name:
        return f"{tab} · {name}"
    return name


FADED = ("fresh", "idle", "stale")
BOLD_FOR_LEADS = ("done", *FADED)


def stripe(colour, worker):
    # Invisible suffixes select a colour without widening the band.
    return ("▎" if worker else "█") + "\u200b" * list(SWATCHES).index(colour)


def tokens(agent, groups, tab, status, now, options, first=False, gap=False, pane=None):
    key = agent["workspace_id"]
    owner = groups.owners.get(key, key)
    colour = swatch(groups, owner)
    workspace = groups.labels[key]
    role = agent.get("tokens", {}).get("role")
    worker = owner != key or role == "worker"
    session = (
        worker_title(agent, tab, pane)
        if worker
        else session_title(agent, tab, pane, workspace)
    )
    label = row_name(session, workspace, tab, options)
    title = " ".join(filter(None, [mark(status, now, options), label]))
    if len(title) > TOKEN_LIMIT:
        title = title[: TOKEN_LIMIT - 1] + "…"
    faded = worker and status in FADED
    icon_key = f"side_{status}_icon" if faded else "side_icon"
    title_key = "side_lead_" if not worker and status in BOLD_FOR_LEADS else "side_"
    return {
        "side_gap": "⠀" if gap and options["gap"] else None,
        "side_group": groups.labels[owner][:TOKEN_LIMIT]
        if first and options["headers"]
        else None,
        "side_band": stripe(colour, worker) if options["bands"] else None,
        icon_key: icon(agent, options["icons"]) or None,
        title_key + status: title,
    }
