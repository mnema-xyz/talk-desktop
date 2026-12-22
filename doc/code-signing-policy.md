# Code Signing Policy

## Purpose

This document describes how **Mnema Talk Desktop** (`github.com/mnema-xyz/talk-desktop`)
is built, verified, and signed so users and certificate authorities can audit
our release integrity process.

## Roles & Approvers

- **Project owner & release approver:** `@msch128` (GitHub organization owner,
  `mnema-xyz`).
- **Organization 2FA:** Required for all members, restricted to secure methods
  only (authenticator apps, passkeys, security keys, GitHub Mobile).
- **Build & release infrastructure:** GitHub Actions workflows in
  `mnema-xyz/talk-desktop` (`.github/workflows/desktop-release.yml`).
- **Signing environment:** Release signing runs only inside a protected GitHub
  Environment (`release-signing` for platform code signing; `desktop-updater-signing`
  for the Ed25519/minisign updater feed) restricted to release tags `v*` on
  `main`, with required reviewer approval where supported by the repository plan.

## What Is Signed Today

1. **Web bundle (Ed25519):** Every release of Mnema Talk publishes a signed web
   bundle verified by the desktop client on every startup against the pinned
   public key. The server never supplies executable JavaScript to the desktop
   client.
2. **Updater feed (minisign):** `latest.json` and update artifacts are signed
   using the key pinned in `experimental/app/tauri.conf.json`.
3. **Checksums (`SHA256SUMS`):** Every desktop release publishes SHA-256
   checksums generated after packaging (and, once platform signing is active,
   **after** binaries are signed).

## Platform Code Signing Status

Mnema Talk Desktop is currently distributed as an **unsigned Beta** for Windows
SmartScreen and macOS Gatekeeper.

Planned platform signing configuration (guarded in CI so normal builds do not
require secrets):

A manual rehearsal of the release takes the unsigned path, like a tag today.
Before any platform signing value is configured, rehearse the signed path with
`gh workflow run desktop-release.yml -f version=X.Y.Z -f signing=true`: it signs
with throwaway certificates (it cannot prove notarization).

### macOS (Developer ID + Notarization)

- Guarded in `.github/workflows/desktop-release.yml` via
  `experimental/app/tauri.macos.signed.conf.json` (`hardenedRuntime: true`,
  `entitlements.plist` for microphone, camera, and audio input). Stays dormant
  (ad-hoc signed) until all six Apple values are configured in the `desktop-updater-signing` environment (a partial set stops the release).
- Signed and notarized via Tauri CLI + `xcrun notarytool` using an App Store
  Connect API key (`APPLE_API_KEY_P8` written to `$RUNNER_TEMP/AuthKey.p8` with
  `APPLE_API_KEY_PATH`, `APPLE_API_KEY`, `APPLE_API_ISSUER`,
  `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`).
- Mandatory post-build verification gates before publishing:
  - `codesign --verify --deep --strict --verbose=2`
  - `spctl --assess --type execute --verbose=4`
  - `xcrun stapler validate`

### Windows (Authenticode)

Supported signing paths (selected via repository/environment decision):

- **Option 1 (selected future path, non-commercial OSS):** Certum Open Source
  via SimplySign cloud HSM. Compatible with our pure **AGPL-3.0-only** license
  (no commercial dual-licensing). Prepared here; activation is deferred until
  signing credentials are provisioned. Submit early builds to Microsoft Security
  Intelligence to accelerate SmartScreen reputation.
- **Option 2 (legal entity):** Azure Artifact Signing
  (`azure/artifact-signing-action`).
- **Option 3 (post-launch):** SignPath Foundation free OSS code signing after
  reaching public traction and referencing this policy.

For all Windows signing paths:

- Set `concurrency` to `1` on the signing job to prevent TOTP/HSM token
  collisions.
- Verify every executable and installer with `signtool verify /pa /v`.
- Compute `SHA256SUMS` **after** signing completes.

## Security & Incident Response

Report suspected compromises of signing keys, release pipelines, or published
artifacts privately per [SECURITY.md](../SECURITY.md). Compromised signing
keys are revoked immediately and rotated through a new release signed by a
replacement key.

## GitHub Environment Setup (Maintainer Runbook)

1. Verify organization MFA is enforced:
   `https://github.com/organizations/mnema-xyz/settings/security`
2. Create GitHub Environment **`release-signing`** in
   `mnema-xyz/talk-desktop` settings:
   - Enable **Required reviewers** and add `@msch128`.
   - Restrict **Deployment branches and tags** to `v*` tags only.
3. Store signing credentials as **environment secrets** (never repository-wide
   or plaintext in workflow files).
