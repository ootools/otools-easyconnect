# EasyConnect unified storage and private credentials

The user explicitly selected broker privateData for passwords on December 5, 2026. This replaces the earlier Keychain design. No legacy migration is needed.

The public profile data contains configuration and savePassword only. Optional privateData contains a password bound to the exact gateway, username and record revision. Ordinary edits preserve a valid password; changing the account/gateway, disabling saving, deleting or recreating a record clears the old password. OTPs never persist. Profiles and settings keep their existing localOnly policy.

The UI reads credentials with the owner-scoped broker get before connecting. Only connect RPC receives the password. Runtime configuration, profiles.save RPC, snapshots, exports and settings never contain credentials. Native service uses in-memory configuration and no Keychain persistence. Missing credentials open the existing password dialog. Storage errors use the existing error banner.

Approach: the user-selected broker privateData is the single persistent credential source. A separate Keychain copy adds no required capability. Existing encrypted broker storage and its owner access rules are reused.
