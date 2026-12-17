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
private final class Mailbox: @unchecked Sendable {
    private let lock = NSLock()
    private var heard: [(String, Bool)] = []
    private var status = "idle"

    func push(_ text: String, _ final: Bool) {
        lock.lock(); heard.append((text, final)); lock.unlock()
    }

    func pop() -> (String, Bool)? {
        lock.lock(); defer { lock.unlock() }
        return heard.isEmpty ? nil : heard.removeFirst()
    }

    func set(_ value: String) {
        lock.lock(); status = value; lock.unlock()
    }

    func get() -> String {
        lock.lock(); defer { lock.unlock() }
        return status
    }

    func clear() {
        lock.lock(); heard.removeAll(); lock.unlock()
    }
}

private let mailbox = Mailbox()

#if !KC_STUB
@available(macOS 26.0, *)
private final class Listener: @unchecked Sendable {
    private var task: Task<Void, Never>?
    private var engine: AVAudioEngine?

    func start(_ localeID: String) {
        stop()
        mailbox.clear()
        mailbox.set("preparing:Starting")
        task = Task { [self] in
            do {
                try await run(localeID)
            } catch {
                // Stopping cancels the task on purpose; only a real failure is reported.
                guard !(error is CancellationError) else { return }
                mailbox.set("error:\(error.localizedDescription)")
            }
        }
    }

    func stop() {
        task?.cancel()
        task = nil
        if let engine {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
        }
        engine = nil
        mailbox.set("idle")
    }

    private func microphoneAllowed() async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: return true
        case .notDetermined: return await AVCaptureDevice.requestAccess(for: .audio)
        default: return false
        }
    }

    private func run(_ localeID: String) async throws {
        mailbox.set("preparing:Waiting for microphone access")
        guard await microphoneAllowed() else {
            mailbox.set("error:Microphone access is off. Allow KaleidoCraft in System Settings > Privacy & Security > Microphone.")
            return
        }
        let wanted = localeID.isEmpty ? Locale.current : Locale(identifier: localeID)
        guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) else {
            mailbox.set("error:Speech recognition does not know this language (\(wanted.identifier)).")
            return
        }
        let transcriber = SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults], attributeOptions: [])
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            mailbox.set("preparing:Downloading the speech model")
            try await request.downloadAndInstall()
        }
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
            mailbox.set("error:Speech recognition has no audio format it can use.")
            return
        }
        let analyzer = SpeechAnalyzer(modules: [transcriber])
        let (stream, input) = AsyncStream.makeStream(of: AnalyzerInput.self)

        let engine = AVAudioEngine()
        let micFormat = engine.inputNode.outputFormat(forBus: 0)
        guard micFormat.sampleRate > 0, let converter = AVAudioConverter(from: micFormat, to: format) else {
            mailbox.set("error:No microphone is available.")
            return
        }
        engine.inputNode.installTap(onBus: 0, bufferSize: 4096, format: micFormat) { buffer, _ in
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
        engine.prepare()
        try engine.start()
        self.engine = engine

        let reader = Task {
            for try await result in transcriber.results {
                mailbox.push(String(result.text.characters), result.isFinal)
            }
        }
        try await analyzer.start(inputSequence: stream)
        mailbox.set("listening")
        defer {
            input.finish()
            reader.cancel()
        }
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

/// The line as white text on a rounded dark band, wrapped to `maxWidth` pixels. Returns RGBA
/// with premultiplied alpha, top row first, to be released with `kc_captions_free`.
@_cdecl("kc_captions_raster")
public func kc_captions_raster(_ text: UnsafePointer<CChar>, _ maxWidth: Int32, _ fontPx: Int32, _ outWidth: UnsafeMutablePointer<Int32>, _ outHeight: UnsafeMutablePointer<Int32>) -> UnsafeMutablePointer<UInt8>? {
    let size = CGFloat(max(fontPx, 8))
    let pad = (size * 0.45).rounded()
    let available = CGFloat(maxWidth) - 2 * pad
    guard available > size else { return nil }
    let style = NSMutableParagraphStyle()
    style.alignment = .center
    style.lineBreakMode = .byWordWrapping
    let attributed = NSAttributedString(string: String(cString: text), attributes: [
        .font: NSFont.systemFont(ofSize: size, weight: .semibold),
        .foregroundColor: NSColor.white,
        .paragraphStyle: style,
    ])
    let options: NSString.DrawingOptions = [.usesLineFragmentOrigin, .usesFontLeading]
    let box = attributed.boundingRect(with: CGSize(width: available, height: .greatestFiniteMagnitude), options: options)
    let textWidth = Int(ceil(box.width)) + 2
    let width = textWidth + Int(2 * pad)
    let height = Int(ceil(box.height)) + Int(2 * pad)
    guard width > 0, height > 0, let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 0.62))
    context.addPath(CGPath(roundedRect: CGRect(x: 0, y: 0, width: width, height: height), cornerWidth: pad, cornerHeight: pad, transform: nil))
    context.fillPath()
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    attributed.draw(with: CGRect(x: pad, y: pad, width: CGFloat(textWidth), height: ceil(box.height)), options: options)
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
