"use strict";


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
    ["signout", signOut, "Could not sign out. Try again, or run orch remote off on the Mac."],
]) {
    const button = document.getElementById(id);
    if (!button) continue;
    const statusLine = document.getElementById(id === "signout" ? "signout-status" : "auth-status");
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

const clock = { hour: "2-digit", minute: "2-digit" };
const fmt = new Intl.DateTimeFormat(undefined, clock);
const dated = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "2-digit", month: "short", ...clock });
function formatTimes(root) {
    const today = new Date().toDateString();
    for (const el of root.querySelectorAll("time[datetime]:not([data-utc])")) {
        const parsed = new Date(el.dateTime);
        if (Number.isNaN(parsed.getTime())) continue;
        const formatter = parsed.toDateString() === today ? fmt : dated;
        el.textContent = formatter.format(parsed);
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

    function syncStatus() {
        const root = activeRoot;
        const banners = root.querySelectorAll("p.banner");
        const alertBanner = banners.length > 0;
        if (dBanner) {
            const nodes = agentsRoot ? Array.from(banners[0]?.childNodes || []) : Array.from(banners);
            dBanner.replaceChildren(...nodes.map((node) => node.cloneNode(true)));
        }
        if (dMeta) dMeta.classList.toggle("stale", Boolean(alertBanner));
        const stamp = root.querySelector("header time[datetime]:not([data-utc])");
        if (dTime) dTime.replaceChildren(...(stamp ? [stamp.cloneNode(true)] : []));
    }

    function syncAgentDetail(row) {
        if (!dTop || !dMeta) return;
        if (!row) {
            dTop.className = "top b14";
            dName.textContent = agentsRoot.querySelector(".card h2")?.textContent || "Herdr unavailable";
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
        const stamp = todoRoot.querySelector("header time[datetime]:not([data-utc])");
        if (!card) {
            dTop.className = "top b14";
            dName.textContent = todoRoot.querySelector(".empty-title")?.textContent || "Select an item";
            dRole.textContent = "";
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
        for (const hint of card.querySelectorAll("[data-field]")) {
            appendMeta(dMeta, hint.dataset.field, hint.textContent);
        }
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

        if (!card) {
            dTop.className = "top b14";
            dName.textContent = prsRoot.querySelector(".empty-title")?.textContent || "Select a pull request";
            dRole.textContent = "";
            dMeta.hidden = true;
            return;
        }
        dMeta.hidden = false;
        dTop.className = "top " + (card.dataset.band || "b14");
        const pr = card.querySelector(".pr").textContent;
        const owner = card.querySelector(".owner")?.textContent;
        dName.textContent = card.querySelector("h2").textContent;
        dRole.textContent = [pr, owner].filter(Boolean).join(" · ");
        dMeta.replaceChildren();
        appendMeta(dMeta, "Pull request", pr);
        const tag = card.querySelector("p.tag");
        if (tag) {
            const span = document.createElement("span");
            span.className = "tag";
            span.append(...Array.from(tag.childNodes, (n) => n.cloneNode(true)));
            appendMeta(dMeta, "Status", span);
        }
        if (owner) appendMeta(dMeta, "Owner", owner);
        if (card.dataset.base) appendMeta(dMeta, "Base", card.dataset.base);
        if (card.dataset.head) appendMeta(dMeta, "Head", card.dataset.head);
        appendMeta(dMeta, "Gate", card.querySelector(".gate").textContent);
        if (card.dataset.failures) appendMeta(dMeta, "Failing", card.dataset.failures);
        const ext = card.querySelector("a.ext");
        if (ext) appendMeta(dMeta, "GitHub", ext.cloneNode(true));
        if (stamp) appendMeta(dMeta, "Data from", stamp.cloneNode(true));
    }

    function syncMachineDetail() {
        if (!dTop || !dMeta) return;
        const stamp = machineRoot.querySelector("header time[datetime]");
        const alertBanner = machineRoot.querySelector("p.banner");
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
        if (stamp) appendMeta(dMeta, "Data from", stamp.cloneNode(true));
    }

    function selectItem(el) {
        for (const cur of activeRoot.querySelectorAll(".on[data-id]")) {
            cur.classList.remove("on");
            cur.removeAttribute("aria-current");
        }
        if (el) {
            el.classList.add("on");
            el.setAttribute("aria-current", "true");
        }
        selectedId = el?.dataset.id || null;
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
        connected();
        if (prsRoot) root.dataset.count = next.dataset.count;
        root.replaceChildren(...next.childNodes);
        formatTimes(root);
        const match = (selectedId && root.querySelector(`[data-id="${CSS.escape(selectedId)}"]`))
            || root.querySelector(selQuery);
        syncStatus();
        selectItem(match);
    }

    function connected() {
        clearOpenTimer();
        retries = 0;
        activeRoot.classList.remove("paused");
        setNote("", false);
    }

    const RETRY_DELAYS = [1500, 3000, 6000];
    const OPEN_TIMEOUT_MS = 8000;
    const PROBE_TIMEOUT_MS = 4000;
    let es = null, retryTimer = null, openTimer = null, probeCtrl = null, retries = 0, gen = 0;

    function setNote(text, withReload) {
        if (!note) return;
        if (!text) { note.replaceChildren(); return; }
        const msg = document.createElement("span");
        msg.textContent = text;
        if (!withReload) { note.replaceChildren(msg); return; }
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "btn";
        btn.textContent = "Reload";
        btn.addEventListener("click", () => location.reload());
        note.replaceChildren(msg, btn);
    }

    function markReconnecting(text, withReload) {
        const stamp = activeRoot.querySelector("header time")?.textContent;
        activeRoot.classList.add("paused");
        if (dMeta) dMeta.classList.add("stale");
        setNote(stamp ? `${text} Showing data from ${stamp}.` : text, withReload);
    }

    function clearOpenTimer() {
        if (openTimer !== null) { clearTimeout(openTimer); openTimer = null; }
    }

    function closeStream() {
        gen += 1;
        clearOpenTimer();
        if (retryTimer !== null) { clearTimeout(retryTimer); retryTimer = null; }
        if (probeCtrl) { probeCtrl.abort(); probeCtrl = null; }
        if (es) { es.close(); es = null; }
    }

    function startOpenTimer(source) {
        clearOpenTimer();
        openTimer = setTimeout(() => {
            openTimer = null;
            if (source === es) handleDisconnect(source, "Live updates timed out while connecting.");
        }, OPEN_TIMEOUT_MS);
    }

    async function probeSession() {
        const ctrl = new AbortController();
        probeCtrl = ctrl;
        const timer = setTimeout(() => ctrl.abort(), PROBE_TIMEOUT_MS);
        try {
            const probe = await fetch("/", { redirect: "manual", cache: "no-store", signal: ctrl.signal });
            if (probe.type !== "opaqueredirect" && probe.status === 200) return "locked";
            return "ok";
        } catch {
            return "error";
        } finally {
            clearTimeout(timer);
            if (probeCtrl === ctrl) probeCtrl = null;
        }
    }

    async function handleDisconnect(source, reason) {
        if (source !== es) return;
        closeStream();
        const myGen = gen;
        markReconnecting(reason || "Reconnecting…", false);
        const outcome = await probeSession();
        if (myGen !== gen) return;
        if (outcome === "locked") { location.replace("/"); return; }
        const base = reason || (outcome === "ok"
            ? "Live updates are running in another tab on this device."
            : "Live updates paused.");
        if (retries >= RETRY_DELAYS.length) {
            markReconnecting(`${base} Could not reconnect after ${RETRY_DELAYS.length} retries.`, true);
            return;
        }
        markReconnecting(`${base} Reconnecting…`, false);
        retryTimer = setTimeout(() => {
            retryTimer = null;
            if (document.visibilityState !== "hidden") openStream();
        }, RETRY_DELAYS[retries++]);
    }

    function openStream() {
        if (document.visibilityState === "hidden" || es) return;
        closeStream();
        markReconnecting("Reconnecting…", false);
        const source = new EventSource(`/stream?screen=${screenName}`);
        es = source;
        startOpenTimer(source);
        source.addEventListener("badge", (event) => {
            if (source !== es) return;
            updateBadge(event.data);
            if (safetyRoot) connected();
        });
        if (!safetyRoot) source.addEventListener(screenName, (event) => {
            if (source === es) applyFragment(activeRoot, activeRoot.id, event.data);
        });
        source.addEventListener("locked", () => {
            if (source !== es) return;
            closeStream();
            location.replace("/");
        });
        source.onerror = () => {
            if (source !== es) return;
            if (source.readyState === EventSource.CONNECTING) {
                markReconnecting("Reconnecting…", false);
                if (openTimer === null) startOpenTimer(source);
                return;
            }
            if (source.readyState === EventSource.CLOSED) handleDisconnect(source, null);
        };
    }

    openStream();
    window.addEventListener("pagehide", closeStream);
    window.addEventListener("pageshow", (e) => { if (e.persisted && !es) { retries = 0; openStream(); } });
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "hidden") closeStream();
        else if (!es && retryTimer === null && !probeCtrl) {
            retries = 0;
            openStream();
        }
    });
}
