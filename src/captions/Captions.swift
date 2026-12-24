// Live captions: the microphone and/or the sound this Mac plays (the other people on a call) go to
// Apple's on-device speech recognition (SpeechAnalyzer, macOS 26 and later), each through a
// recognizer of its own, and a line of text can be drawn into a bitmap with the system font.
//
// SpeechAnalyzer has no Objective-C interface, so the Rust program cannot call it directly;
// this small file is built by build.rs into a static library and called through the C functions
// at the bottom. No decision lives here: Rust asks, this file listens, and Rust decides.
// Without a macOS 26 SDK, build.rs builds this file with KC_STUB and every call says "no".

import AppKit
import AVFoundation
import Foundation
#if !KC_STUB
import Speech
import ScreenCaptureKit
import CoreMedia
#endif

/// What was heard, and how things are going. Written by the listening task, read by Rust.
/// Every write names the session (generation) it comes from and is checked against the newest
/// one under the same lock, so a session that has been replaced can no longer write into the
/// next one's results.
private final class Mailbox: @unchecked Sendable {
    private let lock = NSLock()
    private var generation = 0
    /// What was heard, whether it is settled, and who said it: 0 the microphone, 1 the sound of this Mac.
    private var heard: [(String, Bool, Int32)] = []
    /// How each source (the microphone, the sound of this Mac) is doing.
    private var statuses: [String: String] = ["mic": "idle"]

    /// A new session starts: its results begin empty. An older one cannot come back.
    func begin(_ generation: Int, _ sources: [String], _ status: String) {
        lock.lock(); defer { lock.unlock() }
        guard generation >= self.generation else { return }
        self.generation = generation
        heard.removeAll()
        statuses = Dictionary(uniqueKeysWithValues: sources.map { ($0, status) })
    }

    func push(_ generation: Int, _ text: String, _ final: Bool, _ speaker: Int32) {
        lock.lock(); defer { lock.unlock() }
        guard generation == self.generation else { return }
        heard.append((text, final, speaker))
    }

    func set(_ generation: Int, _ source: String, _ value: String) {
        lock.lock(); defer { lock.unlock() }
        guard generation == self.generation else { return }
        statuses[source] = value
    }

    func pop() -> (String, Bool, Int32)? {
        lock.lock(); defer { lock.unlock() }
        return heard.isEmpty ? nil : heard.removeFirst()
    }

    /// One line for all sources: a failure of any is said first, then what is still getting ready.
    func get() -> String {
        lock.lock(); defer { lock.unlock() }
        let values = statuses.keys.sorted().compactMap { statuses[$0] }
        if let failed = values.first(where: { $0.hasPrefix("error:") }) {
            // One source failing while another still listens is not the end of the captions.
            return values.contains("listening") ? "partial:" + failed.dropFirst("error:".count) : failed
        }
        if let preparing = values.first(where: { $0.hasPrefix("preparing:") }) { return preparing }
        if !values.isEmpty, values.allSatisfy({ $0 == "listening" }) { return "listening" }
        return values.first ?? "idle"
    }
}

private let mailbox = Mailbox()

#if !KC_STUB
/// What is listened to: the microphone, or the sound this Mac plays.
private enum Source: String {
    case mic, system

    /// Who is heard through this source, as `Speaker::from_code` in captions/speakers.rs reads the
    /// number: 0 the person, 1 the others.
    var speaker: Int32 {
        switch self {
        case .mic: return 0
        case .system: return 1
        }
    }

    /// The sources a setting asks for (0 the microphone, 1 the sound of this Mac, 2 both).
    static func of(_ setting: Int32) -> [Source] {
        switch setting {
        case 1: return [.system]
        case 2: return [.mic, .system]
        default: return [.mic]
        }
    }
}

/// Turns the audio of a source into the format the recognizer wants, and hands it over.
@available(macOS 26.0, *)
private final class Feeder: @unchecked Sendable {
    private let target: AVAudioFormat
    private let input: AsyncStream<AnalyzerInput>.Continuation
    private var converter: AVAudioConverter?
    private var from: AVAudioFormat?

    init(target: AVAudioFormat, input: AsyncStream<AnalyzerInput>.Continuation) {
        self.target = target
        self.input = input
    }

