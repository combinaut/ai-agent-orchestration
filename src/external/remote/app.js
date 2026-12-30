"use strict";
const statusLine = document.querySelector('[role="status"]');
const code = document.querySelector("input");

async function auth(body) {
    const response = await fetch("/auth", {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            "X-CSRF": document.querySelector('meta[name="csrf"]').content,
        },
        body: JSON.stringify(body),
    });
    if (!response.ok) throw new Error();
    return response.json();
}

async function pair() {
    const start = auth({ pair: code.value });
    code.value = "";
    const options = PublicKeyCredential.parseCreationOptionsFromJSON((await start).publicKey);
    const key = await navigator.credentials.create({ publicKey: options });
    await auth({ register: key.toJSON() });
    statusLine.textContent = "Registered. Sign in with your passkey.";
}

async function login() {
    const options = PublicKeyCredential.parseRequestOptionsFromJSON((await auth("login")).publicKey);
    const assertion = await navigator.credentials.get({ publicKey: options });
    await auth({ verify: assertion.toJSON() });
    const result = await fetch("/hello");
    if (!result.ok) throw new Error();
    document.querySelector("main").textContent = await result.text();
}

for (const [selector, action] of [["#pair", pair], ["#login", login]]) {
    document.querySelector(selector).onclick = () => {
        statusLine.textContent = "";
        action().catch(() => { statusLine.textContent = "Could not verify. Check the code or retry sign-in."; });
    };
}
