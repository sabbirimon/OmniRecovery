# Current architecture

The preview is a Rust library and CLI, a Tauri desktop application using HTML/JavaScript, and a native Kotlin Android companion. This describes the current implementation; the more extensive [assurance architecture](docs/architecture.md) remains a design target.

```mermaid
flowchart TD
    UI[Tauri UI] --> IPC[Typed Rust command handlers]
    CLI[CLI and bounded stdio] --> Core[Rust library]
    IPC --> Core
    Core --> Transport[ADB / iOS / camera adapters]
    Core --> Scanner[Image scanning / verification / repair]
    Core --> Artifact[SQLite / text / Telegram parsers]
    Core --> Worker[Installed external engines with limits]
    Core --> Hashes[Acquisition manifests and JSON]
    Core --> Advice[Projected metrics to optional model]
    Android[Kotlin app] --> Picker[Android SAF document providers]
    Android --> Backup[Portable file archive]
    Backup --> Core
```

The desktop's selected filesystem paths remain in Rust state. JS supplies typed source slots and operation parameters. Blocking work runs outside the UI thread. External parsers are subprocesses, not a qualified OS sandbox. Per-device windows have isolated workspace state; persistent cross-window job scheduling remains open.

The Android companion uses native document-provider access and Java cryptographic primitives for the portable archive format. Selected-file inspection is implemented in pure Kotlin. There is no shared Rust mobile binding, iOS client, secure network pairing service or mobile inference runtime yet.

Target service boundaries include device connection, acquisition jobs, parser workers, recovery, transactional case storage, reporting and AI policy/execution. They should be introduced incrementally with stable schemas and migration tests. [Audit and module inventory](docs/PROJECT_AUDIT.md) · [Roadmap](docs/mobile-build-plan.md)

## Language choices across the project

The shared recovery engine, desktop command handlers, CLI, artifact parsers and case verification use Rust. These run the same parsing and hashing code on Windows, Linux and macOS. Device operations use the transport-specific device identifier throughout. Group jobs run at most two workers concurrently. Android property collection sends one allowlisted batch over ADB.

The desktop webview owns navigation, device selection, progress and result presentation. It passes typed parameters to Rust. The Android companion remains Kotlin for document pickers and Android permission handling. SQLite and specialized forensic helpers retain their upstream implementations. PiRogue PCAPNG conversion runs the upstream Python tool with the native TShark decoder. Adding a second Go engine would duplicate the Rust API without a measured benefit.

Measure end-to-end time, bytes processed, peak RSS, missed items and cancellation latency on fixed inputs before porting a parser or adding workers. Compare identical output hashes or records. For hardware tests record device model, transport and OS. Keep USB latency, disk I/O and CPU parsing time as separate measurements.
