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
    const note = document.getElementById("stream-note");
    const dTop = document.getElementById("d-top");
    const dName = document.getElementById("d-name");
    const dRole = document.getElementById("d-role");
    const dBanner = document.getElementById("d-banner");
    const dMeta = document.getElementById("d-meta");
    const dDot = document.getElementById("d-dot");
    const dState = document.getElementById("d-state");
    const dAi = document.getElementById("d-ai");
    const dTime = document.getElementById("d-time");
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
            if (alertBanner) dBanner.replaceChildren(...Array.from(alertBanner.childNodes, (n) => n.cloneNode(true)));
            else dBanner.replaceChildren();
        }
        dMeta.classList.toggle("stale", Boolean(alertBanner));
        if (dTime) {
            if (stamp) dTime.replaceChildren(stamp.cloneNode(true));
            else dTime.replaceChildren();
        }
        if (!row) {
            dTop.className = "top b14";
            dName.textContent = "No agents running";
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
        if (icon) dAi.replaceChildren(icon.cloneNode(true), label);
        else dAi.replaceChildren(label);
    }

    function selectRow(row) {
        for (const el of agentsRoot.querySelectorAll(".row.on")) {
            el.classList.remove("on");
            el.removeAttribute("aria-current");
        }
        if (row) {
            row.classList.add("on");
            row.setAttribute("aria-current", "true");
            selectedId = row.dataset.id || null;
        } else {
            selectedId = null;
        }
        syncDetail(row);
    }

    agentsRoot.addEventListener("click", (e) => {
        if (!wide.matches) return;
        const row = e.target.closest(".row[data-id]");
        if (row) selectRow(row);
    });

    formatTimes(document);

    const es = new EventSource("/agents/stream");
    es.addEventListener("agents", (e) => {
        const parsed = new DOMParser().parseFromString(e.data, "text/html");
        const next = parsed.getElementById("agents-root");
        if (!next) return;
        agentsRoot.replaceChildren(...next.childNodes);
        formatTimes(agentsRoot);
        const match = (selectedId && agentsRoot.querySelector(`.row[data-id="${CSS.escape(selectedId)}"]`))
            || agentsRoot.querySelector(".row[data-id]");
        selectRow(match);
        if (note) note.textContent = "";
    });
    es.addEventListener("locked", () => {
        es.close();
        location.replace("/");
    });
    es.onerror = async () => {
        if (es.readyState !== EventSource.CLOSED) return;
        try {
            const probe = await fetch("/", { redirect: "manual", cache: "no-store" });
            if (probe.type !== "opaqueredirect" && probe.status === 200) {
                location.replace("/");
                return;
            }
            if (note) note.textContent = "Live updates paused (another tab is open on this device).";
        } catch {
            if (note) note.textContent = "Live updates paused.";
        }
    };
    window.addEventListener("pagehide", () => es.close());
}