    func feed(_ original: AVAudioPCMBuffer) {
        let buffer = Self.firstChannel(of: original)
        if converter == nil || from != buffer.format {
            converter = AVAudioConverter(from: buffer.format, to: target)
            from = buffer.format
        }
        guard let converter else { return }
        let room = AVAudioFrameCount(Double(buffer.frameLength) * target.sampleRate / buffer.format.sampleRate) + 16
        guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: room) else { return }
        var given = false
        var failure: NSError?
        converter.convert(to: out, error: &failure) { _, state in
            if given { state.pointee = .noDataNow; return nil }
            given = true
            state.pointee = .haveData
            return buffer
        }
        if failure == nil { input.yield(AnalyzerInput(buffer: out)) }
    }

    /// The voice-processed microphone can arrive with more than two channels (the voice first, the
    /// rest being what the processing works with), and no downmix is defined for those: take the
    /// first channel alone. Anything with one or two channels is left to the converter.
    private static func firstChannel(of buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer {
        guard buffer.format.channelCount > 2,
              let source = buffer.floatChannelData,
              let mono = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: buffer.format.sampleRate, channels: 1, interleaved: false),
              let out = AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: buffer.frameLength),
              let destination = out.floatChannelData else { return buffer }
        // A non-interleaved buffer keeps each channel apart; an interleaved one is spread by `stride`.
        let stride = buffer.stride
        let frames = Int(buffer.frameLength)
        (0..<frames).forEach { destination[0][$0] = source[0][$0 * stride] }
        out.frameLength = buffer.frameLength
        return out
    }
}

/// The sound this Mac plays (everything but this app's own), taken with ScreenCaptureKit: on a
/// call, that is the other people. It needs the "Screen & System Audio Recording" permission.
@available(macOS 26.0, *)
private final class SystemAudio: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    private let queue = DispatchQueue(label: "kc.captions.system-audio")
    private let handler: @Sendable (AVAudioPCMBuffer) -> Void
    private let onStop: @Sendable (Error) -> Void
    private let lock = NSLock()
    private var stream: SCStream?
    private var stopped = false

    init(handler: @escaping @Sendable (AVAudioPCMBuffer) -> Void, onStop: @escaping @Sendable (Error) -> Void) {
        self.handler = handler
        self.onStop = onStop
    }

    func start() async throws {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        guard let display = content.displays.first else { throw SystemAudioError.noDisplay }
        let config = SCStreamConfiguration()
        config.capturesAudio = true
        config.excludesCurrentProcessAudio = true
        config.channelCount = 1
        // Only the sound is wanted; the picture is kept as small and as slow as it can be.
        config.width = 2
        config.height = 2
        config.minimumFrameInterval = CMTime(value: 1, timescale: 2)
        let stream = SCStream(filter: SCContentFilter(display: display, excludingWindows: []), configuration: config, delegate: self)
        try stream.addStreamOutput(self, type: .audio, sampleHandlerQueue: queue)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
        guard keep(stream) else { throw CancellationError() }
        try await stream.startCapture()
        // A stop that came while the capture was starting could not end it yet: end it now.
        if isStopped() { try? await stream.stopCapture() }
    }

    private func isStopped() -> Bool {
        lock.lock(); defer { lock.unlock() }
        return stopped
    }

    /// The system ended the capture: the person stopped it from the sharing control, or it failed.
    func stream(_ stream: SCStream, didStopWithError error: Error) {
        guard !isStopped() else { return }
        onStop(error)
    }

    /// Remember the stream so that `stop` can end it; false when `stop` has already been called.
    private func keep(_ stream: SCStream) -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard !stopped else { return false }
        self.stream = stream
        return true
    }

    func stop() {
        lock.lock()
        stopped = true
        let stream = self.stream
        self.stream = nil
        lock.unlock()
        if let stream { Task { try? await stream.stopCapture() } }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sampleBuffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sampleBuffer.isValid, sampleBuffer.numSamples > 0,
              let description = sampleBuffer.formatDescription else { return }
        let format = AVAudioFormat(cmAudioFormatDescription: description)
        try? sampleBuffer.withAudioBufferList { list, _ in
            guard let pcm = AVAudioPCMBuffer(pcmFormat: format, bufferListNoCopy: list.unsafePointer) else { return }
            pcm.frameLength = AVAudioFrameCount(sampleBuffer.numSamples)
            handler(pcm)
        }
    }
}

