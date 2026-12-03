use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use omnirecovery::{AndroidScope, MediaType, ScanOptions, StorageProfile, Transport};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(
    version,
    about = "Local data recovery, authorized acquisition and forensic inspection"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    // Split the derived CLI builder into smaller stack frames while keeping flat command names.
    #[command(flatten)]
    Evidence(EvidenceCommand),
    #[command(flatten)]
    Device(DeviceCommand),
    #[command(flatten)]
    File(FileCommand),
}

#[derive(Subcommand)]
enum EvidenceCommand {
    /// Export verified encoded previews from a copied Android MiniThumbFile v3 cache.
    RecoverThumbdataV3 {
        source: PathBuf,
        destination: PathBuf,
    },
    /// Recover earlier MediaStore records from a previously acquired Android database and its WAL.
    RecoverAndroidMediaHistory {
        database: PathBuf,
        wal: PathBuf,
        destination: PathBuf,
    },
    /// Extract media that survives in an earlier Android export or an unencrypted iOS backup.
    RecoverPhoneBackupMedia {
        source: PathBuf,
        destination: PathBuf,
    },
    /// Inspect supported databases and collector reports in an acquired Android or iOS export.
    AnalyzeMobileExport {
        source: PathBuf,
        destination: PathBuf,
    },
    /// Run selected image engines and save individual results and a combined summary.
    ImageSuite {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long, value_enum, required = true, value_delimiter = ',')]
        engines: Vec<omnirecovery::ImageCheck>,
    },
    /// Decrypt a supplied WhatsApp backup with an installed wa-crypt-tools helper.
    DecryptWhatsapp {
        source: PathBuf,
        destination: PathBuf,
        #[arg(long)]
        key_file: PathBuf,
    },
    /// Run an installed ALEAPP or iLEAPP parser against a verified export copy.
    AnalyzeLeapp {
        #[arg(value_enum)]
        engine: omnirecovery::LeappEngine,
        input: PathBuf,
        destination: PathBuf,
        #[arg(long, value_enum, default_value = "fs")]
        format: omnirecovery::LeappInput,
        #[arg(long)]
        checkout: PathBuf,
        #[arg(long)]
        python: PathBuf,
        #[arg(long)]
        script_sha256: String,
    },
    /// Scan a raw disk or volume image for existing, deleted, hidden and signature-found media.
    ScanCombinedMedia {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value = "media", value_parser = ["media","photos","videos","audio"])]
        filter: String,
        /// Omit allocated files in known hidden paths from filesystem collection.
        #[arg(long)]
        exclude_hidden: bool,
        #[arg(long, default_value_t = 512)]
        sector_size: u32,
    },
    /// Recover candidates named by deleted directory entries across a raw disk or volume image.
    RecoverDeletedBatch {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value = "media", value_parser = ["media","photos","videos","audio","all"])]
        filter: String,
        /// Include reachable allocated hidden media and tag its provenance separately.
        #[arg(long)]
        include_hidden: bool,
        /// Filesystem start in bytes. Omit to inspect detected partitions.
        #[arg(long)]
        volume_offset: Option<u64>,
        #[arg(long, default_value_t = 512)]
        sector_size: u32,
    },
    /// List deleted files using the installed Sleuth Kit fls against a raw image copy.
    TskDeleted {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value_t = 0)]
        sector_offset: u64,
        #[arg(long, default_value_t = 512)]
        sector_size: u32,
    },
    /// Extract a deleted-file candidate listed by Sleuth Kit.
    TskRecover {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long)]
        address: String,
        #[arg(long)]
        source_sha256: String,
        #[arg(long, default_value_t = 0)]
        sector_offset: u64,
        #[arg(long, default_value_t = 512)]
        sector_size: u32,
    },
    /// List partitions from a raw image with the installed TestDisk helper.
    TestdiskList {
        image: PathBuf,
        destination: PathBuf,
    },
    /// Recover file candidates from a raw image with the installed PhotoRec helper.
    PhotorecCarve {
        image: PathBuf,
        destination: PathBuf,
        /// Limit signatures and recovered outputs to this file family.
        #[arg(long, default_value = "all", value_parser = ["all","media","photos","videos","audio","pdf","zip","doc","gif","tif","psd","mp3","flac","ogg","7z","rar"])]
        format: String,
    },
    /// Scan a raw image with bulk_extractor, Foremost or Scalpel.
    AnalyzeImage {
        #[arg(value_enum)]
        engine: omnirecovery::ImageEngine,
        image: PathBuf,
        destination: PathBuf,
        /// Custom signature file for Foremost or Scalpel.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Import a FQLite CASE JSON-LD report.
    ImportFqlite {
        report: PathBuf,
        destination: PathBuf,
    },
    /// Export a scanned finding using its original offset, length and recorded SHA-256 values.
    Recover {
        image: PathBuf,
        destination: PathBuf,
        #[arg(long, value_enum)]
        media: MediaType,
        #[arg(long)]
        offset: u64,
        #[arg(long)]
        length: u64,
        #[arg(long)]
        source_sha256: String,
        #[arg(long)]
        expected_sha256: String,
    },
    /// Create an expiring, device-bound firmware or sanitization review plan.
    PlanAction {
        #[arg(value_enum)]
        action: omnirecovery::SensitiveAction,
        destination: PathBuf,
        #[arg(long)]
        case: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        target_id: String,
        #[arg(long, requires = "vendor_sha256")]
        firmware: Option<PathBuf>,
        #[arg(long, requires = "firmware")]
        vendor_sha256: Option<String>,
    },
    /// Verify two distinct signatures for an exact wipe or firmware plan.
    VerifyApproval {
        ledger: PathBuf,
        plan: PathBuf,
        #[arg(long)]
        trust: PathBuf,
        #[arg(long)]
        expected_head: String,
    },
    /// Reassemble recorded raw image ranges and verify the original file digest.
    Reconstruct {
        image: PathBuf,
        manifest: PathBuf,
        destination: PathBuf,
    },
    /// Read from explicitly authorized Google cloud services.
    Cloud {
        #[command(subcommand)]
        command: CloudCommand,
    },
    /// Ask a local model or explicitly authorized HTTPS provider about aggregate scan metrics.
    AiTriage {
        image: PathBuf,
        #[arg(long)]
        model: String,
        #[arg(long, requires = "allow_remote")]
        remote_url: Option<String>,
        #[arg(long, requires = "remote_url")]
        allow_remote: bool,
    },
    /// Read structured records from a supported local export.
    Artifacts {
        source: PathBuf,
        #[arg(value_enum)]
        kind: omnirecovery::ArtifactKind,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Create an operator signing key and print its public key.
    CustodyKeygen { private_key: PathBuf },
    /// Sign and append a case event for an artifact.
    CustodyAppend {
        ledger: PathBuf,
        artifact: PathBuf,
        #[arg(long)]
        trust: PathBuf,
        #[arg(long)]
        private_key: PathBuf,
        #[arg(long)]
        actor: String,
        #[arg(long)]
        case: String,
        #[arg(long, value_enum)]
        action: omnirecovery::CustodyAction,
    },
    /// Verify every custody signature against a separately retained head hash.
    CustodyVerify {
        ledger: PathBuf,
        #[arg(long)]
        trust: PathBuf,
        #[arg(long)]
        expected_head: String,
    },
}

#[derive(Subcommand)]
enum DeviceCommand {
    /// List available Android MTP or trusted iOS file-sharing devices.
    PortableDevices {
        #[arg(value_enum)]
        transport: omnirecovery::PortableTransport,
    },
    /// List a device folder (empty folder ID selects its root).
    PortableList {
        #[arg(value_enum)]
        transport: omnirecovery::PortableTransport,
        device: String,
        #[arg(default_value = "")]
        folder: String,
    },
    /// Save an exposed file to a new local path and hash the downloaded bytes.
    PortableSave {
        #[arg(value_enum)]
        transport: omnirecovery::PortableTransport,
        device: String,
        file: String,
        target: PathBuf,
        #[arg(long)]
        expected_bytes: Option<u64>,
    },
    /// Diagnose installed mobile helpers and USB debugging authorization.
    DeviceDoctor {
        /// Include local installation paths and phone identifiers in diagnostic JSON.
        #[arg(long)]
        include_identifiers: bool,
    },
    /// Pair an Android device using its displayed local Wireless debugging code.
    PairAndroid { address: String },
    /// Connect to the device's advertised Wireless debugging address.
    ConnectAndroid { address: String },
    /// List completed captures in a selected backup folder.
    BackupHistory { directory: PathBuf },
    /// Detect iOS recovery or DFU mode without changing the device.
    IosRecoveryStatus,
    /// Request Recovery Mode on an explicitly selected trusted iOS device.
    IosEnterRecovery {
        id: String,
        #[arg(long)]
        confirm_id: String,
    },
    /// Request normal boot for an explicitly selected iOS Recovery Mode target.
    IosExitRecovery {
        ecid: String,
        #[arg(long)]
        confirm_id: String,
    },
    /// List connected Android fastboot USB targets.
    FastbootDevices,
    /// Open a display-only local Android screen mirror.
    MirrorAndroid {
        id: String,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
        #[arg(long, value_enum, default_value = "balanced")]
        profile: omnirecovery::MirrorProfile,
        #[arg(long, value_enum, default_value = "screen")]
        video: omnirecovery::MirrorVideo,
        #[arg(long, value_enum, default_value = "off")]
        audio: omnirecovery::MirrorAudio,
    },
    /// Inspect reported Android specs and shared storage.
    AndroidDetails {
        id: String,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
    },
    /// List devices exposed by a local USB transport helper.
    Devices { transport: Transport },
    /// Collect an authorized USB logical export into an existing destination directory.
    Acquire {
        transport: Transport,
        id: String,
        destination: PathBuf,
        #[arg(long, value_enum, default_value = "shared")]
        android_scope: AndroidScope,
        /// Collect the most complete supported logical phone capture with a verification receipt.
        #[arg(long, conflicts_with = "android_scope")]
        forensic: bool,
    },
    /// List files from a live Android category without copying their contents.
    BrowseAndroid {
        id: String,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
        #[arg(long, value_enum, default_value = "files")]
        category: omnirecovery::PhoneCategory,
        /// List direct children of a shared folder, including empty directories.
        #[arg(long)]
        folder: Option<String>,
    },
    /// Inspect accessible Android cache candidates. Supply a destination to validate and save recovered media.
    RecoverAndroidCaches {
        id: String,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
        #[arg(long, default_value = "internal")]
        volume: String,
        /// Limit discovery to immediate children of a selected shared folder.
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        destination: Option<PathBuf>,
        /// Stop trying sources after the first source yields verified media.
        #[arg(long)]
        first_success: bool,
    },
    /// Recover checksummed Gallery2 previews directly from a selected Android shared-storage region.
    RecoverLiveGalleryCache {
        id: String,
        region_path: String,
        destination: PathBuf,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
    },
    /// Find retained photos, videos and audio. A known SHA-256 and length can identify renamed copies.
    FindAndroidMediaCopies {
        id: String,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
        #[arg(long, default_value = "internal")]
        volume: String,
        /// Recursively search only this relative shared folder.
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, requires = "bytes")]
        sha256: Option<String>,
        #[arg(long, requires = "sha256")]
        bytes: Option<u64>,
    },
    /// Copy a single shared Android file to a new local destination and verify it.
    ExportAndroidFile {
        id: String,
        relative_path: String,
        destination: PathBuf,
        #[arg(long, value_enum, default_value = "android")]
        transport: Transport,
        #[arg(long, default_value = "internal")]
        volume: String,
        /// Refuse to save a copy that differs from an earlier finding.
        #[arg(long)]
        expected_sha256: Option<String>,
        #[arg(long)]
        expected_bytes: Option<u64>,
    },
    /// Create an encrypted archive from selected shared folders on an authorized USB phone.
    BackupAndroid {
        id: String,
        archive: PathBuf,
        #[arg(long = "folder", required = true, value_enum)]
        folders: Vec<omnirecovery::PhoneFolder>,
    },
    /// Deliver an encrypted OmniRecovery archive to an authorized Android USB phone.
    SendPhoneArchive {
        archive: PathBuf,
        id: String,
        #[arg(long)]
        confirm_id: String,
    },
}

