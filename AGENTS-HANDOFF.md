# Agent Handoff — Clash App / Core

Updated: 2026-12-31 10:45 +08:00
工作区总览见 `../AGENTS-HANDOFF.md`（含目录地图、发布流程、本机环境与清理记录）。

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

2. **Managed default subscription**
   - `default-subscription.json` in App root stores the public manifest.
   - Core `internal/api/legacy/default_subscription.go` fetches/validates/caches GitHub raw JSON with a built-in fallback.
   - `profiles.go` creates a managed default profile on first GET, advertises managed/default/enabled fields, synchronizes manifest name/URL and clears validators when URL changes, permits only `{enabled: bool}` PATCH for managed profiles, rejects DELETE, and skips disabled entries in the subscription scheduler.
   - API tests: `default_subscription_api_test.go` covers create, enable status, and protected modify/delete; `default_subscription_test.go` validates manifest data.
   - Caveat: disabling controls scheduler updates only; manual update/activate/apply for a stopped managed profile still needs a product decision. Avoid coupling enablement to AutoUpdate.

3. **Windows installer desktop artifact**
   - `platforms/windows/src-tauri/installer-hooks.nsh` no longer calls the helper that created a desktop shortcut when absent. It refreshes only existing Clash shortcuts.
   - The user’s screenshot file name/type was not transcribed; no in-place reinstall was reproduced. Do not claim this conclusively fixes the screenshot symptom until the extra file is identified and a Windows overwrite install is tested.

4. **Windows app updater — signed artifacts published; end-to-end upgrade not yet tested**
   - `src/updater.rs` exposes Tauri commands for checking/installing via `tauri-plugin-updater`; `main.rs` registers them.
   - UI has an in-app check/install branch and localStorage auto-update preference via `ui/src/services/windows-updater.ts`.
   - `tauri.conf.json` has the GitHub `latest.json` endpoint, configured public key, and `createUpdaterArtifacts: true`.
   - `TAURI_SIGNING_PRIVATE_KEY` is stored as a GitHub Actions secret; never print or copy its value.
   - Release workflow expects Tauri v2's NSIS updater signature next to the `.exe` (the installer is reused as the updater artifact), publishes EXE + `.exe.sig` and generates `latest.json`. This is committed and CI-tested (`v0.1.0-dev.9`, `v0.1.1`).
   - Auto-update preference only persists to localStorage; startup/periodic checks, progress feedback and error states remain basic. Upgrade flow from `v0.1.1` to a later version is untested because no newer version exists yet.

## Validation completed

- App UI: `npm --prefix ".../Clash-App/ui" run check` passed: i18n catalog parity, Vue typecheck, Stylelint, color check, 48 Vitest files / 300 tests, Vite production build (Vite reports a >500 kB JS chunk warning only).
- Core: `go test ./...` passed across all packages; API test coverage for managed default profile passed.
- Tauri: `cargo check --manifest-path platforms/windows/src-tauri/Cargo.toml` passed with Windows SDK `LIB`/`INCLUDE` env set.
- GitHub Actions: Core Release run `52789622364` success; App `v0.1.0-dev.9` run `52791421287` success; App stable `v0.1.1` run `52792298033` success. Windows CI built and signed the NSIS installer.
- Plain `git diff --check` reports trailing whitespace on additions because files have CRLF line endings. Stylelint passes. Avoid blanket EOL conversions.

## Current published state (2026-12-31)

- Core commit `ffc694e` pushed to `main`; Core Release `v0.1.0-dev.8` is a pre-release with Windows/Linux/macOS assets and SHA256 files. Core stable remains `v0.1.0` (Latest).
- App `build/core.lock` points to Core `v0.1.0-dev.8` with its actual platform hashes.
- App commit `681bfbb` pushed; docs commit `c898964` updates this handoff. Release `v0.1.0-dev.9` (pre-release) contains NSIS EXE, `.exe.sig`, `latest.json`.
- Stable App Release `v0.1.1` (Latest, not draft) contains `Clash-Setup-0.1.1-win-x64.exe`, `.exe.sig`, `.sha256`, `latest.json`, `SHA256SUMS.txt`.
- `Clash-App/VERSION` and `Clash-Core/VERSION` still read `0.1.0`; release version is supplied by workflow dispatch input/tag.
- Untracked local artifacts (do NOT commit): `build/SHA256SUMS.txt`, `build/core-lock-update/`, `build/release-check/`.
- Workspace cleanup on 2026-12-31 moved several non-App/non-Win leftovers (sdk-layout, installers, duplicate Clash-for-fnos copy, logs) to the Recycle Bin; Clash-App and Clash-Win were excluded. `toolchain-gocache` was moved to the Recycle Bin and then manually restored by the user (~1.5 GB); keep it as a local Go build cache. See workspace handoff.

## Next steps

1. Test in-place overwrite install and identify the extra desktop artifact reported by the user.
2. Publish a newer App version to verify the updater end-to-end from `v0.1.1` (download → verify signature → install → restart).
3. Decide whether a stopped managed default profile should block manual update/activate/apply.
4. Improve automatic update policy (startup check timing, progress reporting, failures).
5. Clash-Win has 29 uncommitted files (+682/−225); resolve before considering any cleanup of legacy repos.

## fnOS MCP / CLI state

- `fnos-cli` version `0.7.0`; `app --help` and `system info` worked. App-center `app list` failed because saved session is required. No fnOS application operation was performed. Clarify whether “update fns mcp” means updating the CLI/skill, reconnecting/authorizing the NAS profile, or updating the Clash package on the NAS.