private enum SystemAudioError: LocalizedError {
    case noDisplay
    var errorDescription: String? { "There is no screen to take the sound of this Mac from." }
}

/// One listening session: one source, the recognizer and the task reading its results.
/// Whoever ends it (the user, a language change, a failure) calls `shutdown`, which is safe to
/// call any number of times and from any thread, and which stops all of it without waiting.
@available(macOS 26.0, *)
private final class Session: @unchecked Sendable {
    private let lock = NSLock()
    private var closed = false
    let source: Source
    /// Only the microphone has an engine; a session of the other source must not touch it.
    let engine: AVAudioEngine?
    var system: SystemAudio?
    let analyzer: SpeechAnalyzer
    let input: AsyncStream<AnalyzerInput>.Continuation
    private var reader: Task<Void, Error>?

    init(source: Source, analyzer: SpeechAnalyzer, input: AsyncStream<AnalyzerInput>.Continuation) {
        self.source = source
        self.engine = source == .mic ? AVAudioEngine() : nil
        self.analyzer = analyzer
        self.input = input
    }

    /// Open the microphone, unless the session was ended in the meantime.
    func start() throws {
        lock.lock(); defer { lock.unlock() }
        guard !closed else { throw CancellationError() }
        engine?.prepare()
        try engine?.start()
    }

    /// The task reading the results. One that arrives after the session was ended is cancelled at once.
    func attach(_ reader: Task<Void, Error>) {
        lock.lock()
        let late = closed
        if !late { self.reader = reader }
        lock.unlock()
        if late { reader.cancel() }
    }

    func shutdown() {
        lock.lock()
        let first = !closed
        closed = true
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        let reader = self.reader
        lock.unlock()
        guard first else { return }
        system?.stop()
        input.finish()
        reader?.cancel()
        let analyzer = analyzer
        Task { await analyzer.cancelAndFinishNow() }
    }
}

@available(macOS 26.0, *)
private final class Listener: @unchecked Sendable {
    private let lock = NSLock()
    private var generation = 0
    private var tasks: [Task<Void, Never>] = []
    private var sessions: [Session] = []

    // Every start and every stop is a new generation: a task of an older one may still be
    // running, and must neither open the microphone nor write into the mailbox (which checks).

    func start(_ localeID: String, _ setting: Int32) {
        let sources = Source.of(setting)
        lock.lock()
        generation += 1
        let mine = generation
        let (oldTasks, oldSessions) = (tasks, sessions)
        (tasks, sessions) = ([], [])
        lock.unlock()
        oldTasks.forEach { $0.cancel() }
        oldSessions.forEach { $0.shutdown() }
        mailbox.begin(mine, sources.map(\.rawValue), "preparing:Starting")
        let started = sources.map { source in
            Task { [self] in
                do {
                    try await run(source, localeID, mine)
                } catch {
                    // Stopping cancels the task on purpose; only a real failure of the current session is reported.
                    guard !(error is CancellationError) else { return }
                    report(Self.failure(of: error), source, mine)
                }
            }
        }
        lock.lock()
        // A stop that came in meanwhile has already moved on; these tasks are then stale.
        if generation == mine { tasks = started } else { started.forEach { $0.cancel() } }
        lock.unlock()
    }

    func stop() {
        lock.lock()
        generation += 1
        let mine = generation
        let (oldTasks, oldSessions) = (tasks, sessions)
        (tasks, sessions) = ([], [])
        lock.unlock()
        oldTasks.forEach { $0.cancel() }
        oldSessions.forEach { $0.shutdown() }
        mailbox.begin(mine, [Source.mic.rawValue], "idle")
    }

    /// What is said when a source fails: the permission that is off has its own words.
    private static func failure(of error: Error) -> String {
        let ns = error as NSError
        let sck = ns.domain == SCStreamErrorDomain
        if sck && ns.code == SCStreamError.userDeclined.rawValue {
            return "error:Recording the sound of this Mac is off. Allow KaleidoCraft in System Settings > Privacy & Security > Screen & System Audio Recording."
        }
        if sck && ns.code == SCStreamError.userStopped.rawValue {
            return "error:Recording the sound of this Mac was stopped from the macOS sharing control. Switch the telop off and on again to listen again."
        }
        return "error:\(error.localizedDescription)"
    }

