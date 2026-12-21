# Hardware Qualification Checklist

This checklist covers manual acceptance testing on physical hardware before
removing the Beta qualification warning or promoting a major launch.

Automated CI verifies custom-protocol isolation, unit tests, shared
`test-vectors/`, and synthetic capture paths. It does **not** replace physical
microphones, cameras, OS permission prompts, display capture, or fullscreen
game overlays.

**Current status (2026-12-21):**
- **Windows:** Verified on physical hardware by the maintainer.
- **macOS (Apple Silicon):** Verified on physical hardware by the maintainer.
- **Linux (Debian / Ubuntu 24.04+):** **Pending** — not yet verified on physical hardware.

**Release Gate:** Do not announce a broad desktop launch until all three
platforms pass this checklist for the candidate release tag.

## Candidate Metadata

- Release tag: `vX.Y.Z`
- Server version tested against: `vX.Y.Z`
- Tester / Date:

## 1. Windows (10/11, x64, Physical Hardware)

- [ ] **Per-user install:** Run the NSIS `.exe` installer without admin
      elevation. Confirm Start-menu shortcut registration and clean launch.
- [ ] **WebView2 permission scoping:** Open an instance window and join a Talk.
      Confirm microphone and camera prompts appear **only** inside the instance
      window and are refused in non-instance windows (rail, dialogs, updater).
- [ ] **Physical audio/video:** Verify real microphone input, speaker/headset
      output, camera preview, and mute/deafen toggles.
- [ ] **MLS-sealed media & safety code:** Join the same Talk from a second
      device (browser or second client). Confirm audio/video work with sealed
      media enabled and compare the **safety code** on both devices (must match
      identically).
- [ ] **4K60 screen sharing + system audio:** Share a 4K60 display/window with
      system audio enabled (where GPU/encoder supports it). Verify smooth frame
      delivery and audible system audio on the receiving side with no distortion
      or runaway CPU usage.
- [ ] **Gaming overlay (`Alt+M`):** Launch a fullscreen and a borderless
      windowed game. Toggle the `Alt+M` overlay. Verify no game-process
      injection occurs, mouse/keyboard focus returns cleanly to the game, and
      mute status updates accurately.
- [ ] **Signed web bundle verification:** Confirm the instance launches using
      the pinned Ed25519-signed web bundle and rejects a tampered bundle in a
      negative test (or verify against the CI vector check output for the tag).
- [ ] **Auto-update & signature check:** Install the previous release, trigger
      an update to the candidate release, confirm `latest.json` minisign
      verification succeeds, and confirm the app restarts on the new version.
- [ ] **Clean uninstall:** Uninstall and verify no orphan background processes
      remain.

## 2. macOS (Apple Silicon, macOS 12+)

- [ ] **DMG installation:** Open the `.dmg`, drag **Mnema Desktop** into
      `/Applications`, and launch it (record Gatekeeper behavior: unsigned warning
      until Developer ID signing & notarization are active).
- [ ] **Permissions:** Trigger microphone, camera, and screen-recording prompts.
      Confirm `Info.plist` descriptions display clearly and permissions persist
      across restarts.
- [ ] **Keychain persistence:** Sign in to a community, quit the app completely,
      and relaunch. Confirm the session restores from macOS Keychain without
      re-entering credentials.
- [ ] **MLS-sealed media & safety code:** Verify voice/video with a second
      peer and confirm identical safety code.
- [ ] **4K60 screen sharing:** Share a high-resolution display/window and verify
      smooth playback on the receiver.
- [ ] **Multi-community switcher (`Cmd+K`):** Add at least two communities and
      switch between them with `Cmd+K`. Confirm independent sessions and unread
      badges.
- [ ] **Native notifications & dock badge:** Verify UserNotifications prompt,
      click-to-open navigation to the target message, and accurate dock badge
      count.
- [ ] **Auto-updater:** Upgrade from the prior release via the built-in updater
      and confirm minisign verification and clean relaunch.

## 3. Linux (Debian / Ubuntu 24.04+)

- [ ] **`.deb` install & AppArmor sandbox:** Install the `.deb` package on
      Ubuntu 24.04+. Verify Electron launches **without** falling back to
      `--no-sandbox` and respects the installed AppArmor profile.
- [ ] **`.AppImage` launch:** Mark the `.AppImage` executable and launch it on
      a clean desktop session.
- [ ] **Keyring / `libsecret` vs. Mode-600 fallback:** Test session persistence
      with a running Secret Service (`gnome-keyring` / KWallet) and confirm the
      mode-`0600` fallback file permissions when no keyring is available.
- [ ] **WebRTC & screen sharing (Wayland + PipeWire):** Join a Talk under a
      Wayland session with PipeWire. Share a screen/window via the xdg-desktop-portal
      picker and verify audio + video.
- [ ] **WebRTC & screen sharing (X11):** Repeat Talk audio/video and screen
      share under an X11 session.
- [ ] **Auto-update (Polkit `.deb` flow):** Trigger an update from the previous
      release `.deb` and confirm signature verification, Polkit elevation prompt,
      clean package replacement, and restart.
