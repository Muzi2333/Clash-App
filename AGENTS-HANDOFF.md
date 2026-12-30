# Agent Handoff — Clash App / Core

Updated: 2026-12-30 23:18 +08:00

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

## Current uncommitted state

App changes include installer hook, Tauri updater Rust/main, ProfileSequenceEditor, locale catalogs, ProfilesPage, SettingsPage, runtime modes, styles, API types, `ProxyKeywordInput.vue`, `windows-updater.ts`, and public manifest. There is also unrelated untracked `build/SHA256SUMS.txt`; do NOT include it in a commit.

Core changes include gateway/profile changes and new default subscription source/tests.

No new commits or Release publication were performed for this batch. Latest prior App HEAD was `9e728a9`; Core HEAD was `cc7cafc` (check current git state before any operation).

## Next actions (recommended order)

1. Inspect final diffs; fix API state edge cases and add/update tests where needed.
2. Confirm proper interaction semantics for stopped managed profile and UI buttons (manual update/apply).
3. Obtain/build with Rust toolchain and run Tauri Windows bundle compile. Fix command/API errors before any updater Release changes.
4. Decide and safely provision Tauri signing key: public key in tracked config, private signing key only in GitHub Actions secret. Configure endpoint and `createUpdaterArtifacts`; update Release workflow to upload signed updater assets + manifest, and ensure stable vs prerelease selection works.
5. Build/test Windows installer; reproduce direct-overwrite issue and inspect actual desktop artifact name/type.
6. Build Core release with updated API, bump App `build/core.lock` and hashes from the actual published Core artifact, then build App release. Do not use stale sidecar binaries.
7. Run final checks and inspect Release assets/CI before reporting success.
8. Commit/push only when requested or clearly authorized by the current task; user said “GitHub build/release”, but verify signing and build prerequisites first. Never include `build/SHA256SUMS.txt` by accident.

## fnOS MCP / CLI state

- `fnos-cli` version `0.7.0`; `app --help` and `system info` worked. App-center `app list` failed because saved session is required. No fnOS application operation was performed. User said “update fns mcp”; clarify whether they mean update the fnOS CLI/skill, reconnect/authorize the NAS profile, or update the Clash package on the NAS. Do not guess or perform an app upgrade.