    private func microphoneAllowed() async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: return true
        case .notDetermined: return await AVCaptureDevice.requestAccess(for: .audio)
        default: return false
        }
    }

    /// Ask the system to take out of the microphone what this Mac itself plays. Without it the
    /// microphone hears the speakers, and the other people on a call come up as "my" words. It
    /// is what a call app does for its own microphone; it must be set before the format is read
    /// and before the engine starts. Other-audio ducking is kept to the minimum the API exposes.
    /// If the system refuses, returns the error so the caller can record the fallback to the plain
    /// microphone.
    private static func cancelEcho(on engine: AVAudioEngine) -> Error? {
        do {
            try engine.inputNode.setVoiceProcessingEnabled(true)
            engine.inputNode.voiceProcessingOtherAudioDuckingConfiguration =
                AVAudioVoiceProcessingOtherAudioDuckingConfiguration(enableAdvancedDucking: false, duckingLevel: .min)
            return nil
        } catch {
            return error
        }
    }

    /// Make the session a current one, unless a newer start or a stop came first.
    private func publish(_ session: Session, _ generation: Int) -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard self.generation == generation else { return false }
        sessions.append(session)
        return true
    }

    private func report(_ status: String, _ source: Source, _ generation: Int) {
        mailbox.set(generation, source.rawValue, status)
    }

    private func run(_ source: Source, _ localeID: String, _ generation: Int) async throws {
        if source == .mic {
            report("preparing:Waiting for microphone access", source, generation)
            guard await microphoneAllowed() else {
                report("error:Microphone access is off. Allow KaleidoCraft in System Settings > Privacy & Security > Microphone.", source, generation)
                return
            }
        }
        let wanted = localeID.isEmpty ? Locale.current : Locale(identifier: localeID)
        guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) else {
            report("error:Speech recognition does not know this language (\(wanted.identifier)).", source, generation)
            return
        }
        let transcriber = SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            report("preparing:Downloading the speech model", source, generation)
            try await request.downloadAndInstall()
        }
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
            report("error:Speech recognition has no audio format it can use.", source, generation)
            return
        }
        let (stream, input) = AsyncStream.makeStream(of: AnalyzerInput.self)
        let session = Session(source: source, analyzer: SpeechAnalyzer(modules: [transcriber]), input: input)
        let feeder = Feeder(target: format, input: input)
        switch source {
        case .mic:
            guard let engine = session.engine else { return }
            if let error = Self.cancelEcho(on: engine) {
                fputs("captions: voice processing unavailable (\(error.localizedDescription)); using raw microphone\n", stderr)
            }
            let micFormat = engine.inputNode.outputFormat(forBus: 0)
            guard micFormat.sampleRate > 0 else {
                report("error:No microphone is available.", source, generation)
                return
            }
            engine.inputNode.installTap(onBus: 0, bufferSize: 4096, format: micFormat) { buffer, _ in feeder.feed(buffer) }
        case .system:
            session.system = SystemAudio(
                handler: { feeder.feed($0) },
                onStop: { [weak session, self] error in
                    // This source ends; the other one, when there is one, keeps going.
                    report(Self.failure(of: error), .system, generation)
                    session?.shutdown()
                })
        }
        // From here on the session owns its source, and whatever way out this function
        // takes ends the session.
        defer { session.shutdown() }
        guard publish(session, generation) else { throw CancellationError() }

        let reader = Task {
            for try await result in transcriber.results {
                mailbox.push(generation, String(result.text.characters), result.isFinal, source.speaker)
            }
        }
        session.attach(reader)
        switch source {
        case .mic: try session.start()
        case .system: try await session.system?.start()
        }
        try await session.analyzer.start(inputSequence: stream)
        report("listening", source, generation)
        try await reader.value
    }
}

@available(macOS 26.0, *)
private let listener = Listener()
#endif

@_cdecl("kc_captions_available")
public func kc_captions_available() -> Bool {
    #if KC_STUB
    return false
    #else
    if #available(macOS 26.0, *) { return true }
    return false
    #endif
}

@_cdecl("kc_captions_start")
public func kc_captions_start(_ locale: UnsafePointer<CChar>, _ source: Int32) {
    #if !KC_STUB
    if #available(macOS 26.0, *) { listener.start(String(cString: locale), source) }
    #endif
}

