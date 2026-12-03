# Agent and automation interface

## Desktop recovery assistant

Open **AI investigation**, choose an acquired image or an authorized Android phone, then choose how to run the examination.

| Execution mode | What happens |
| --- | --- |
| Automatic | Runs every supported check for the selected source. An optional planner can order checks. If local planning fails, the built-in order runs and the report records the fallback. |
| Semi-automatic | Select **Preview proposed plan**, review the ordered checks, deselect any you want to skip, then choose **Run selected checks**. The desktop validates this selection again before execution. |
| Manual | Select **List available checks**, select individual checks, then run them. This mode uses the built-in checklist without a model. |

**AI off** is the default. Open **Toolbox → Manage models** to see which models are installed, their disk sizes and a recommendation based on host RAM. Start Ollama on the computer, enter a model tag and choose **Download model**. The dashboard shows progress for the current layer and lets you cancel. Select an installed model as the default for the command workspace, AI investigation and local result guidance. Switch back to **AI off** at any time. Removing a model requires confirmation and affects other programs that use the same Ollama installation. Inference speed and memory use depend on the hardware and context length.

In **Automatic → Local Ollama**, choose the source, then enable **Save copies** to recover files. Under **Allow tools for this run**, the verification worker can reread recovered files and check them against their recorded hashes. The reference worker can fetch the public PhotoRec or Android manual over HTTPS. Its result identifies a live excerpt or a saved offline note. Selecting an output folder starts the approved run. Both worker permissions reset for the next run. The local model receives counts and worker IDs. The app saves worker outcomes alongside the evidence in `local-model-review.json`.

| Host RAM | Suggested model | Approximate download |
| --- | --- | --- |
| Under 12 GiB or unknown | `qwen2.5:0.5b` | 398 MB |
| 12–23 GiB | `qwen2.5:1.5b` | 986 MB |
| 24 GiB or more | `qwen2.5:3b` | 1.9 GB |

