import AVFoundation
import Foundation
import Speech

@main
struct Captions {
    static func main() async {
        let args = CommandLine.arguments
        guard args.count >= 2 else {
            fail("usage: leaf-captions <file> [locale]")
        }
        let url = URL(fileURLWithPath: args[1])
        let wanted = args.count >= 3 ? Locale(identifier: args[2]) : Locale.current
        guard #available(macOS 26.0, *) else {
            fail("captions need macOS 26 or later, where SpeechTranscriber is")
        }
        do {
            try await transcribe(url: url, locale: wanted)
        } catch {
            fail("transcription stopped: \(error.localizedDescription)")
        }
        exit(0)
    }

    @available(macOS 26.0, *)
    static func transcribe(url: URL, locale wanted: Locale) async throws {
        guard SpeechTranscriber.isAvailable else {
            fail("speech transcription isn't available on this Mac")
        }
        guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) else {
            fail("no on-device speech model for \(wanted.identifier)")
        }
        let transcriber = SpeechTranscriber(
            locale: locale,
            transcriptionOptions: [],
            reportingOptions: [],
            attributeOptions: [.audioTimeRange]
        )
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            emit(["status": "downloading the speech model for \(locale.identifier)"])
            try await request.downloadAndInstall()
        }
        let analyzer = SpeechAnalyzer(modules: [transcriber])
        let reader = Task {
            for try await result in transcriber.results {
                var words: [[String: Any]] = []
                for run in result.text.runs {
                    guard let range = run.audioTimeRange else { continue }
                    let text = String(result.text[run.range].characters)
                        .trimmingCharacters(in: .whitespacesAndNewlines)
                    if text.isEmpty { continue }
                    words.append([
                        "start": range.start.seconds,
                        "end": range.end.seconds,
                        "text": text,
                    ])
                }
                if !words.isEmpty {
                    emit(["words": words])
                }
            }
        }
        let file = try AVAudioFile(forReading: url)
        if let last = try await analyzer.analyzeSequence(from: file) {
            try await analyzer.finalizeAndFinish(through: last)
        } else {
            await analyzer.cancelAndFinishNow()
        }
        try await reader.value
    }

    static func emit(_ object: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let line = String(data: data, encoding: .utf8)
        else { return }
        print(line)
        fflush(stdout)
    }

    static func fail(_ message: String) -> Never {
        emit(["error": message])
        exit(1)
    }
}