@_cdecl("kc_captions_stop")
public func kc_captions_stop() {
    #if !KC_STUB
    if #available(macOS 26.0, *) { listener.stop() }
    #endif
}

private func copy(_ text: String, into buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32) -> Int32 {
    guard capacity > 0 else { return 0 }
    let bytes = Array(text.utf8.prefix(Int(capacity) - 1))
    for (i, b) in bytes.enumerated() { buffer[i] = CChar(bitPattern: b) }
    buffer[bytes.count] = 0
    return Int32(bytes.count)
}

/// The next thing heard: its length in bytes, or -1 when there is nothing new. `speaker` is who
/// said it: 0 the person (the microphone), 1 the others (the sound of this Mac).
@_cdecl("kc_captions_poll")
public func kc_captions_poll(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32, _ final: UnsafeMutablePointer<Bool>, _ speaker: UnsafeMutablePointer<Int32>) -> Int32 {
    guard let (text, done, who) = mailbox.pop() else { return -1 }
    final.pointee = done
    speaker.pointee = who
    return copy(text, into: buffer, capacity)
}

/// "idle", "listening", "preparing:<what>" or "error:<why>".
@_cdecl("kc_captions_status")
public func kc_captions_status(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32) -> Int32 {
    copy(mailbox.get(), into: buffer, capacity)
}

/// What this Mac says of its languages, one tab-separated line each: "region<TAB>JP" for the region
/// it is set to, and "preferred<TAB>ja-JP<TAB>JP" for each language it prefers, in its order, with
/// the region that language is most likely spoken in. `captions/language.rs` makes the choice.
private func macLanguages() -> String {
    guard #available(macOS 13, *) else { return "" }
    let region = Locale.current.region?.identifier ?? ""
    let preferred = Locale.preferredLanguages.map { "preferred\t\($0)\t\(likelyRegion(ofLanguageOf: $0))" }
    return (["region\t\(region)"] + preferred).joined(separator: "\n")
}

/// The region a language is most likely spoken in, from its language code alone ("en-JP" is English,
/// most likely in the US).
@available(macOS 13, *)
private func likelyRegion(ofLanguageOf tag: String) -> String {
    let code = Locale.Language(identifier: tag).languageCode?.identifier ?? ""
    let likely = Locale.Language(identifier: Locale.Language(identifier: code).maximalIdentifier)
    return likely.region?.identifier ?? ""
}

@_cdecl("kc_captions_languages")
public func kc_captions_languages(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32) -> Int32 {
    copy(macLanguages(), into: buffer, capacity)
}

private func color(_ rgba: UInt32) -> NSColor {
    NSColor(srgbRed: CGFloat((rgba >> 24) & 0xFF) / 255, green: CGFloat((rgba >> 16) & 0xFF) / 255, blue: CGFloat((rgba >> 8) & 0xFF) / 255, alpha: CGFloat(rgba & 0xFF) / 255)
}

/// The PostScript names of the fonts installed on this Mac, read once.
private let installedFonts: Set<String> = Set((CTFontManagerCopyAvailablePostScriptNames() as? [String]) ?? [])

