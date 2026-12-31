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

const agentsRoot = document.getElementById("agents-root");
if (agentsRoot) {
    const wide = matchMedia("(min-width:700px)");
    const $ = (id) => document.getElementById(id);
    const [note, dTop, dName, dRole, dBanner, dMeta, dDot, dState, dAi, dTime] = [
        "stream-note", "d-top", "d-name", "d-role", "d-banner", "d-meta", "d-dot", "d-state", "d-ai", "d-time",
    ].map($);
    const fmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
    let selectedId = agentsRoot.querySelector(".row.on")?.dataset.id || null;

    function formatTimes(root) {
        for (const el of root.querySelectorAll("time[datetime]")) {
            const parsed = new Date(el.dateTime);
            if (!Number.isNaN(parsed.getTime())) el.textContent = fmt.format(parsed);
        }
    }

    function syncDetail(row) {
        if (!dTop || !dMeta) return;
        const stamp = agentsRoot.querySelector("header time[datetime]");
        const alertBanner = agentsRoot.querySelector('p.banner[role="alert"]');
        if (dBanner) {
            const nodes = alertBanner ? Array.from(alertBanner.childNodes, (n) => n.cloneNode(true)) : [];
            dBanner.replaceChildren(...nodes);
        }
        dMeta.classList.toggle("stale", Boolean(alertBanner));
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

    function selectRow(row) {
        for (const el of agentsRoot.querySelectorAll(".row.on")) {
            el.classList.remove("on");
            el.removeAttribute("aria-current");
        }
        selectedId = row ? (row.classList.add("on"), row.setAttribute("aria-current", "true"), row.dataset.id || null) : null;
        syncDetail(row);
    }

    agentsRoot.addEventListener("click", (e) => {
        if (!wide.matches) return;
        const row = e.target.closest(".row[data-id]");
        if (row) selectRow(row);
    });
    formatTimes(document);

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

    function openStream() {
        if (es && es.readyState !== EventSource.CLOSED) return;
        closeStream();
        const source = new EventSource("/agents/stream");
        es = source;
        source.addEventListener("agents", (e) => {
            const next = new DOMParser().parseFromString(e.data, "text/html").getElementById("agents-root");
            if (!next) return;
            retries = 0;
            agentsRoot.replaceChildren(...next.childNodes);
            formatTimes(agentsRoot);
            const match = (selectedId && agentsRoot.querySelector(`.row[data-id="${CSS.escape(selectedId)}"]`))
                || agentsRoot.querySelector(".row[data-id]");
            selectRow(match);
            if (note) note.textContent = "";
        });
        source.addEventListener("locked", () => { closeStream(); location.replace("/"); });
        source.onerror = async () => {
            if (source !== es || source.readyState !== EventSource.CLOSED) return;
            closeStream();
            try {
                const probe = await fetch("/", { redirect: "manual", cache: "no-store" });
                if (probe.type !== "opaqueredirect" && probe.status === 200) { location.replace("/"); return; }
                if (note) note.textContent = "Live updates paused (another tab is open on this device).";
            } catch {
                if (note) note.textContent = "Live updates paused.";
            }
            scheduleRetry();
        };
    }

    openStream();
    window.addEventListener("pagehide", closeStream);
    window.addEventListener("pageshow", (e) => { if (e.persisted && !es) { retries = 0; openStream(); } });
}
