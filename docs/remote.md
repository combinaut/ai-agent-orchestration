# Connect your iPhone or iPad

Use a build with the optional `remote` feature. Releases leave it out.

1. On the Mac, run `orch remote` in a terminal.
2. Install Tailscale on the Mac, allow the VPN and sign in.
3. Choose a Mac name you can make public. HTTPS puts it in a public certificate log. The app stays private.
4. Approve the route. If the Mac already shares a page, check the address before replacing it.
5. Follow the steps below to add your first device.

## Add a device

For another device, press **a** in the guide or popup.

1. Name your device for the Safety list and press **Enter**.
2. On the device, scan the Tailscale download code or open the printed link.
   Install Tailscale, allow the VPN and sign in with the account shown on the Mac.
   Switch Tailscale on. If it is already connected, press **Enter** on the Mac.
3. Scan the new code with your device’s camera or open the printed address.
   Enter the separate code on your device within five minutes. Save the passkey
   and sign in. In Safari, tap **Share** and **Add to Home Screen**.

Press **b** at the pairing code to return to Tailscale. Press **Tab** there to
edit the name, or **Tab** at the name to leave. **Esc** cancels pairing and
keeps sharing on.

If the Mac waits for Tailscale, open the app. orch checks your PATH and the
[CLI inside the Mac app](https://tailscale.com/docs/reference/tailscale-cli?tab=macos)
at `/Applications/Tailscale.app/Contents/MacOS/Tailscale`.
For Standalone, go to **Settings → CLI integration → Show me how → Install Now**.
For the App Store version, put Tailscale in Applications and reopen it.

## Open Remote in Herdr

After setup with a remote build, press the Herdr prefix and **Shift+M**.
To remove the popup and shortcut, turn off Remote in **Panels** in
`orch settings` (`herdr.remote_popup = false`) and run `orch setup`.
You can also run `orch remote --open-popup` inside Herdr.

- Press **s** to start sharing in the background. Follow the guide on first use.
- Press **a** to add a device. An unused pairing code changes after five minutes.
- Select a device with **↑↓**, then press **x** and **y** to lock it out.
  Last seen uses the live session or the most recent activity in the log preview.
- Press **r** if Remote needs a restart. **Esc** closes the popup and leaves
  sharing on. To stop sharing and end all sessions, press **s** and confirm with **y**.
  Press **n** or **Esc** at the question to keep sharing.

## Keep sharing with the window closed

On the **Remote is on** screen, press **k**. Once the guide confirms, you can
close the window. The app runs under your account and starts when you log in
on macOS or Linux. Keep the remote build in place. Setup leaves sharing off.

- Run `orch remote status` to check the address, paired devices and last fault.
  If Tailscale starts late or the computer wakes up, orch retries automatically.
  If another service takes the address, check Tailscale Serve and free the address
  when safe. The background job never opens a browser.
- Run `orch remote` to reopen the window. Press **a** to add a device and **q**
  to close the window. You stay signed in on your device until the session expires.
- Run `orch remote off` to stop sharing, end sessions and restore the previous
  private route. Run `orch remote on` to enable background sharing again.
  Use the guide first to approve replacing a private route.

## Share while the window is open

Leave the guide open and press **q** to stop sharing. Press **a** to add a device.
If the private route stops, press **r** to reopen it. If another service uses the
address, free it in Tailscale first or quit to leave that service alone.
To come back later, run `orch remote` again. If the QR code does not fit or `NO_COLOR` is set, open the printed address. Enlarge the window if prompted.

After a crash, run `orch remote` again. If the Mac was renamed, restore the old
name in Tailscale and run `orch remote off` before renaming it again.
If you need to keep the new name, inspect Tailscale Serve and the saved
`route.json`. Restore any previous proxy manually when the address is free,
then move the journal aside and restart the guide.

If your device never appears, open Tailscale on it and switch it on.
Use **n** for a new code. Each code lasts five minutes.
Changing codes keeps the five-try limit until its own five-minute window ends.
To remove a lost device, check its name with `orch remote devices` and run
`orch remote lock-out "My iPad"`, replacing `My iPad` with that name.
This blocks sign-in with every synced copy.
The passkey stays on the devices.
