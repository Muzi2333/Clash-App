# Agent Handoff — Clash App / Core

Updated: 2026-12-31 00:34 +08:00

## Workspace

- App repository: `C:/Users/17604/WorkBuddy/Clash/Clash-App` (`Muzi2333/Clash-App`, branch `main`)
- Core repository: `C:/Users/17604/WorkBuddy/Clash/Clash-Core` (`Muzi2333/Clash-Core`, branch `main`)
- Manager/App source: `Clash-App`; Windows local API and sidecar: `Clash-Core`.
- User approved public publication of default subscription URL, name, and keyword lists.

## User-requested changes and current state

1. **Profile sequence keyword filters**
   - `ui/src/components/ProxyKeywordInput.vue` adds chip-style whitelist/blacklist fields. Enter/comma commits; multiline/comma paste is split; Backspace on empty draft removes the last chip; duplicate tokens are suppressed.
   - `ui/src/components/ProfileSequenceEditor.vue` now binds include/exclude arrays to the chip component. Preview continues to derive from serialized arrays.
   - `ui/src/styles.css` adds responsive chip layout and increases the minimum space available for the sequence table.
   - The diff against HEAD is limited to the import, replacement of two textarea bindings, computed strings replacing the prior text refs/watch, and removal of their old updater function. No broad component rewrite remains in the current diff.

2. **Managed default subscription**
   - `default-subscription.json` in App root stores the public manifest.
   - Core `internal/api/legacy/default_subscription.go` fetches/validates/caches GitHub raw JSON with a built-in fallback.
   - `profiles.go` creates a managed default profile on first GET, advertises managed/default/enabled fields, synchronizes manifest name/URL and clears validators when URL changes, permits only `{enabled: bool}` PATCH for managed profiles, rejects DELETE, and skips disabled entries in the subscription scheduler.
   - API tests: `default_subscription_api_test.go` covers create, enable status, and protected modify/delete; `default_subscription_test.go` validates manifest data.
   - Caveat: disabling controls scheduler updates; review whether the application flow also needs to block manual update/activate for a stopped managed profile, and ensure the desired product meaning is clear. Avoid coupling enablement to AutoUpdate.

3. **Windows installer desktop artifact**
   - `platforms/windows/src-tauri/installer-hooks.nsh` no longer calls the helper that created a desktop shortcut when absent. It refreshes only existing Clash shortcuts.
   - The user’s screenshot file name/type was not transcribed; no in-place reinstall was reproduced. Do not claim this conclusively fixes the screenshot symptom until the extra file is identified and a Windows overwrite install is tested.

4. **Windows app updater — NOT READY TO RELEASE**
   - `src/updater.rs` exposes Tauri commands for checking/installing via `tauri-plugin-updater`; `main.rs` registers them.
   - UI has an in-app check/install branch and localStorage auto-update preference via `ui/src/services/windows-updater.ts`.
   - `tauri.conf.json` now has the GitHub `latest.json` endpoint, configured public key, and `createUpdaterArtifacts: true`.
   - `TAURI_SIGNING_PRIVATE_KEY` is stored as a GitHub Actions secret; never print or copy its value. Windows Rust `cargo check` previously passed with the SDK linker environment.
   - Release workflow now expects Tauri v2's NSIS updater signature next to the `.exe` (the installer is reused as the updater artifact), and publishes the EXE URL in `latest.json`. This workflow change is not yet committed or CI-tested.
   - Do NOT claim Windows self-update works until a signed Windows build and manifest are released, then test updater end-to-end against a later version.

## Validation completed in this session

- App UI: `npm --prefix ".../Clash-App/ui" run check` passed: i18n catalog parity, Vue typecheck, Stylelint, color check, 48 Vitest files / 300 tests, Vite production build. Vite reports a >500 kB JS chunk warning.
- Core: `go test ./...` passed across all packages; `go vet ./...` passed.
- API test coverage for managed default profile passed.
- `cargo check --manifest-path platforms/windows/src-tauri/Cargo.toml` was attempted but failed before compilation because `cargo` is not installed/available in the environment.
- Plain `git diff --check` reports trailing whitespace on additions because files have CRLF line endings. Stylelint passes. Avoid blanket EOL conversions without checking existing repo conventions.

## Current published state (2026-12-31)

- Core commit `ffc694e` is pushed to `main`; Core Release `v0.1.0-dev.8` completed successfully with Windows/Linux/macOS assets and SHA256 files. App `build/core.lock` points to this published Core commit and its actual platform hashes.
- App commit `681bfbb` is pushed to `main`. App Release workflow `52791421287` completed successfully and published signed updater test release `v0.1.0-dev.9`; it contains the NSIS EXE, `.exe.sig`, and `latest.json`.
- Stable App Release workflow `52792298033` completed successfully and published `v0.1.1` with installer, signature, `latest.json`, and SHA256SUMS. Release is not draft and is not prerelease.
- Frontend `npm run check` passed: i18n/typecheck/style/color validation, all 48 test files / 300 tests, and Vite production build (large-chunk warning only). Core `go test ./...` passed. Tauri `cargo check` passed with Windows SDK paths configured. GitHub Windows CI built and signed the NSIS installer.
- Current workspace has only untracked local artifacts `build/SHA256SUMS.txt`, `build/core-lock-update/`, and `build/release-check/`; none were committed. Leave or remove only with an explicit cleanup request.
- Installer overwrite behavior has not been manually reproduced on the user's Windows desktop; the hook no longer creates a missing desktop shortcut.


## fnOS MCP / CLI state

- `fnos-cli` version `0.7.0`; `app --help` and `system info` worked. App-center `app list` failed because saved session is required. No fnOS application operation was performed. User said “update fns mcp”; clarify whether they mean update the fnOS CLI/skill, reconnect/authorize the NAS profile, or update the Clash package on the NAS. Do not guess or perform an app upgrade.
