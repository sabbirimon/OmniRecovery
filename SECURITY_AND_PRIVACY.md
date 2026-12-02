# Current security and privacy boundaries

The preview uses selected local sources and separate derived outputs, regular-file/no-follow checks, bounded parser inputs, fixed SQLite queries and acquisition hashes. Existing archive readers and extraction code enforce format/path/size constraints. See the [threat model](docs/threat-model.md) for the target assurance profile.

WhatsApp decryption copies the owner-supplied key into temporary private staging, clears inherited environment variables except selected OS/PATH variables, suppresses helper stderr, bounds stdout/time/output size, checks SQLite and source/output hashes, and publishes only successful results. Keys are excluded from provenance. The installed helper and its dependencies are trusted code. Temporary removal is not guaranteed forensic secure erasure; SSDs, paging and crash dumps need host controls. Windows ACL and external-process isolation are not yet qualified.

Device Doctor's default exported JSON omits raw helper errors, paths, versions that can contain paths, device names and identifiers. Detailed values remain in the local UI. The CLI `--include-identifiers` switch deliberately includes detailed information; review it before sharing. A redacted ZIP/log collection workflow remains planned.

Desktop local advice projects aggregate metrics or diagnostic codes to a loopback Ollama service. No evidence bytes, raw messages, keys or device IDs are included. The model has no tools. A typed multi-step planner/executor, OS network isolation, mobile model and secure mobile pairing remain unimplemented. An explicitly selected remote provider is supported only by the existing CLI scan-advice route.

OS-backed credential stores, encrypted transactional case vault, named authenticated users, RBAC, hardware MFA, dual-person enforcement, retention/legal hold, complete SBOM, signed updates and worker sandboxing remain open assurance work. Existing signed CLI custody events do not make unsigned desktop logs equivalent to authenticated case custody.

Imported data and external documents are untrusted content. They cannot authorize system operations, transmission of private evidence, broader permissions or arbitrary commands. Vulnerability reporting and release-hardening processes should be completed before production forensic use.
