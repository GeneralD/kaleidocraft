// Live captions: the microphone goes to Apple's on-device speech recognition (SpeechAnalyzer,
// macOS 26 and later), and a line of text can be drawn into a bitmap with the system font.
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
#endif

/// What was heard, and how things are going. Written by the listening task, read by Rust.
/// Every write names the session (generation) it comes from and is checked against the newest
/// one under the same lock, so a session that has been replaced can no longer write into the
/// next one's results.
private final class Mailbox: @unchecked Sendable {
    private let lock = NSLock()
    private var generation = 0
    private var heard: [(String, Bool)] = []
    private var status = "idle"

    /// A new session starts: its results begin empty. An older one cannot come back.
    func begin(_ generation: Int, _ status: String) {
        lock.lock(); defer { lock.unlock() }
        guard generation >= self.generation else { return }
        self.generation = generation
        heard.removeAll()
        self.status = status
    }

    func push(_ generation: Int, _ text: String, _ final: Bool) {
        lock.lock(); defer { lock.unlock() }
        guard generation == self.generation else { return }
        heard.append((text, final))
    }

    func set(_ generation: Int, _ value: String) {
        lock.lock(); defer { lock.unlock() }
        guard generation == self.generation else { return }
        status = value
    }

    func pop() -> (String, Bool)? {
        lock.lock(); defer { lock.unlock() }
        return heard.isEmpty ? nil : heard.removeFirst()
    }

    func get() -> String {
        lock.lock(); defer { lock.unlock() }
        return status
    }
}

private let mailbox = Mailbox()

#if !KC_STUB
/// One listening session: the microphone, the recognizer and the task reading its results.
/// Whoever ends it (the user, a language change, a failure) calls `shutdown`, which is safe to
/// call any number of times and from any thread, and which stops all of it without waiting.
@available(macOS 26.0, *)
private final class Session: @unchecked Sendable {
    private let lock = NSLock()
    private var closed = false
    let engine = AVAudioEngine()
    let analyzer: SpeechAnalyzer
    let input: AsyncStream<AnalyzerInput>.Continuation
    private var reader: Task<Void, Error>?

    init(analyzer: SpeechAnalyzer, input: AsyncStream<AnalyzerInput>.Continuation) {
        self.analyzer = analyzer
        self.input = input
    }

    /// Open the microphone, unless the session was ended in the meantime.
    func start() throws {
        lock.lock(); defer { lock.unlock() }
        guard !closed else { throw CancellationError() }
        engine.prepare()
        try engine.start()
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
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        let reader = self.reader
        lock.unlock()
        guard first else { return }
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
    private var task: Task<Void, Never>?
    private var session: Session?

    // Every start and every stop is a new generation: a task of an older one may still be
    // running, and must neither open the microphone nor write into the mailbox (which checks).

    func start(_ localeID: String) {
        lock.lock()
        generation += 1
        let mine = generation
        let (oldTask, oldSession) = (task, session)
        session = nil
        lock.unlock()
        oldTask?.cancel()
        oldSession?.shutdown()
        mailbox.begin(mine, "preparing:Starting")
        let started = Task { [self] in
            do {
                try await run(localeID, mine)
            } catch {
                // Stopping cancels the task on purpose; only a real failure of the current session is reported.
                guard !(error is CancellationError) else { return }
                mailbox.set(mine, "error:\(error.localizedDescription)")
            }
        }
        lock.lock()
        // A stop that came in meanwhile has already moved on; this task is then stale.
        if generation == mine { task = started } else { started.cancel() }
        lock.unlock()
    }

    func stop() {
        lock.lock()
        generation += 1
        let mine = generation
        let (oldTask, oldSession) = (task, session)
        (task, session) = (nil, nil)
        lock.unlock()
        oldTask?.cancel()
        oldSession?.shutdown()
        mailbox.begin(mine, "idle")
    }

    private func microphoneAllowed() async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: return true
        case .notDetermined: return await AVCaptureDevice.requestAccess(for: .audio)
        default: return false
        }
    }

    /// Make the session the current one, unless a newer start or a stop came first.
    private func publish(_ session: Session, _ generation: Int) -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard self.generation == generation else { return false }
        self.session = session
        return true
    }

    private func report(_ status: String, _ generation: Int) {
        mailbox.set(generation, status)
    }

    private func run(_ localeID: String, _ generation: Int) async throws {
        report("preparing:Waiting for microphone access", generation)
        guard await microphoneAllowed() else {
            report("error:Microphone access is off. Allow KaleidoCraft in System Settings > Privacy & Security > Microphone.", generation)
            return
        }
        let wanted = localeID.isEmpty ? Locale.current : Locale(identifier: localeID)
        guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) else {
            report("error:Speech recognition does not know this language (\(wanted.identifier)).", generation)
            return
        }
        let transcriber = SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            report("preparing:Downloading the speech model", generation)
            try await request.downloadAndInstall()
        }
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
            report("error:Speech recognition has no audio format it can use.", generation)
            return
        }
        let (stream, input) = AsyncStream.makeStream(of: AnalyzerInput.self)
        let session = Session(analyzer: SpeechAnalyzer(modules: [transcriber]), input: input)
        let micFormat = session.engine.inputNode.outputFormat(forBus: 0)
        guard micFormat.sampleRate > 0, let converter = AVAudioConverter(from: micFormat, to: format) else {
            report("error:No microphone is available.", generation)
            return
        }
        session.engine.inputNode.installTap(onBus: 0, bufferSize: 4096, format: micFormat) { buffer, _ in
            let room = AVAudioFrameCount(Double(buffer.frameLength) * format.sampleRate / micFormat.sampleRate) + 16
            guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return }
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
        // From here on the session owns the microphone, and whatever way out this function
        // takes ends the session.
        defer { session.shutdown() }
        guard publish(session, generation) else { throw CancellationError() }

        let reader = Task {
            for try await result in transcriber.results {
                mailbox.push(generation, String(result.text.characters), result.isFinal)
            }
        }
        session.attach(reader)
        try session.start()
        try await session.analyzer.start(inputSequence: stream)
        report("listening", generation)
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
public func kc_captions_start(_ locale: UnsafePointer<CChar>) {
    #if !KC_STUB
    if #available(macOS 26.0, *) { listener.start(String(cString: locale)) }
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

/// The next thing heard: its length in bytes, or -1 when there is nothing new.
@_cdecl("kc_captions_poll")
public func kc_captions_poll(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32, _ final: UnsafeMutablePointer<Bool>) -> Int32 {
    guard let (text, done) = mailbox.pop() else { return -1 }
    final.pointee = done
    return copy(text, into: buffer, capacity)
}

/// "idle", "listening", "preparing:<what>" or "error:<why>".
@_cdecl("kc_captions_status")
public func kc_captions_status(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int32) -> Int32 {
    copy(mailbox.get(), into: buffer, capacity)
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
