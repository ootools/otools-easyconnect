# OTools EasyConnect macOS Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a self-contained macOS OTools plugin with concurrent VPN sessions, SMS challenges, independent and switchable SOCKS5, and a consent-based TUN helper, styled after LocalSend.

**Architecture:** Vue/TypeScript UI communicates over SDK-managed JSON-lines stdio to a Rust supervisor. Isolated Rust workers adapt pinned ec-compat with interactive authentication; an unprivileged tun2proxy process feeds the stable proxy while a restricted root helper owns network setup and rollback.

**Tech Stack:** Vue 3, Vite, TypeScript, npm SDK, Rust/Tokio/serde, vendored ec-compat, tun2proxy, macOS Keychain/utun/SystemConfiguration.

**Spec:** ../specs/2026-12-02-otools-easyconnect-design.md

## Global Constraints

- Repository: `/Users/admin/Documents/Repos/xyito/otools/otools-easyconnect`; direct local main, no worktree, no parent submodule pointer changes.
- User has approved implementation. Execute inline without another plan approval or execution-method question.
- Multiple live sessions; one current TUN exit; separate SOCKS5 per profile plus a stable selector.
- SMS is required, interactive and isolated per profile/attempt; no automatic repeated messages, no persisted OTP.
- No global certificate bypass, no plaintext credentials in argv/logs, no official-client binary dependency.
- macOS arm64 is first target. Unavailable credentials/admin authorization mean real-network or elevated tests must be reported as unverified.
- Use published npm SDK, self-contained theme, native sidecars, Chinese/English text; UI inspired by LocalSend.
- Never run root or change this computer's routes/DNS as part of automated tests. Test plans and cleanup against controlled fakes; real use requests native OS authorization.
- All runtime root operations use typed allowlisted requests, authenticated local IPC, a lease and cleanup journal.

## Review Focus

- Stale SMS replies after cancellation/reconnect must never authenticate the wrong attempt.
- Stable proxy must pin existing flows and reject new flows if the selected VPN is unavailable.
- Shutdown/reopen must not duplicate supervisors, orphan workers or silently lose network cleanup ownership.
- Partial route/DNS failures and existing competing routes must preserve third-party network state.
- Manifest/package must report actual platform support and never contain secrets or fake binaries.

## File map

- `native/service/src/{main,protocol,model,store,supervisor,worker,auth,proxy,resources,keychain,tun}.rs`: stdio API, validated profiles, persistence, workers, authentication, SOCKS/relay, policy and TUN control.
- `native/helper/src/{main,lib,plan,macos}.rs`: allowlisted elevated helper with lease/rollback; no account data.
- `native/tun/src/main.rs`: tun2proxy adapter, fd passing and cancellation.
- `vendor/ec-compat/`: fixed upstream engine and a documented interactive-auth patch.
- `src/{App.vue,styles.css,main.ts,types.ts,i18n.ts,host.ts,theme.ts}` plus `src/components/`: UI, SDK transport and interactive forms.
- `scripts/{build-native,pack-plugin,verify-plugin,smoke}.mjs`, `tests/`, `docs/`: build, packaging, integration smoke and evidence.

### Task 1: Validated native contract and independent repository

**Files:** Create `Cargo.toml`, `native/service/Cargo.toml`, `native/service/src/{lib,model,protocol,store}.rs`, `package.json`, `.gitignore`, `UPSTREAM.md`.

**Interfaces:** Produces serde Profile/Session/Challenge/Snapshot types, `Profile::validate`, `Store::open/save`, JSON-lines `Request { id, method, params }` and response/event envelopes. API methods: state.get, profile.save/delete, connection.connect/disconnect/select, auth.submit/resend/cancel, tun.enable/disable, settings.save.

- [ ] Write model/store tests: reject HTTP/non-host URLs, non-loopback bind, duplicate profile IDs, invalid route CIDRs, persisted passwords/OTP; atomic profile persistence round-trip.
- [ ] Run `cargo test -p otools-vpn-service --lib`; expect feature tests to fail before implementation.
- [ ] Implement schemas, validation and persistence; run the same tests, expect PASS.
- [ ] Pin and copy upstream source/licenses; initialize local main, commit only this repository's verified files.

### Task 2: Interactive Rust authentication and SMS

**Files:** Modify `vendor/ec-compat/src/engine/session.rs`; create `native/service/src/auth.rs` and authentication tests.

