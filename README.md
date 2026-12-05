# OTools EasyConnect

Independent OTools VPN plugin. macOS-first Rust implementation; work in progress.

## Configuration and credentials

Profiles and preferences use the host unified data API (easyconnect.profile.v1 and easyconnect.settings.v1). Both remain local-only. Native service configuration is in memory; no profiles.json or Keychain persistence is used, and no legacy migration is performed.

When Save password is enabled, the password is stored only in the profile record's privateData. It is bound to the gateway, username and record revision. Editing unrelated settings retains a valid password; changing accounts, disabling saving or deleting the profile clears it. Passwords are passed only in connect RPC, and SMS codes are never persisted.

Implementation decisions and scoped verification: [private-data design](docs/superpowers/specs/2026-12-05-easyconnect-private-data-design.md) and [implementation/verification record](docs/superpowers/plans/2026-12-05-easyconnect-private-data.md). Real-gateway and privileged TUN validation are not part of these automated checks.
