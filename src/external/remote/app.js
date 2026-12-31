"use strict";
const statusLine = document.querySelector('[role="status"]');

/** An error with a text for the person. */
class Told extends Error {}

function token(page) {
    return page.querySelector('meta[name="csrf"]').content;
}

let csrf = token(document);

function send(path, body) {
    return fetch(path, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-CSRF": csrf },
        body: JSON.stringify(body),
    });
}

/** 410 means that the token of this page is not valid. The start page has a valid one. */
async function post(path, body) {
    const response = await send(path, body);
    if (response.status !== 410) return response;
    const start = await (await fetch("/")).text();
    csrf = token(new DOMParser().parseFromString(start, "text/html"));
    return send(path, body);
}

async function auth(body) {
    const response = await post("/auth", body);
    if (!response.ok) throw new Error();
    return response.json();
}

async function createPasskey(start) {
    const options = PublicKeyCredential.parseCreationOptionsFromJSON(start.publicKey);
    const key = await navigator.credentials.create({ publicKey: options });
    await auth({ register: key.toJSON() });
}

async function pair() {
    const code = document.querySelector("input");
    const start = await auth({ pair: code.value });
    code.value = "";
    await createPasskey(start).catch(() => {
        throw new Told("Could not pair. This code is used up. The Mac shows how to get a new one.");
    });
}

async function login() {
    const options = PublicKeyCredential.parseRequestOptionsFromJSON((await auth("login")).publicKey);
    const assertion = await navigator.credentials.get({ publicKey: options });
    await auth({ verify: assertion.toJSON() });
}

async function signOut() {
    const response = await post("/signout", null);
    if (!response.ok) throw new Error();
}

for (const [id, action, failure] of [
    ["pair", pair, "Could not pair. Check the code and try again."],
    ["login", login, "Could not sign in. Try again."],
    ["signout", signOut, "Could NOT sign out. Try again, or run orch remote off on the Mac."],
]) {
    const button = document.getElementById(id);
    if (!button) continue;
    button.onclick = async () => {
        button.disabled = true;
        if (statusLine) statusLine.textContent = "";
        try {
            await action();
            location.replace("/");
        } catch (error) {
            if (statusLine) {
                statusLine.textContent = error instanceof Told ? error.message : failure;
            }
        } finally {
            button.disabled = false;
        }
    };
}

const fmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
function formatTimes(root) {
    for (const el of root.querySelectorAll("time[datetime]")) {
        const parsed = new Date(el.dateTime);
        if (!Number.isNaN(parsed.getTime())) el.textContent = fmt.format(parsed);
    }
}
formatTimes(document);

const $ = (id) => document.getElementById(id);
const todoRoot = $("todo-root");
const agentsRoot = $("agents-root");
const prsRoot = $("prs-root");
const machineRoot = $("machine-root");
const safetyRoot = $("safety-root");
const activeRoot = todoRoot || agentsRoot || prsRoot || machineRoot || safetyRoot;
const screenName = todoRoot ? "todo" : agentsRoot ? "agents" : prsRoot ? "prs" : machineRoot ? "machine" : safetyRoot ? "safety" : null;