For example, `ollama pull qwen2.5:0.5b` installs the smallest profile. These are optional downloads. You can choose another installed local model. [0.5B](https://ollama.com/library/qwen2.5:0.5b) · [1.5B](https://ollama.com/library/qwen2.5:1.5b) · [3B](https://ollama.com/library/qwen2.5:3b)

The local planner receives source-specific check names. The scanner executes the validated plan. A second local inference coordinates the approved workers or, when no worker applies, ranks up to two follow-up suggestions. It receives aggregate counters for matches, incomplete or unavailable checks, and verified copies. The executor writes `investigation.json`; the model’s recommendations and status are stored in `local-model-review.json`. An unavailable reviewer does not discard the examination. [Ollama structured output](https://docs.ollama.com/capabilities/structured-outputs)

For another provider, select **Local or external chat completions endpoint** and enter a model ID and chat-completions URL. A loopback HTTP endpoint supports local compatible servers. An explicitly selected HTTPS endpoint receives the available check names and its optional API token when you request a model plan. Evidence and completed-job counts stay local. The separate **Explain an existing result** action uses Ollama with aggregate scan metrics or connection status codes.

The scan-only image investigation checks validated signatures and deleted FAT32 entries at offset zero. When saving copies, the image plan can extract all file types identified by deleted filesystem records across detected partitions and check media signatures. The filesystem step reports unreadable volumes, skipped records and candidate hashes. Reused clusters may hold different content. For a custom sector offset, sector size, or extraction of other file types, use low-level recovery. Android phone checks inspect accessible shared files, including trash. Earlier backups and storage images are alternative sources when a file has been permanently deleted from a phone.

## Type a workspace command

Choose **Toolbox → AI chat** or press **⌘K** on Mac or **Ctrl+K** on Windows and Linux. Type `recover deleted audio from "/path/to/card.dd"` to open recovery with the audio filter and that image selected. Other examples include `browse phone photos`, `open settings` and `Set USB refresh interval to 10 seconds`. **Browse commands and settings** lets you filter by workspace, find a control or choose a valid preference value. Review the proposed actions and choose **Apply plan**. Exports use the destination picker and operation-specific confirmations in the workspace.

The command parser works offline with AI off. For local model questions, select an installed Ollama model. A vision-capable model can receive a reduced, re-encoded preview of a JPEG or PNG you explicitly attach. The public-reference commands retrieve selected recovery documentation without transmitting case material.

## Proposed case-service integrations

The following concepts describe the design for a future case service.

| Mode | Input | Execution |
| --- | --- | --- |
| Solo | Named examiner selects a case and recipe | Deterministic scan, validation and derivative storage within the case. Sensitive operations still require a second authorized person |
| Autonomous | Examiner approves a versioned recipe and grants a service identity a case-scoped run | The scheduler runs only listed steps, with bounded retries, time, bytes, memory, output and concurrency |
| Custom agent | Local model or external orchestrator with a scoped integration identity | Propose a typed plan or submit allowed jobs inside an active grant. Integration is local in the air gap and uses the approved lab gateway on the isolated network |

## Operations

| Operation | Inputs | Output |
| --- | --- | --- |
| `inspect_case` | Granted case ID, optional cursor | Policy-filtered metadata and opaque object IDs |
| `propose_plan` | Case ID, immutable evidence IDs, recipe ID and typed parameters | Canonical plan digest, required permissions, resource estimate and known limits |
| `start_job` | Plan digest, scoped grant and idempotency key | Job ID and a durable accepted or denied decision |
| `job_status`, `cancel_job` | Job ID and case scope | Bounded state and counters, or an audited cancellation request |
| `list_findings` | Case and job IDs, explicit field projection and page size | Policy-filtered candidate IDs, ranges, confidence and validation reasons |

Operations carry a protocol version and structured result codes. Accept schema-validated data with strict size limits and reject unknown action types, parameter fields and unsupported versions. The gateway resolves paths and storage identities server-side. An integration may not request a shell, raw source handle, arbitrary read or write path, dynamic executable plugin, credential, unrestricted evidence bytes or external URL. The default finding projection contains bounded counts, recovery status, allowed technical metadata and opaque handles. Disclosing text, previews or evidence bytes requires an explicitly approved projection and sink that satisfies the handling policy. Model prompts, completions, embeddings and local inference caches inherit evidence handling labels if they contain or derive from case content.

## Delegation and replay

1. The examiner signs in with MFA and issues a revocable grant to a distinct integration identity. Bind tenant, case, evidence IDs, permitted recipes, quotas, output fields, expiry, policy version and sponsor. Job acceptance and result reads both enforce the grant. Revocation stops queued work and disables future I/O for active work within a tested revocation window.
2. The service compiles a plan with pinned engine, decoder and ruleset versions. Each step specifies read ranges or a bounded selection, format validators, output quotas, and partial-result policy. Deny cyclic plans and unbounded fan-out. Model-generated instructions and parsed evidence text are data. Neither can add tools, alter a grant, interpret policy, or change the approved plan.
3. Store derived candidates and provenance in the same case. Each result includes method version, absolute source extents, completeness, validator status and a reasoned confidence score. Deduplication preserves all observations. An optional model can suggest triage tags stored as separate, unverified annotations.
4. The service logs the grant, plan digest, job state, policy decisions, request ID and actor or sponsor. It records provenance of the local model version and configuration when used. Replay executes the recorded accepted plan without invoking the model. Timestamps, randomized ciphertext, signatures and operator events have separate nondeterministic records. Use deterministic finding manifests as the unit of comparison.

Sensitive operations have a separate human workflow. Autonomous work can continue within approved scope after device acquisition. A person may stop a job or narrow its scope. Resume uses the recorded grant and plan and rechecks current policy, inputs and quota. Models and their adapters never hold approval credentials, operator PINs or evidence vault keys.

## Runtime boundaries

The air-gap interface uses local IPC or stdio. Launch an approved model worker with no inherited secrets, network, filesystem authority beyond its signed model package, or access to unrelated jobs. A third-party agent launched outside that sandbox is a distinct egress risk and receives only the approved projection through the same gateway. A cloud model has no integration path in either government deployment profile. Lab integrations use short-lived authenticated workload credentials on the approved private segment. Both profiles enforce server-side quotas and audit outcomes when clients disconnect.

## Chat history and account backups

Select **AI investigation → Recover chat history and call records**. Open a WhatsApp text export or database, Messenger conversation JSON, Telegram Desktop JSON, Snapchat saved chat-history JSON, an Android SMS or call database, or an iPhone message or call database. The text transcript profile preserves numbered lines of an extracted UTF-8 transcript from imo or another app. Export results as JSON with their source SHA-256. Deleted or expired messages are available only when a supplied source still contains a record. For imo, request the account export in **Settings → Chats → Request Account Info**. [imo account export](https://imo.im/faq/Guide-of-requesting-account-info)

The Android companion can archive user-selected documents, chat exports and encrypted vault backup files. Open the vault with its original password manager and the matching credentials. The desktop evidence integrity tool verifies its SHA-256.

### Android cache recovery

In **AI investigation**, select a phone. The built-in, manual and model-assisted plans offer **Cache recovery**. A scan counts accessible candidates on each shared volume. Enable **Save recovered copies** to try Gallery2 regions, Android v3 thumbnail stores and standalone media in cache folders or `LOST.DIR`. Choose **Try every cache method** or **Stop after the first cache source yields verified media**. A failed parser or empty cache leaves the next method eligible. One cache may contain multiple previews. Success means a validated artifact was saved. Identifying a particular missing original requires additional evidence.

The investigation records the method, source path, errors and output counts. Each volume has its own output folder. The automatic run examines up to eight candidates per container format and 128 standalone files per volume. The v3 and standalone readers accept files up to 32 MiB each. The Gallery2 reader accepts internal shared-storage regions up to 256 MiB. Inaccessible folders and exhausted budgets can leave coverage partial. A JPEG poster frame can preserve the appearance of a video while its playback data is gone.

Open **Phone file manager → Recovery candidates → Preview** to inspect an individual readable source. The phone viewer accepts files up to 16 MiB. It shows images, supported audio or video, UTF-8 text, SQLite header fields and up to four images from supported thumbnail containers. Use **Choose destination and recover** on that tab to run the same methods directly, without setting up a model. Other binary files show their leading bytes. Playback depends on the desktop system codecs.

For a machine-readable inventory, run `omnirecovery recover-android-caches DEVICE_ID`. Supply `--destination FOLDER` to save copies and the JSON report, or add `--first-success` to stop after the first successful source. The optional `--folder` limits the inventory to direct children of one shared folder. Each saved run uses a new output directory.

On 3 December 2026, the CLI was exercised on a Samsung Galaxy A20s running Android 11 and a Sharp AQUOS R7 running Android 14. Each test used a disposable shared folder, a removed sample JPEG, a separately encoded thumbnail, a damaged Gallery region, a WAV stored twice without a file extension and an invalid object. On each phone the inventory saved zero files, first-success saved the thumbnail, and all-methods saved the thumbnail and one WAV. The recovered thumbnail matched the seeded preview bytes. A separate scan-only run with local Ollama on the Samsung completed the phone checks and saved no media. The Android 16 realme observation predates this implementation.
