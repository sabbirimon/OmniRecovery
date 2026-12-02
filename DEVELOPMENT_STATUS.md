# Development status

Updated 2026-12-01 for local 0.3.12 preview work. The starting release is 0.3.11 at `211fce7302ed16bd4f0558e652ac22fb77feffb1`.

The current work preserves the existing Rust/Tauri/Kotlin architecture. It delivers an audit and a tested subset of the first mobile/connectivity/chat milestones. It does not complete the full mobile forensic platform.

## Implemented in this change

- Device Doctor: selected helper paths, alternatives, ADB launch/version and USB authorization guidance; redacted default JSON export; dedicated desktop window.
- Owner-key WhatsApp crypt12/14/15 adapter through separately installed wa-crypt-tools. Sources are staged, successful SQLite output is checked and hashed, and failed unpublished output is discarded.
- Supported legacy/current Android WhatsApp text tables and Telegram Desktop JSON imports; bounded desktop search and JSON report export.
- Local-only desktop model advice over connection status codes or aggregate scan counts. It has no tool execution authority.
- Android selected-document inspection with header/name hints, full-file SHA-256 when within limits, exact duplicates and verified JSON report export.
- Native Android CI recipe, upstream revision/license records, third-party notices, user workflows and a detailed gap matrix.

## Validation and qualification

See [current validation](docs/validation-2026-12-01.md) for exact observed checks and fixture hashes. The [device matrix](DEVICE_COMPATIBILITY.md) separates host build checks from real-device validation. Test fixtures passing is not clean-machine Windows qualification.

## Remaining priority order

1. Controlled/bundled runtime delivery, Windows PnP/driver/service details, reconnect monitoring, redacted diagnostic ZIP and clean Windows Samsung/OEM tests.
2. Cancel/resume job state, device capability passport and acquisition coverage/error reporting.
3. Deeper WhatsApp conversation/attachment mapping, exact format detection, typed decryptor errors, encrypted iOS backup/Manifest mapping and chat viewer.
4. Telegram HTML and media, separate Signal backup adapters and SQLite sidecar/deleted-record recovery.
5. Persistent cases, mobile MediaStore/SD/OTG workflows, iOS companion and authenticated desktop pairing.
6. Typed AI planner, policy gate, deterministic executor and verifier, mobile inference and adversarial tests.
7. Broader disk/filesystem recovery, failing-media mapfiles, signed installers, SBOM and release qualification.

The detailed requirements and acceptance gates are in [the mobile build plan](docs/mobile-build-plan.md). Repo inventory reviews and adapter implementations are different statuses in [the integration inventory](docs/forensic-integrations.md).
