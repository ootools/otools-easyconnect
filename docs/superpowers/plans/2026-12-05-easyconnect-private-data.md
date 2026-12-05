# EasyConnect Private Data Implementation Plan

> **For agentic workers:** Use executing-plans inline on the existing main checkout. Continue the interrupted integration.

**Goal:** Finish EasyConnect unified storage with owner-only privateData passwords.

**Architecture:** Broker profiles/settings remain the persistent configuration. A small client wrapper coordinates broker updates and native RPC. Native service requires a per-connect password and retains only in-memory configuration.

**Tech Stack:** Existing Vue/TypeScript, published OTools SDK, Rust service.

**Spec:** ../specs/2026-12-05-easyconnect-private-data-design.md

## Constraints and review focus

- No migration, parent-repository changes, pushes or release work.
- Preserve localOnly declarations and demo mode.
- Reject stale credential revisions and changed identities. Clear credentials when saving is disabled or a record is deleted/recreated.
- Ordinary edits preserve a valid password. Unknown fields and OTPs never enter privateData.
- No native Keychain reads/writes. Startup configuration and snapshots contain no passwords.
- Reuse prior verification; rerun checks only when affected by new changes.

## Task 1: Broker password codec

Files: src/profileStore.ts; tests/private-password.test.mjs.

- [x] Add/run failing tests for private-only writes, ordinary edits, account changes, clearing, bound reads, CAS conflicts and list pagination.
- [x] Implement saveProfile(profile, password?), getPassword(profile), savePassword(profile, password) with identity/revision checks and complete pagination.
- [x] Verify new/affected storage tests.

## Task 2: Client and native wiring

Files: src/profileClient.ts; src/App.vue; src/components/ProfileForm.vue; src/components/PasswordDialog.vue; native/service/src/supervisor.rs; native/service/src/lib.rs; native/service/Cargo.toml; Cargo.lock.

- [x] Add/run failing client tests: persistence before native calls, no credentials in profiles.save, explicit/saved passwords only in connect, broker errors prevent native calls.
- [x] Wire the wrapper into App; retain demo and missing-password dialog.
- [x] Replace unfinished Keychain tests with per-connect password tests; remove Keychain code/dependency.
- [x] Update storage copy.

## Task 3: Verification

- [x] Run affected Node tests, typecheck and production build.
- [x] Run affected Rust unit/integration tests offline/locked and inspect formatting/diff.
- [x] Record results/limitations and leave changes uncommitted.

## Verification evidence (2026-12-05)

- New private password tests: 11 passed (red before implementation; green after).
- New client tests: 8 passed. Rechecked with the 6 affected original broker/CAS tests after final client typing change: 14 passed.
- Real ProfileForm setup/save regression: 1 passed after reproducing the Vue reactive structuredClone failure.
- Native explicit-password unit tests: 2 passed, offline and locked.
- Native unordered broker configuration regression: 1 passed after an assertion failure reproduced the original behavior.
- Affected supervisor integration: 1 passed; configured port changes and EOF release verified without profiles.json.
- pnpm typecheck and pnpm build: passed after the final frontend changes.
- Existing host/sync/Remote Service and unrelated EasyConnect auth/proxy tests were not rerun. Earlier successful results remain applicable.

Limitations: no real VPN gateway connection or privileged TUN changes were performed. Existing ec-compat dead-code/workspace profile warnings remain. A diagnostic all-target cargo metadata request hit an uncached Windows-only dependency (anstyle-wincon) in offline mode; current-platform locked service tests passed after Cargo removed only the unused Keychain dependency from the lockfile. No dependency versions were upgraded.
