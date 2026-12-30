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

const pairButton = document.querySelector("#pair");
const loginButton = document.querySelector("#login");
for (const [button, action] of [[pairButton, pair], [loginButton, login]]) {
    button.onclick = async () => {
        pairButton.disabled = loginButton.disabled = true;
        statusLine.textContent = "";
        try {
            await action();
        } catch {
            statusLine.textContent = "Could not verify. Check the code or retry sign-in.";
        } finally {
            pairButton.disabled = loginButton.disabled = false;
        }
    };
}