/// The line in the look it is told (the font by its PostScript name, empty for the system font; the
/// colours as 0xRRGGBBAA; the edges, the shadow's blur and its drop as a part of the font size), wrapped to `maxWidth` pixels. Returns
/// RGBA with premultiplied alpha, top row first, to be released with `kc_captions_free`.
@_cdecl("kc_captions_raster")
public func kc_captions_raster(_ text: UnsafePointer<CChar>, _ maxWidth: Int32, _ fontPx: Int32, _ fontName: UnsafePointer<CChar>, _ textRGBA: UInt32, _ bandRGBA: UInt32, _ outlineRGBA: UInt32, _ outlineRatio: Float, _ outerRGBA: UInt32, _ outerRatio: Float, _ shadowRGBA: UInt32, _ shadowBlur: Float, _ shadowDown: Float, _ outWidth: UnsafeMutablePointer<Int32>, _ outHeight: UnsafeMutablePointer<Int32>) -> UnsafeMutablePointer<UInt8>? {
    let size = CGFloat(max(fontPx, 8))
    let hasBand = (bandRGBA & 0xFF) > 0
    let hasEdge = (outlineRGBA & 0xFF) > 0 && outlineRatio > 0
    let hasOuter = (outerRGBA & 0xFF) > 0 && outerRatio > 0
    let hasShadow = (shadowRGBA & 0xFF) > 0
    // Room for what is drawn beyond the letters: the wider edge (half of it is outside) and the shadow.
    let reach = CGFloat(max(hasOuter ? outerRatio : 0, hasEdge ? outlineRatio : 0)) / 2 + (hasShadow ? CGFloat(shadowBlur + abs(shadowDown)) : 0)
    let pad = (size * (hasBand ? 0.45 : 0.18 + reach)).rounded()
    let available = CGFloat(maxWidth) - 2 * pad
    guard available > size else { return nil }
    let paragraph = NSMutableParagraphStyle()
    paragraph.alignment = .center
    paragraph.lineBreakMode = .byWordWrapping
    let name = String(cString: fontName)
    // Only a font that is installed is asked for: for one that is merely downloadable, Core Text
    // goes to fetch it and may wait for the network (a build machine has none to offer).
    let font = (installedFonts.contains(name) ? NSFont(name: name, size: size) : nil) ?? NSFont.systemFont(ofSize: size, weight: .semibold)
    let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color(textRGBA), .paragraphStyle: paragraph]
    let attributed = NSAttributedString(string: String(cString: text), attributes: attributes)
    let options: NSString.DrawingOptions = [.usesLineFragmentOrigin, .usesFontLeading]
    let box = attributed.boundingRect(with: CGSize(width: available, height: .greatestFiniteMagnitude), options: options)
    let textWidth = Int(ceil(box.width)) + 2
    let width = textWidth + Int(2 * pad)
    let height = Int(ceil(box.height)) + Int(2 * pad)
    guard width > 0, height > 0, let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    if hasBand {
        context.setFillColor(color(bandRGBA).cgColor)
        context.addPath(CGPath(roundedRect: CGRect(x: 0, y: 0, width: width, height: height), cornerWidth: pad, cornerHeight: pad, transform: nil))
        context.fillPath()
    }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    let area = CGRect(x: pad, y: pad, width: CGFloat(textWidth), height: ceil(box.height))
    let line = attributed.string
    func draw(_ extra: [NSAttributedString.Key: Any]) {
        NSAttributedString(string: line, attributes: attributes.merging(extra) { $1 }).draw(with: area, options: options)
    }
    // Back to front: the wider edge, the edge, the letters. A positive stroke width draws only the
    // line along the letters (half of it outside), so each layer leaves the ones in front whole.
    // The shadow belongs to the rearmost layer; a glow (no drop) is drawn twice to be strong enough.
    // Round corners, or a wide edge grows spikes at the letters' sharp turns.
    context.setLineJoin(.round)
    context.setLineCap(.round)
    var layers: [() -> Void] = []
    if hasOuter { layers.append { draw([.strokeColor: color(outerRGBA), .strokeWidth: CGFloat(outerRatio) * 100]) } }
    if hasEdge { layers.append { draw([.strokeColor: color(outlineRGBA), .strokeWidth: CGFloat(outlineRatio) * 100]) } }
    layers.append { draw([:]) }
    if hasShadow {
        context.setShadow(offset: CGSize(width: 0, height: -CGFloat(shadowDown) * size), blur: CGFloat(shadowBlur) * size, color: color(shadowRGBA).cgColor)
        layers[0]()
        if shadowBlur > 0 && shadowDown == 0 { layers[0]() }
        context.setShadow(offset: .zero, blur: 0, color: nil)
        layers.removeFirst()
    }
    layers.forEach { $0() }
    NSGraphicsContext.restoreGraphicsState()
    guard let data = context.data else { return nil }
    let count = width * height * 4
    let out = UnsafeMutablePointer<UInt8>.allocate(capacity: count)
    out.update(from: data.assumingMemoryBound(to: UInt8.self), count: count)
    outWidth.pointee = Int32(width)
    outHeight.pointee = Int32(height)
    return out
}

@_cdecl("kc_captions_free")
public func kc_captions_free(_ pixels: UnsafeMutablePointer<UInt8>?) {
    pixels?.deallocate()
}
