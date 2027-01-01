# Connect your iPhone

Use a build with the optional `remote` feature. Releases leave it out.

1. On the Mac, run `orch remote` in a terminal.
2. Follow the prompts. Allow the VPN on both devices and use the same Tailscale account.
3. Choose a Mac name you can make public. HTTPS puts it in a public certificate log. The app stays private.
4. Approve the route. If the Mac already shares a page, check the address before replacing it.
5. Choose a name for your phone in the Safety list. Scan the address, enter the separate code on the phone, save the passkey and sign in.

If the Mac waits for Tailscale, open the app. orch checks your PATH and the
[CLI inside the Mac app](https://tailscale.com/docs/reference/tailscale-cli?tab=macos)
at `/Applications/Tailscale.app/Contents/MacOS/Tailscale`.
For Standalone, go to **Settings → CLI integration → Show me how → Install Now**.
For the App Store version, put Tailscale in Applications and reopen it.

Keep the window open. Press **a** to add another device or **q** to stop sharing. Your phone stays signed in until the session expires.
When adding another device, press **Tab** at the name prompt or **b** at the code to go back.
If the private route stops, press **r** to reopen it. If another service uses the
address, free it in Tailscale first or quit to leave that service alone.
To come back later, run `orch remote` again. If the QR code does not fit or `NO_COLOR` is set, open the printed address. Enlarge the window if prompted.
From another terminal, `orch remote off` ends the sessions and restores the previous private route.
After a crash, run `orch remote` again. If the Mac was renamed, restore the old
name in Tailscale and run `orch remote off` before renaming it again.
If you need to keep the new name, inspect Tailscale Serve and the saved
`route.json`. Restore any previous proxy manually when the address is free,
then move the journal aside and restart the guide.

If the phone never appears, open Tailscale on it and switch it on.
Use **n** for a new code. Each code lasts five minutes.
Changing codes keeps the five-try limit until its own five-minute window ends.
To remove a lost phone, check its name with `orch remote devices` and run
`orch remote lock-out "Phone 1"`, replacing `Phone 1` with that name.
This blocks sign-in with every synced copy.
The passkey stays on the devices.