#[derive(Subcommand)]
enum FileCommand {
    /// List deleted FAT32 short entries whose contiguous cluster spans are free.
    UndeleteFat32 {
        image: PathBuf,
        #[arg(long, default_value_t = 0)]
        volume_offset: u64,
    },
    /// Export one candidate from the exact FAT32 image examined earlier.
    RecoverFat32 {
        image: PathBuf,
        entry_offset: u64,
        destination: PathBuf,
        #[arg(long, default_value_t = 0)]
        volume_offset: u64,
        #[arg(long)]
        source_sha256: String,
        #[arg(long)]
        expected_sha256: Option<String>,
    },
    /// Copy and verify an existing image into a new capture directory.
    CloneImage {
        image: PathBuf,
        destination: PathBuf,
    },
    /// Read an exclusively opened, already read-only whole Linux block device.
    #[cfg(target_os = "linux")]
    CloneDisk {
        device: PathBuf,
        destination: PathBuf,
    },
    /// Recheck every data file against an acquisition manifest.
    VerifyAcquisition { directory: PathBuf },
    /// Restore a password-protected OmniRecovery file archive to a new directory.
    RestoreFiles {
        archive: PathBuf,
        destination: PathBuf,
    },
    /// Scan a regular raw or Android sparse image and emit a JSON findings report.
    Scan {
        image: PathBuf,
        /// Record the original storage type supplied by the operator.
        #[arg(long, value_enum, default_value = "auto")]
        storage: StorageProfile,
        /// Scan only this media type. By default scan all supported formats.
        #[arg(long, value_enum)]
        media: Option<MediaType>,
        /// Start at this zero-based logical byte offset.
        #[arg(long, default_value_t = 0)]
        offset: u64,
        /// Limit carving to this many bytes. By default scan to the end of the image.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
        length: Option<u64>,
    },
    /// Compare exact validated media hashes in two previously acquired images.
    Compare { before: PathBuf, after: PathBuf },
    /// Hash the accessible files in a previously acquired logical Android export.
    Inventory { directory: PathBuf },
    /// Compare the paths and content hashes in two previously acquired exports.
    CompareExports { before: PathBuf, after: PathBuf },
    /// Preview a bounded repair of a damaged standalone media or Office file.
    Repair {
        file: PathBuf,
        /// Original SHA-256 from a trusted backup or manifest.
        #[arg(long)]
        expected_sha256: Option<String>,
        /// Save a validated derivative into a new file.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Create an encrypted phone-transfer archive from a directory of existing files.
    BackupFiles {
        directory: PathBuf,
        archive: PathBuf,
    },
    /// Search filenames and categories under a selected local source.
    Catalog {
        source: PathBuf,
        #[arg(long, default_value = "")]
        query: String,
    },
    /// Hash an existing regular file and output JSON verification details.
    Verify { file: PathBuf },
    /// Serve bounded, read-only JSON-line requests under one local source.
    Agent { source: PathBuf },
}

#[derive(Subcommand)]
enum CloudCommand {
    /// List accessible items in Google Drive Trash.
    DriveTrash {
        #[arg(long)]
        page_token: Option<String>,
    },
    /// Download a Drive blob to a new local file.
    DriveDownload { id: String, destination: PathBuf },
    /// Create a Google Photos Picker session and print its selection URL.
    PhotosSession,
    /// List photos and videos selected in a Picker session.
    PhotosList {
        session: String,
        #[arg(long)]
        page_token: Option<String>,
    },
    /// Download one explicitly selected Photos item.
    PhotosDownload {
        session: String,
        id: String,
        destination: PathBuf,
        #[arg(long)]
        page_token: Option<String>,
    },
}

#[derive(serde::Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum AgentRequest {
    Scan {
        #[serde(default)]
        offset: u64,
        length: u64,
        media: Option<MediaType>,
    },
    Search {
        query: String,
        category: Option<omnirecovery::FileCategory>,
    },
    Verify {
        path: String,
    },
}

