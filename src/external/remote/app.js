"use strict";
const statusLine = document.querySelector('[role="status"]');

function post(path, body) {
    return fetch(path, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            "X-CSRF": document.querySelector('meta[name="csrf"]').content,
        },
        body: JSON.stringify(body),
    });
}

async function auth(body) {
    const response = await post("/auth", body);
    if (!response.ok) throw new Error();
    return response.json();
}

async function pair() {
    const code = document.querySelector("input");
    const start = auth({ pair: code.value });
    code.value = "";
    const options = PublicKeyCredential.parseCreationOptionsFromJSON((await start).publicKey);
    const key = await navigator.credentials.create({ publicKey: options });
    await auth({ register: key.toJSON() });
}

async function login() {
    const options = PublicKeyCredential.parseRequestOptionsFromJSON((await auth("login")).publicKey);
    const assertion = await navigator.credentials.get({ publicKey: options });
    await auth({ verify: assertion.toJSON() });
}

async function signOut() {
    const response = await post("/signout", null);
    // 403 means that the session is over.
    if (!response.ok && response.status !== 403) throw new Error();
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
        statusLine.textContent = "";
        try {
            await action();
            location.replace("/");
        } catch {
            statusLine.textContent = failure;
        } finally {
            button.disabled = false;
        }
    };
}
