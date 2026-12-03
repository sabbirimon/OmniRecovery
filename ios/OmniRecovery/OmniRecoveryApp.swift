import CryptoKit
import SwiftUI
import UniformTypeIdentifiers

@main
struct OmniRecoveryApp: App {
    var body: some Scene {
        WindowGroup { FileInspectorView() }
    }
}

struct Inspection {
    let filename: String
    let bytes: Int64
    let sha256: String

    static func read(_ url: URL) throws -> Inspection {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hash = SHA256()
        var count: Int64 = 0
        while let block = try handle.read(upToCount: 1024 * 1024), !block.isEmpty {
            hash.update(data: block)
            count += Int64(block.count)
        }
        return Inspection(filename: url.lastPathComponent, bytes: count,
                          sha256: hash.finalize().map { String(format: "%02x", $0) }.joined())
    }
}

struct FileInspectorView: View {
    @State private var picking = false
    @State private var working = false
    @State private var result: Inspection?
    @State private var failure: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Button("Choose file", systemImage: "doc.badge.plus") { picking = true }
                        .disabled(working)
                    if working { ProgressView("Calculating SHA-256…") }
                } footer: {
                    Text("Select a file in Files to check its size and SHA-256 fingerprint.")
                }
                if let result {
                    Section("File details") {
                        LabeledContent("Name", value: result.filename)
                        LabeledContent("Bytes", value: result.bytes.formatted())
                        VStack(alignment: .leading, spacing: 8) {
                            Text("SHA-256")
                            Text(result.sha256).font(.system(.footnote, design: .monospaced))
                                .textSelection(.enabled)
                        }
                        ShareLink(item: "\(result.filename)\n\(result.bytes) bytes\nSHA-256: \(result.sha256)") {
                            Label("Share file details", systemImage: "square.and.arrow.up")
                        }
                    }
                }
                Section("Support") {
                    Link("Check for updates on GitHub", destination: URL(string: "https://github.com/sabbirimon/OmniRecovery/releases")!)
                    Link("Report an issue on GitHub", destination: URL(string: "https://github.com/sabbirimon/OmniRecovery/issues/new")!)
                }
                if let failure { Section("Unable to read file") { Text(failure) } }
            }
            .navigationTitle("File inspector")
            .fileImporter(isPresented: $picking, allowedContentTypes: [.data]) { selection in
                do {
                    let url = try selection.get()
                    working = true
                    result = nil
                    failure = nil
                    Task { @MainActor in
                        defer { working = false }
                        do { result = try await Task.detached(priority: .userInitiated) { try Inspection.read(url) }.value }
                        catch { failure = error.localizedDescription }
                    }
                } catch {
                    if (error as NSError).code != NSUserCancelledError { failure = error.localizedDescription }
                }
            }
        }
    }
}
