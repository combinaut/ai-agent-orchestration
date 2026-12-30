# Connect your iPhone

Use a build with the optional `remote` feature. Releases leave it out.

1. On the Mac, run `orch remote` in a terminal.
2. Follow the prompts. Allow the VPN on both devices and use the same Tailscale account.
3. Choose a Mac name you can make public. HTTPS puts it in a public certificate log. The app stays private.
4. Approve the route. If the Mac already shares a page, check the address before replacing it.
5. Accept a device name. Scan the address, enter the separate code on the phone, save the passkey and sign in.

Keep the window open. Press **a** to add another device or **q** to switch off.
To come back later, run `orch remote` again. If the terminal is too small or `NO_COLOR` is set, open the printed address on your phone.
From another terminal, `orch remote off` ends the sessions and restores the previous private route.
After a crash, run `orch remote` again. If another program changed the route, check Tailscale before retrying.

If the phone never appears, open Tailscale on it and switch it on.
Use **n** for a new code. Five wrong tries pause pairing until the code expires.
To remove a lost phone, check its name with `orch remote devices` and run
`orch remote lock-out iPhone` with that name. This removes every synced copy of the passkey.