if (activeRoot && screenName) {
    const wide = matchMedia("(min-width:700px)");
    const [note, badgeEl, dTop, dName, dRole, dBanner, dMeta, dDot, dState, dAi, dTime] = [
        "stream-note", "todo-badge", "d-top", "d-name", "d-role", "d-banner", "d-meta", "d-dot", "d-state", "d-ai", "d-time",
    ].map($);
    const selQuery = (todoRoot || prsRoot) ? ".card.sel[data-id]" : ".row[data-id]";
    let selectedId = activeRoot.querySelector(".on[data-id]")?.dataset.id || null;

    function syncBanner(root) {
        const alertBanner = root.querySelector('p.banner[role="alert"]');
        if (dBanner) {
            const nodes = alertBanner ? Array.from(alertBanner.childNodes, (n) => n.cloneNode(true)) : [];
            dBanner.replaceChildren(...nodes);
        }
        if (dMeta) dMeta.classList.toggle("stale", Boolean(alertBanner));
        return alertBanner;
    }

    function syncAgentDetail(row) {
        if (!dTop || !dMeta) return;
        const stamp = agentsRoot.querySelector("header time[datetime]");
        const alertBanner = syncBanner(agentsRoot);
        if (dTime) dTime.replaceChildren(...(stamp ? [stamp.cloneNode(true)] : []));
        if (!row) {
            dTop.className = "top b14";
            dName.textContent = alertBanner ? "Herdr unavailable" : "No agents running";
            dRole.textContent = "";
            dMeta.hidden = true;
            return;
        }
        dMeta.hidden = false;
        dTop.className = "top " + (row.dataset.band || "b14");
        dName.textContent = row.dataset.name || "";
        dRole.textContent = row.dataset.role || "";
        dDot.className = row.dataset.dot || "";
        dState.textContent = row.dataset.state || "";
        const icon = row.querySelector("svg.aic");
        const label = document.createElement("span");
        label.textContent = row.dataset.ai || "";
        dAi.replaceChildren(...(icon ? [icon.cloneNode(true), label] : [label]));
    }

    function appendMeta(dl, label, node) {
        const dt = document.createElement("dt");
        dt.textContent = label;
        const dd = document.createElement("dd");
        if (typeof node === "string") dd.textContent = node;
        else dd.append(node);
        dl.append(dt, dd);
    }

    function syncTodoDetail(card) {
        if (!dTop || !dMeta) return;
        const stamp = todoRoot.querySelector("header time[datetime]");
        const alertBanner = syncBanner(todoRoot);
        if (!card) {
            dTop.className = "top b14";
            dName.textContent = alertBanner ? "To-do list unavailable" : "Nothing needs you right now";
            dRole.textContent = alertBanner ? "Check the Mac" : "All clear";
            dMeta.hidden = true;
            return;
        }
        dMeta.hidden = false;
        dTop.className = "top " + (card.dataset.band || "b14");
        dName.textContent = card.dataset.title || "";
        dRole.textContent = [card.dataset.kind, card.dataset.owner].filter(Boolean).join(" · ");
        dMeta.replaceChildren();
        appendMeta(dMeta, "Owner", card.dataset.owner || "");
        if (card.dataset.age) appendMeta(dMeta, "Waiting", card.dataset.age);
        const choices = card.querySelector("ol.choices");
        if (choices) appendMeta(dMeta, "Choices", choices.cloneNode(true));
        const tag = card.querySelector("p.tag");
        if (tag) {
            const span = document.createElement("span");
            span.className = "tag";
            span.append(...Array.from(tag.childNodes, (n) => n.cloneNode(true)));
            appendMeta(dMeta, "State", span);
        }
        const ext = card.querySelector("a.ext");
        if (ext) appendMeta(dMeta, "GitHub", ext.cloneNode(true));
        if (stamp) appendMeta(dMeta, "Updated", stamp.cloneNode(true));
    }

    function syncPrDetail(card) {
        if (!dTop || !dMeta) return;
        const stamp = prsRoot.querySelector("header time[datetime]");
        const alertBanner = syncBanner(prsRoot);
        if (!card) {
            dTop.className = "top b14";
            dName.textContent = alertBanner ? "Pull requests unavailable" : "No open pull requests";
            dRole.textContent = alertBanner ? "Check the Mac" : "All clear";
            dMeta.hidden = true;
            return;
        }
        dMeta.hidden = false;
        dTop.className = "top " + (card.dataset.band || "b14");
        dName.textContent = card.dataset.title || "";
        dRole.textContent = [card.dataset.pr, card.dataset.owner].filter(Boolean).join(" · ");
        dMeta.replaceChildren();
        appendMeta(dMeta, "Pull request", card.dataset.pr || "");
        const tag = card.querySelector("p.tag");
        if (tag) {
            const span = document.createElement("span");
            span.className = "tag";
            span.append(...Array.from(tag.childNodes, (n) => n.cloneNode(true)));
            appendMeta(dMeta, "Status", span);
        }
        if (card.dataset.owner) appendMeta(dMeta, "Owner", card.dataset.owner);
        if (card.dataset.base) appendMeta(dMeta, "Base", card.dataset.base);
        if (card.dataset.head) appendMeta(dMeta, "Head", card.dataset.head);
        appendMeta(dMeta, "Gate", card.dataset.gate || "—");
        if (card.dataset.failures) appendMeta(dMeta, "Failing", card.dataset.failures);
        const ext = card.querySelector("a.ext");
        if (ext) appendMeta(dMeta, "GitHub", ext.cloneNode(true));
        if (stamp) appendMeta(dMeta, "Updated", stamp.cloneNode(true));
    }

    function syncMachineDetail() {
        if (!dTop || !dMeta) return;
        const stamp = machineRoot.querySelector("header time[datetime]");
        const alertBanner = syncBanner(machineRoot);
        const rows = machineRoot.querySelectorAll("li[data-id]");
        if (!rows.length) {
            dName.textContent = "Machine unavailable";
            dRole.textContent = "Check the Mac";
            dMeta.hidden = true;
            return;
        }
        dMeta.hidden = false;
        dName.textContent = "This Mac";
        dRole.textContent = alertBanner ? "Showing last known readings" : "Usage, load and watchers";
        dMeta.replaceChildren();
        for (const li of rows) {
            const label = li.querySelector(".mrow b")?.textContent?.trim() || "";
            const val = li.querySelector(".mrow .s")?.textContent?.trim() || "";
            const extra = li.querySelector(":scope > p.s")?.textContent?.trim() || "";
            if (label) appendMeta(dMeta, label, extra ? `${val} · ${extra}` : val);
        }
        const running = machineRoot.querySelector("p.hint")?.textContent?.replace(/^Running:\s*/, "").trim();
        if (running) appendMeta(dMeta, "Active runs", running);
        const watcher = machineRoot.querySelector("article .tag span")?.textContent?.trim();
        if (watcher) appendMeta(dMeta, "Watchers", watcher);
        if (stamp) appendMeta(dMeta, "Updated", stamp.cloneNode(true));
    }

    function selectItem(el) {
        for (const cur of activeRoot.querySelectorAll(".on[data-id]")) {
            cur.classList.remove("on");
            cur.removeAttribute("aria-current");
        }
        selectedId = el ? (el.classList.add("on"), el.setAttribute("aria-current", "true"), el.dataset.id || null) : null;
        if (agentsRoot) syncAgentDetail(el);
        else if (todoRoot) syncTodoDetail(el);
        else if (prsRoot) syncPrDetail(el);
        else if (machineRoot) syncMachineDetail();
    }

    if (todoRoot || agentsRoot || prsRoot) {
        activeRoot.addEventListener("click", (e) => {
            if (!wide.matches || e.target.closest("a")) return;
            const item = e.target.closest(selQuery);
            if (item) selectItem(item);
        });
    }

    function updateBadge(raw) {
        if (!badgeEl) return;
        const count = Number.parseInt(raw, 10) || 0;
        badgeEl.hidden = count <= 0;
        badgeEl.textContent = count > 99 ? "99+" : String(count);
    }

    function applyFragment(root, id, html) {
        const next = new DOMParser().parseFromString(html, "text/html").getElementById(id);
        if (!next) return;
        retries = 0;
        root.replaceChildren(...next.childNodes);
        formatTimes(root);
        const match = (selectedId && root.querySelector(`[data-id="${CSS.escape(selectedId)}"]`))
            || root.querySelector(selQuery);
        selectItem(match);
        if (note) note.textContent = "";
    }

    const RETRY_DELAYS = [1500, 3000, 6000];
    let es = null, retryTimer = null, retries = 0;

    function closeStream() {
        if (retryTimer !== null) { clearTimeout(retryTimer); retryTimer = null; }
        if (es) { es.close(); es = null; }
    }

    function scheduleRetry() {
        if (retries >= RETRY_DELAYS.length || document.visibilityState === "hidden") return;
        retryTimer = setTimeout(() => {
            retryTimer = null;
            if (document.visibilityState !== "hidden") openStream();
        }, RETRY_DELAYS[retries++]);
    }

    function pausedMessage() {
        const stamp = activeRoot.querySelector("header time[datetime]")?.textContent?.trim();
        return stamp
            ? `Live updates are running in another tab on this device. Showing data from ${stamp}.`
            : "Live updates are running in another tab on this device.";
    }

    function openStream() {
        if (es && es.readyState !== EventSource.CLOSED) return;
        closeStream();
        const source = new EventSource(`/stream?screen=${screenName}`);
        es = source;
        source.addEventListener("badge", (e) => { retries = 0; updateBadge(e.data); if (note) note.textContent = ""; });
        if (agentsRoot) source.addEventListener("agents", (e) => applyFragment(agentsRoot, "agents-root", e.data));
        if (todoRoot) source.addEventListener("todo", (e) => applyFragment(todoRoot, "todo-root", e.data));
        if (prsRoot) source.addEventListener("prs", (e) => applyFragment(prsRoot, "prs-root", e.data));
        if (machineRoot) source.addEventListener("machine", (e) => applyFragment(machineRoot, "machine-root", e.data));
        source.addEventListener("locked", () => { closeStream(); location.replace("/"); });
        source.onerror = async () => {
            if (source !== es || source.readyState !== EventSource.CLOSED) return;
            closeStream();
            try {
                const probe = await fetch("/", { redirect: "manual", cache: "no-store" });
                if (probe.type !== "opaqueredirect" && probe.status === 200) { location.replace("/"); return; }
                if (note) note.textContent = pausedMessage();
            } catch {
                if (note) note.textContent = "Live updates paused.";
            }
            scheduleRetry();
        };
    }

    openStream();
    for (const link of document.querySelectorAll("nav a")) {
        link.addEventListener("click", closeStream);
    }
    window.addEventListener("pagehide", closeStream);
    window.addEventListener("pageshow", (e) => { if (e.persisted && !es) { retries = 0; openStream(); } });
}
