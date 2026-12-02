# Upstream and licensing

- Application source: https://github.com/class-undefined/easy-connect
- Fixed commit: `2b39587d82341c58f159ec0508985ca95de20709`
- Engine copied from `vendor/ec-compat` without the GPUI desktop application.
- Engine origin: https://github.com/Axfff/hkustgz-connect, upstream reference commit retained in its provenance files.
- License expression: **GPL-3.0-only AND AGPL-3.0-only**. Engine license texts and provenance remain in `vendor/ec-compat`.
- Local changes: interactive SMS authentication continuation, explicit resend/cancel hooks, and disabling unsafe plaintext legacy renewal by default. Exact modifications are recorded in local git history.
- TUN forwarding uses the MIT-licensed tun2proxy crate; platform adapter source is original.
- UI is independently written, inspired by LocalSend layout/color conventions, without its brand assets.