fn run_agent(source: &Path, mut output: impl Write) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = io::stdin().lock();
    let mut line = Vec::new();
    let mut scan_used = false;
    for _ in 0..1024 {
        line.clear();
        if (&mut input).take(4097).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.len() > 4096 {
            writeln!(output, "{{\"ok\":false,\"error\":\"request_too_large\"}}")?;
            break;
        }
        let response = match serde_json::from_slice::<AgentRequest>(&line) {
            Ok(AgentRequest::Search { query, category }) => {
                omnirecovery::catalogue(source, category, &query)
                    .ok()
                    .and_then(|report| serde_json::to_value(report).ok())
            }
            Ok(AgentRequest::Verify { path }) => omnirecovery::catalogue_file(source, &path)
                .and_then(|file| omnirecovery::verify_file(&file))
                .ok()
                .and_then(|report| serde_json::to_value(report).ok()),
            Ok(AgentRequest::Scan {
                offset,
                length,
                media,
            }) if !scan_used && (1..=32 * 1024 * 1024).contains(&length) => {
                scan_used = true;
                omnirecovery::scan_selected_media(
                    source,
                    ScanOptions {
                        offset,
                        length: Some(length),
                        storage: StorageProfile::Auto,
                    },
                    media,
                )
                .ok()
                .map(|mut report| {
                    let findings_returned = report.findings.len().min(200);
                    let findings_total = report.findings.len();
                    report.findings.truncate(findings_returned);
                    serde_json::json!({
                        "source_sha256": report.source_sha256,
                        "range": report.selected_range,
                        "observed_ranges_fully_scanned": report.observed_ranges_fully_scanned,
                        "findings_total": findings_total,
                        "findings": report.findings,
                        "triage": report.triage,
                    })
                })
            }
            _ => None,
        };
        let response = response.map_or_else(
            || serde_json::json!({"ok":false,"error":"request_rejected"}),
            |report| serde_json::json!({"ok":true,"report":report}),
        );
        serde_json::to_writer(&mut output, &response)?;
        writeln!(output)?;
        output.flush()?;
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let command = Cli::parse().command;
    // libmtp writes informational messages to C stdout, including during enumeration.
    // Keep those on stderr and preserve the original descriptor exclusively for JSON.
    #[cfg(unix)]
    let mut output: Box<dyn Write> = if matches!(
        &command,
        Command::Device(
            DeviceCommand::PortableDevices { .. }
                | DeviceCommand::PortableList { .. }
                | DeviceCommand::PortableSave { .. }
        )
    ) {
        use std::os::fd::AsFd;
        let json = std::fs::File::from(io::stdout().as_fd().try_clone_to_owned()?);
        if unsafe { libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) } == -1 {
            return Err(io::Error::last_os_error().into());
        }
        Box::new(json)
    } else {
        Box::new(io::stdout().lock())
    };
    #[cfg(not(unix))]
    let mut output = io::stdout().lock();
    match command {
        Command::Device(DeviceCommand::PortableDevices { transport }) => {
            serde_json::to_writer_pretty(&mut output, &transport.devices()?)?
        }
        Command::Device(DeviceCommand::PortableList {
            transport,
            device,
            folder,
        }) => serde_json::to_writer_pretty(&mut output, &transport.list(&device, &folder)?)?,
        Command::Device(DeviceCommand::PortableSave {
            transport,
            device,
            file,
            target,
            expected_bytes,
        }) => serde_json::to_writer_pretty(
            &mut output,
            &transport.save(&device, &file, &target, expected_bytes)?,
        )?,
        Command::Evidence(EvidenceCommand::RecoverThumbdataV3 {
            source,
            destination,
        }) => {
            let report =
                omnirecovery::thumbdata::recover_thumbdata_v3(&source, &destination, |_, _, _| {})?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::RecoverAndroidMediaHistory {
            database,
            wal,
            destination,
        }) => {
            let report = omnirecovery::android_media_history::recover_android_media_history(
                &database,
                &wal,
                &destination,
                |_, _, _| {},
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::RecoverPhoneBackupMedia {
            source,
            destination,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::phone_media::recover_backup_media(
                    &source,
                    &destination,
                    |_, _, _| {},
                )?,
            )?;
        }
        Command::Evidence(EvidenceCommand::AnalyzeLeapp {
            engine,
            input,
            destination,
            format,
            checkout,
            python,
            script_sha256,
        }) => {
            let report = omnirecovery::analyze_leapp(
                engine,
                format,
                &input,
                &checkout,
                &python,
                &script_sha256,
                &destination,
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::ScanCombinedMedia {
            image,
            destination,
            filter,
            exclude_hidden,
            sector_size,
        }) => {
            let report = omnirecovery::combined_media_scan_with_progress(
                &image,
                &destination,
                &filter,
                None,
                sector_size,
                !exclude_hidden,
                |_| {},
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::RecoverDeletedBatch {
            image,
            destination,
            filter,
            include_hidden,
            volume_offset,
            sector_size,
        }) => {
            let report = omnirecovery::recover_deleted_batch_with_progress(
                &image,
                &destination,
                &filter,
                volume_offset,
                sector_size,
                include_hidden,
                |_| {},
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::TskDeleted {
            image,
            destination,
            sector_offset,
            sector_size,
        }) => {
            let report =
                omnirecovery::tsk_deleted(&image, &destination, sector_offset, sector_size)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::TskRecover {
            image,
            destination,
            address,
            source_sha256,
            sector_offset,
            sector_size,
        }) => {
            let report = omnirecovery::tsk_recover(
                &image,
                &destination,
                sector_offset,
                sector_size,
                &address,
                &source_sha256,
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::TestdiskList { image, destination }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::testdisk_list(&image, &destination)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::PhotorecCarve {
            image,
            destination,
            format,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::photorec_carve_format(&image, &destination, &format)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::AnalyzeImage {
            engine,
            image,
            destination,
            config,
        }) => {
            let report = omnirecovery::analyze_raw_features(
                engine,
                &image,
                &destination,
                config.as_deref(),
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::AnalyzeMobileExport {
            source,
            destination,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::analyze_mobile_export(&source, &destination)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::ImageSuite {
            image,
            destination,
            engines,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::analyze_image_suite(&image, &destination, &engines)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::ImportFqlite {
            report,
            destination,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::import_fqlite_report(&report, &destination)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::Recover {
            image,
            destination,
            media,
            offset,
            length,
            source_sha256,
            expected_sha256,
        }) => {
            let finding = omnirecovery::export_recovery(
                &image,
                &source_sha256,
                media,
                offset,
                length,
                &expected_sha256,
                &destination,
            )?;
            serde_json::to_writer_pretty(&mut output, &finding)?;
        }
        Command::Device(DeviceCommand::PairAndroid { address }) => {
            let code = Zeroizing::new(rpassword::prompt_password("Android pairing code: ")?);
            omnirecovery::pair_android_wifi(&address, &code)?;
            serde_json::to_writer_pretty(&mut output, &serde_json::json!({"status": "paired"}))?;
        }
        Command::Device(DeviceCommand::ConnectAndroid { address }) => {
            omnirecovery::connect_android_wifi(&address)?;
            serde_json::to_writer_pretty(&mut output, &serde_json::json!({"status": "connected"}))?;
        }
        Command::Device(DeviceCommand::BackupHistory { directory }) => {
            serde_json::to_writer_pretty(&mut output, &omnirecovery::capture_history(&directory)?)?
        }
        Command::Device(DeviceCommand::IosRecoveryStatus) => {
            serde_json::to_writer_pretty(&mut output, &omnirecovery::ios_recovery_status()?)?
        }
        Command::Device(DeviceCommand::IosEnterRecovery { id, confirm_id }) => {
            if id != confirm_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "confirm-id must match the selected device",
                )
                .into());
            }
            omnirecovery::ios_enter_recovery(&id)?;
            serde_json::to_writer_pretty(
                &mut output,
                &serde_json::json!({"status": "recovery_transition_requested"}),
            )?;
        }
        Command::Device(DeviceCommand::IosExitRecovery { ecid, confirm_id }) => {
            if ecid != confirm_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "confirm-id must match the selected ECID",
                )
                .into());
            }
            omnirecovery::ios_exit_recovery(&ecid)?;
            serde_json::to_writer_pretty(
                &mut output,
                &serde_json::json!({"status": "normal_boot_requested"}),
            )?;
        }
        Command::Device(DeviceCommand::DeviceDoctor {
            include_identifiers,
        }) => {
            let diagnosis = omnirecovery::diagnose_devices();
            let report = if include_identifiers {
                serde_json::to_value(diagnosis)?
            } else {
                diagnosis.redacted()
            };
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::FastbootDevices) => {
            serde_json::to_writer_pretty(&mut output, &omnirecovery::android_fastboot_devices()?)?
        }
        Command::Device(DeviceCommand::AndroidDetails { id, transport }) => {
            let details = omnirecovery::inspect_android_details(transport, &id)?;
            serde_json::to_writer_pretty(&mut output, &details)?;
        }
        Command::Device(DeviceCommand::MirrorAndroid {
            id,
            transport,
            profile,
            video,
            audio,
        }) => {
            let options = omnirecovery::MirrorOptions {
                profile,
                video,
                audio,
            };
            if !omnirecovery::start_android_preview(transport, &id, options)?
                .wait()?
                .success()
            {
                return Err(io::Error::other("the scrcpy window exited with an error").into());
            }
            serde_json::to_writer_pretty(
                &mut output,
                &serde_json::json!({"status": "mirror_closed"}),
            )?;
        }
        Command::Evidence(EvidenceCommand::PlanAction {
            action,
            destination,
            case,
            model,
            target_id,
            firmware,
            vendor_sha256,
        }) => {
            omnirecovery::make_action_plan(
                action,
                &case,
                &model,
                &target_id,
                firmware.as_deref().zip(vendor_sha256.as_deref()),
                &destination,
            )?;
            serde_json::to_writer_pretty(
                &mut output,
                &serde_json::json!({"plan": destination, "status": "awaiting_signed_request_and_approval"}),
            )?;
        }
        Command::Evidence(EvidenceCommand::VerifyApproval {
            ledger,
            plan,
            trust,
            expected_head,
        }) => {
            let report =
                omnirecovery::verify_action_approval(&ledger, &trust, &expected_head, &plan)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::Reconstruct {
            image,
            manifest,
            destination,
        }) => {
            let report = omnirecovery::reconstruct_file(&image, &manifest, &destination)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::Cloud { command }) => {
            let token = Zeroizing::new(rpassword::prompt_password("Google OAuth access token: ")?);
            match command {
                CloudCommand::DriveTrash { page_token } => serde_json::to_writer_pretty(
                    &mut output,
                    &omnirecovery::google_drive_trash(&token, page_token.as_deref())?,
                )?,
                CloudCommand::DriveDownload { id, destination } => serde_json::to_writer_pretty(
                    &mut output,
                    &omnirecovery::google_drive_download(&token, &id, &destination)?,
                )?,
                CloudCommand::PhotosSession => serde_json::to_writer_pretty(
                    &mut output,
                    &omnirecovery::google_photos_session(&token)?,
                )?,
                CloudCommand::PhotosList {
                    session,
                    page_token,
                } => serde_json::to_writer_pretty(
                    &mut output,
                    &omnirecovery::google_photos_list(&token, &session, page_token.as_deref())?,
                )?,
                CloudCommand::PhotosDownload {
                    session,
                    id,
                    destination,
                    page_token,
                } => serde_json::to_writer_pretty(
                    &mut output,
                    &omnirecovery::google_photos_download(
                        &token,
                        &session,
                        &id,
                        page_token.as_deref(),
                        &destination,
                    )?,
                )?,
            }
        }
        Command::Evidence(EvidenceCommand::AiTriage {
            image,
            model,
            remote_url,
            allow_remote: _,
        }) => {
            let scan = omnirecovery::scan(&image)?;
            let report = omnirecovery::ai_triage(&scan, &model, remote_url.as_deref())?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::DecryptWhatsapp {
            source,
            destination,
            key_file,
        }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::decrypt_whatsapp_backup(&source, &key_file, &destination)?,
            )?;
        }
        Command::Evidence(EvidenceCommand::Artifacts {
            source,
            kind,
            limit,
        }) => {
            let report = omnirecovery::inspect_artifact(&source, kind, limit)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Evidence(EvidenceCommand::CustodyKeygen { private_key }) => {
            let public_key = omnirecovery::generate_custody_key(&private_key)?;
            serde_json::to_writer_pretty(
                &mut output,
                &serde_json::json!({ "public_key": public_key }),
            )?;
        }
        Command::Evidence(EvidenceCommand::CustodyAppend {
            ledger,
            artifact,
            trust,
            private_key,
            actor,
            case,
            action,
        }) => {
            let head = omnirecovery::append_custody(
                &ledger,
                &trust,
                &private_key,
                &actor,
                &case,
                action,
                &artifact,
            )?;
            serde_json::to_writer_pretty(&mut output, &head)?;
        }
        Command::Evidence(EvidenceCommand::CustodyVerify {
            ledger,
            trust,
            expected_head,
        }) => {
            let head = omnirecovery::verify_custody(&ledger, &trust, &expected_head)?;
            serde_json::to_writer_pretty(&mut output, &head)?;
        }
        Command::File(FileCommand::UndeleteFat32 {
            image,
            volume_offset,
        }) => {
            let report = omnirecovery::scan_fat32_deleted(&image, volume_offset)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::RecoverFat32 {
            image,
            entry_offset,
            destination,
            volume_offset,
            source_sha256,
            expected_sha256,
        }) => {
            let report = omnirecovery::recover_fat32_deleted(
                &image,
                volume_offset,
                entry_offset,
                &source_sha256,
                expected_sha256.as_deref(),
                &destination,
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::Devices { transport }) => {
            serde_json::to_writer_pretty(&mut output, &omnirecovery::detect_devices(transport)?)?;
        }
        Command::Device(DeviceCommand::Acquire {
            transport,
            id,
            destination,
            android_scope,
            forensic,
        }) => {
            let report = if forensic {
                omnirecovery::acquire_phone_clone(transport, &id, &destination)?
            } else {
                omnirecovery::acquire_device(transport, &id, android_scope, &destination)?
            };
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::CloneImage { image, destination }) => {
            let report = omnirecovery::acquire_image(&image, &destination)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        #[cfg(target_os = "linux")]
        Command::File(FileCommand::CloneDisk {
            device,
            destination,
        }) => {
            let report = omnirecovery::acquire_disk(&device, &destination)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::VerifyAcquisition { directory }) => {
            let report = omnirecovery::verify_acquisition(&directory)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::BrowseAndroid {
            id,
            transport,
            category,
            folder,
        }) => {
            let report = match folder {
                Some(dir) if matches!(category, omnirecovery::PhoneCategory::Files) => {
                    omnirecovery::browse_android_directory(transport, &id, &dir)?
                }
                Some(_) => return Err("--folder requires the files category".into()),
                None => omnirecovery::browse_android_files(transport, &id, category)?,
            };
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::RecoverAndroidCaches {
            id,
            transport,
            volume,
            folder,
            destination,
            first_success,
        }) => {
            let listing = omnirecovery::scan_android_volume(
                transport,
                &id,
                omnirecovery::PhoneCategory::CacheRemnants,
                &volume,
                folder.as_deref(),
                false,
            )?;
            let stage = destination
                .as_deref()
                .map(|d| {
                    tempfile::Builder::new()
                        .prefix("android-cache-recovery-")
                        .tempdir_in(d)
                })
                .transpose()?;
            let mut run = omnirecovery::recover_cache_candidates(
                transport,
                &id,
                &listing,
                stage.as_ref().map(|t| t.path()),
                first_success,
            )?;
            run.report["device"] = serde_json::json!(id);
            if let Some(stage) = stage {
                std::fs::write(
                    stage.path().join("cache-recovery.json"),
                    serde_json::to_vec_pretty(&run.report)?,
                )?;
                run.report["output"] = serde_json::json!(stage.keep());
            }
            serde_json::to_writer_pretty(&mut output, &run.report)?;
        }
        Command::Device(DeviceCommand::RecoverLiveGalleryCache {
            id,
            region_path,
            destination,
            transport,
        }) => {
            let report = omnirecovery::recover_live_gallery_cache(
                transport,
                &id,
                &region_path,
                &destination,
                |_, _, _| {},
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::FindAndroidMediaCopies {
            id,
            transport,
            volume,
            folder,
            name,
            sha256,
            bytes,
        }) => {
            let report = omnirecovery::find_android_media_copies(
                transport,
                &id,
                &volume,
                folder.as_deref(),
                name.as_deref(),
                sha256.as_deref().zip(bytes),
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::ExportAndroidFile {
            id,
            relative_path,
            destination,
            transport,
            volume,
            expected_sha256,
            expected_bytes,
        }) => {
            let report = omnirecovery::export_verified_volume_file(
                transport,
                &id,
                &volume,
                &relative_path,
                &destination,
                expected_sha256.as_deref(),
                expected_bytes,
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::BackupAndroid {
            id,
            archive,
            folders,
        }) => {
            let password = read_new_backup_password()?;
            let report = omnirecovery::backup_android_folders(&id, &folders, &archive, &password)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::Device(DeviceCommand::SendPhoneArchive {
            archive,
            id,
            confirm_id,
        }) => {
            if id != confirm_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "confirm the exact receiving phone ID",
                )
                .into());
            }
            let report = omnirecovery::deliver_phone_archive(&archive, &id)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::RestoreFiles {
            archive,
            destination,
        }) => {
            let password = Zeroizing::new(rpassword::prompt_password(
                "Backup passphrase (leave blank for an unencrypted archive): ",
            )?);
            let report = omnirecovery::restore_files(&archive, &destination, &password)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::Scan {
            image,
            storage,
            media,
            offset,
            length,
        }) => {
            let report = omnirecovery::scan_selected_media(
                &image,
                ScanOptions {
                    storage,
                    offset,
                    length,
                },
                media,
            )?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::Compare { before, after }) => {
            let report = omnirecovery::compare(&before, &after)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::Inventory { directory }) => {
            let report = omnirecovery::inventory(&directory)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::CompareExports { before, after }) => {
            let report = omnirecovery::compare_exports(&before, &after)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::Repair {
            file,
            expected_sha256,
            output: destination,
        }) => {
            let report = if let Some(destination) = destination {
                omnirecovery::export_repair(&file, expected_sha256.as_deref(), &destination)?
            } else {
                omnirecovery::preview_repair(&file, expected_sha256.as_deref())?.report
            };
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::BackupFiles { directory, archive }) => {
            let password = read_new_backup_password()?;
            let report = omnirecovery::backup_files(&directory, &archive, &password)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
        }
        Command::File(FileCommand::Catalog { source, query }) => {
            serde_json::to_writer_pretty(
                &mut output,
                &omnirecovery::catalogue(&source, None, &query)?,
            )?;
        }
        Command::File(FileCommand::Verify { file }) => {
            serde_json::to_writer_pretty(&mut output, &omnirecovery::verify_file(&file)?)?;
        }
        Command::File(FileCommand::Agent { source }) => return run_agent(&source, output),
    }
    writeln!(output)?;
    Ok(())
}

fn read_new_backup_password() -> io::Result<Zeroizing<String>> {
    let password = Zeroizing::new(rpassword::prompt_password("Backup passphrase: ")?);
    let confirmation = Zeroizing::new(rpassword::prompt_password("Repeat passphrase: ")?);
    if *password != *confirmation {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "passphrases do not match",
        ));
    }
    Ok(password)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("omnirecovery: {error}");
            ExitCode::FAILURE
        }
    }
}