**Interfaces:** `AuthSession::start` returns authenticated or SMS challenge; `submit_code`, `resend`, `cancel` retain one HTTP/cookie session. Challenge keys include profile and generation; authentication completion produces AuthenticatedEngineSession.

- [ ] Add failing tests for SMS state classification, stable cookie/attempt ownership, leading-zero codes, cooldown, no duplicate send, cancellation and successful transition.
- [ ] Run focused auth tests; expect RED; implement pending authentication and complete/resume APIs.
- [ ] Run focused tests plus vendor auth tests; expect PASS. Never infer SMS success from password success or a cookie alone.
- [ ] Commit the tested authentication implementation with provenance notes.

### Task 3: Concurrent workers and actual SOCKS5 data path

**Files:** Create `native/service/src/{main,worker,supervisor,proxy,resources,keychain}.rs`, integration tests.

**Interfaces:** Supervisor owns one worker per profile, isolated challenges, plugin-scoped state and stable SOCKS listener. Worker events carry generation, state, socks address, resources and byte totals; worker secrets travel only over stdio. SOCKS resolves through the worker VPN stack.

- [ ] Write failing tests using controllable local SOCKS peers: new flows switch, old streams stay pinned, absent selected VPN rejects, per-profile challenge isolation and EOF cleanup.
- [ ] Run focused Rust integration tests; expect RED; implement workers, stdio RPC/events, native Keychain credentials, per-profile proxy and reconnect guards.
- [ ] Run all service tests and a real local TCP echo through the stable SOCKS selector; expect PASS without changing system networking.
- [ ] Commit verified supervisor and proxy changes.

### Task 4: macOS TUN helper and unprivileged forwarding

**Files:** Create `native/helper/`, `native/tun/`, `native/service/src/tun.rs`, tests and dry-run plans.

**Interfaces:** Helper accepts a validated owner-only session configuration, creates utun and transfers fd over authenticated Unix IPC; applies typed route/DNS plan, journals successful mutations, watches lease, and restores only owned state. vpn-tun consumes fd and uses tun2proxy to the stable SOCKS endpoint.

- [ ] Write failing unit tests for CIDR/command validation, protected gateway/loopback, partial-failure rollback, ownership checks and lease expiry.
- [ ] Run helper tests; expect RED; implement bounded system calls, helper IPC/authentication, native authorization launch, fd transfer and unprivileged tun runner.
- [ ] Run helper tests and `--dry-run` fixtures; build native binaries and run tun2proxy argument/self-check without root. Expect PASS; label elevated/system-routing tests unverified unless actually authorized and observed.
- [ ] Commit verified native TUN support and limitations.

### Task 5: LocalSend-inspired Vue UI and host adapter

**Files:** Create `src/`, `i18n/`, Vite/TS configs, `plugin.json`, `logo.svg`, UI logic tests.

**Interfaces:** Typed `VpnClient` connects SDK sidecar stdio, restores existing handle/snapshot, and exposes CRUD/connect/select/SMS/TUN/settings. Explicit `?demo=1` mode is isolated from production.

- [ ] Write failing tests for response correlation, chunked stdio, reopening snapshot, challenge binding, stale replies and secret-free config export.
- [ ] Run UI logic tests; expect RED; implement SDK adapter, standalone theme and accessible Vue components.
- [ ] Build/typecheck and visually inspect actual rendered UI: empty state, multiple connections, SMS dialog, create/edit form, settings and dark mode. Expect controls usable without clipped layout.
- [ ] Commit verified UI and bridge implementation.

### Task 6: Packaging, smoke tests and final review

**Files:** Create scripts, macOS packaging metadata, README, LICENSE/provenance, verification record and smoke fixtures.

**Interfaces:** `pnpm build:native`, `pnpm build`, `pnpm test`, `pnpm smoke`, `pnpm pack:plugin`, `pnpm verify:plugin` produce and validate actual macOS binaries and an installable development artifact; release gates reflect host platform rules.

- [ ] Add failing packaging checks: duplicate manifest aliases, path traversal, missing or wrong-architecture binaries, secret files and mismatched support flags.
- [ ] Implement scripts, run all targeted tests/builds, smoke supervisor JSON-lines and local proxy paths, inspect actual `.oplg` contents.
- [ ] Run final fresh-context review of changed repository, fix important findings with regression tests, then repeat relevant checks.
- [ ] Record exactly what is implemented, compiled, mocked, visually inspected, and not verified against a real VPN/admin TUN session. Commit local work; do not push, publish or alter parent pointers.
