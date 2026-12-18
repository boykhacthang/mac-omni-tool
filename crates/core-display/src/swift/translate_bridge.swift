import Foundation
import NaturalLanguage
import Translation

private let cacheLock = NSLock()
private var cachedAvailability: [String: Int32] = [:]
private var cachedSessions: [String: AnyObject] = [:]
private var sharedLangAvailabilityBox: Any? = nil
private let sessionIdleTtlSec: TimeInterval = 120.0
private var sessionCacheGen: UInt64 = 0
private var sessionLastUsedAt: Date = .distantPast

@available(macOS 26.0, *)
private func sharedLanguageAvailability() -> LanguageAvailability {
    cacheLock.lock()
    defer { cacheLock.unlock() }
    if let existing = sharedLangAvailabilityBox as? LanguageAvailability {
        return existing
    }
    let created = LanguageAvailability()
    sharedLangAvailabilityBox = created
    return created
}

private func scheduleSessionIdleCleanupLocked() {
    sessionLastUsedAt = Date()
    sessionCacheGen &+= 1
    let expectedGen = sessionCacheGen
    DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + sessionIdleTtlSec) {
        cacheLock.lock()
        if sessionCacheGen == expectedGen {
            cachedSessions.removeAll()
            sharedLangAvailabilityBox = nil
        }
        cacheLock.unlock()
    }
}

private func touchSessionCacheActivity() {
    cacheLock.lock()
    if !cachedSessions.isEmpty {
        scheduleSessionIdleCleanupLocked()
    }
    cacheLock.unlock()
}

private func getCachedAvail(_ key: String) -> Int32? {
    cacheLock.lock()
    defer { cacheLock.unlock() }
    return cachedAvailability[key]
}

private func setCachedAvail(_ key: String, _ val: Int32) {
    cacheLock.lock()
    cachedAvailability[key] = val
    cacheLock.unlock()
}

private func getCachedSessionObj(_ key: String) -> AnyObject? {
    cacheLock.lock()
    defer { cacheLock.unlock() }
    if !cachedSessions.isEmpty && Date().timeIntervalSince(sessionLastUsedAt) >= sessionIdleTtlSec {
        cachedSessions.removeAll()
        return nil
    }
    if let obj = cachedSessions[key] {
        scheduleSessionIdleCleanupLocked()
        return obj
    }
    return nil
}

private func setCachedSessionObj(_ key: String, _ obj: AnyObject) {
    cacheLock.lock()
    cachedSessions[key] = obj
    scheduleSessionIdleCleanupLocked()
    cacheLock.unlock()
}

private func evictSessionCache(_ key: String) {
    cacheLock.lock()
    cachedSessions.removeValue(forKey: key)
    cachedAvailability.removeValue(forKey: key)
    cacheLock.unlock()
}

@_cdecl("omni_swift_free_str")
public func omniSwiftFreeStr(_ ptr: UnsafeMutablePointer<CChar>?) {
    if let ptr = ptr {
        free(ptr)
    }
}

@_cdecl("omni_swift_macos_major_version")
public func omniSwiftMacosMajorVersion() -> Int32 {
    return Int32(ProcessInfo.processInfo.operatingSystemVersion.majorVersion)
}

/// Awaits a Swift `Task` safely from any thread without deadlocking `Translation.framework` XPC callbacks
/// when called on the main thread (which must pump `RunLoop.current` for XPC continuations).
private func waitForAsync(_ timeout: TimeInterval, _ work: @escaping (@escaping () -> Void) -> Void) {
    let lock = NSLock()
    var done = false
    let sem = DispatchSemaphore(value: 0)

    let finish = {
        lock.lock()
        let already = done
        done = true
        lock.unlock()
        if !already {
            sem.signal()
        }
    }

    work(finish)

    if Thread.isMainThread {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            lock.lock()
            let isDone = done
            lock.unlock()
            if isDone { break }
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.015))
        }
    } else {
        _ = sem.wait(timeout: .now() + timeout)
    }
}

@_cdecl("omni_swift_translation_capability")
public func omniSwiftTranslationCapability(_ targetPtr: UnsafePointer<CChar>) -> Int32 {
    if #available(macOS 26.0, *) {
        let targetRaw = String(cString: targetPtr).trimmingCharacters(in: .whitespacesAndNewlines)
        let target = normalizeIsoLang(targetRaw.isEmpty ? "vi" : targetRaw)
        let av = sharedLanguageAvailability()
        let lock = NSLock()
        var installedCount: Int32 = 0
        var supportedCount: Int32 = 0

        waitForAsync(5.0) { finish in
            Task.detached {
                var ins: Int32 = 0
                var sup: Int32 = 0
                for src in ["en", "ja", "zh-Hans", "zh-Hant", "ko", "vi"] where src != target {
                    if (src == "zh-Hans" && target == "zh-Hant")
                        || (src == "zh-Hant" && target == "zh-Hans")
                    {
                        ins += 1
                        continue
                    }
                    let key = "\(src)->\(target)"
                    if let cached = getCachedAvail(key) {
                        if cached == 2 {
                            ins += 1
                        } else if cached == 1 {
                            sup += 1
                        }
                        continue
                    }
                    let st = await av.status(
                        from: Locale.Language(identifier: src),
                        to: Locale.Language(identifier: target)
                    )
                    if st == .installed {
                        ins += 1
                        setCachedAvail(key, 2)
                    } else if st == .supported {
                        sup += 1
                        setCachedAvail(key, 1)
                    }
                }
                lock.lock()
                installedCount = ins
                supportedCount = sup
                lock.unlock()
                finish()
            }
        }

        lock.lock()
        let ins = installedCount
        let sup = supportedCount
        lock.unlock()
        if ins > 0 { return 2 }
        if sup > 0 { return 1 }
        return 1
    } else {
        return 0
    }
}

internal func normalizeIsoLang(_ code: String) -> String {
    let lower = code.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    if lower.hasPrefix("ja") { return "ja" }
    if lower.hasPrefix("vi") { return "vi" }
    if lower.hasPrefix("zh") {
        if lower.contains("hant") || lower.contains("tw") || lower.contains("hk") || lower.contains("mo") {
            return "zh-Hant"
        }
        return "zh-Hans"
    }
    if lower.hasPrefix("ko") { return "ko" }
    if lower.hasPrefix("en") { return "en" }
    if lower.hasPrefix("fr") { return "fr" }
    if lower.hasPrefix("de") { return "de" }
    if lower.hasPrefix("es") { return "es" }
    if let dash = lower.firstIndex(of: "-") {
        return String(lower[..<dash])
    }
    return lower
}

@_cdecl("omni_swift_detect_lang")
public func omniSwiftDetectLang(_ textPtr: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let text = String(cString: textPtr)

    var hasKana = false
    var hasHangul = false
    var hasHan = false
    var hasViDiacritic = false
    let viSpecific: Set<Character> = Set("ăâđêôơưáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ")

    for ch in text.lowercased() {
        if viSpecific.contains(ch) {
            hasViDiacritic = true
        }
        for scalar in ch.unicodeScalars {
            let v = scalar.value
            if (0x3040...0x30FF).contains(v) || (0x31F0...0x31FF).contains(v) {
                hasKana = true
            } else if (0xAC00...0xD7AF).contains(v) || (0x1100...0x11FF).contains(v) {
                hasHangul = true
            } else if (0x4E00...0x9FFF).contains(v) || (0x3400...0x4DBF).contains(v) {
                hasHan = true
            }
        }
    }

    if hasKana { return strdup("ja") }
    if hasHangul { return strdup("ko") }
    if hasViDiacritic { return strdup("vi") }

    let rec = NLLanguageRecognizer()
    rec.processString(text)
    if let dom = rec.dominantLanguage, dom != .undetermined {
        let code = normalizeIsoLang(dom.rawValue)
        if code == "zh-Hans" || code == "zh-Hant" {
            return strdup(code)
        }
        if hasHan && code == "und" {
            let simp = text.applyingTransform(StringTransform("Traditional-Simplified"), reverse: false) ?? text
            return strdup(simp != text ? "zh-Hant" : "zh-Hans")
        }
        return strdup(code)
    }

    if hasHan {
        let simp = text.applyingTransform(StringTransform("Traditional-Simplified"), reverse: false) ?? text
        return strdup(simp != text ? "zh-Hant" : "zh-Hans")
    }
    return strdup("en")
}

private func encodeJsonString(_ dict: [String: Any]) -> UnsafeMutablePointer<CChar>? {
    if let data = try? JSONSerialization.data(withJSONObject: dict, options: []),
       let str = String(data: data, encoding: .utf8) {
        return strdup(str)
    }
    return strdup("{\"ok\":false,\"code\":\"json_error\",\"error\":\"JSON encode failed\"}")
}

public typealias OmniTranslateLineCallback = @convention(c) (
    Int32,
    UnsafePointer<CChar>,
    UnsafeMutableRawPointer?
) -> Int32

@_cdecl("omni_swift_translate_batch")
public func omniSwiftTranslateBatch(
    _ sourcePtr: UnsafePointer<CChar>,
    _ targetPtr: UnsafePointer<CChar>,
    _ jsonLinesPtr: UnsafePointer<CChar>
) -> UnsafeMutablePointer<CChar>? {
    return omniSwiftTranslateStream(sourcePtr, targetPtr, jsonLinesPtr, nil, nil)
}

@_cdecl("omni_swift_translate_stream")
public func omniSwiftTranslateStream(
    _ sourcePtr: UnsafePointer<CChar>,
    _ targetPtr: UnsafePointer<CChar>,
    _ jsonLinesPtr: UnsafePointer<CChar>,
    _ onLine: OmniTranslateLineCallback?,
    _ userCtx: UnsafeMutableRawPointer?
) -> UnsafeMutablePointer<CChar>? {
    let sourceCode = normalizeIsoLang(String(cString: sourcePtr))
    let targetCode = normalizeIsoLang(String(cString: targetPtr))
    let jsonRaw = String(cString: jsonLinesPtr)

    guard let data = jsonRaw.data(using: .utf8),
          let lines = try? JSONSerialization.jsonObject(with: data) as? [String] else {
        return encodeJsonString([
            "ok": false,
            "code": "bad_input",
            "error": "Invalid JSON lines input"
        ])
    }

    if lines.isEmpty {
        return encodeJsonString([
            "ok": true,
            "source": sourceCode,
            "target": targetCode,
            "translations": [] as [String]
        ])
    }

    if sourceCode == targetCode {
        if let cb = onLine {
            for (idx, line) in lines.enumerated() {
                let keepGoing = line.withCString { cstr in
                    cb(Int32(idx), cstr, userCtx)
                }
                if keepGoing == 0 {
                    return encodeJsonString([
                        "ok": false,
                        "code": "cancelled",
                        "source": sourceCode,
                        "target": targetCode,
                        "error": "cancelled"
                    ])
                }
            }
        }
        return encodeJsonString([
            "ok": true,
            "source": sourceCode,
            "target": targetCode,
            "translations": lines
        ])
    }

    // Instant offline Simplified <-> Traditional Chinese conversion via Foundation ICU StringTransform
    // (Apple Translation.framework marks zh-Hans <-> zh-Hant as unsupported directly).
    if (sourceCode == "zh-Hans" && targetCode == "zh-Hant")
        || (sourceCode == "zh-Hant" && targetCode == "zh-Hans")
    {
        let transform = StringTransform(
            sourceCode == "zh-Hans" ? "Simplified-Traditional" : "Traditional-Simplified"
        )
        var converted: [String] = []
        converted.reserveCapacity(lines.count)
        for (idx, line) in lines.enumerated() {
            let out = line.applyingTransform(transform, reverse: false) ?? line
            converted.append(out)
            if let cb = onLine {
                let keepGoing = out.withCString { cstr in
                    cb(Int32(idx), cstr, userCtx)
                }
                if keepGoing == 0 {
                    return encodeJsonString([
                        "ok": false,
                        "code": "cancelled",
                        "source": sourceCode,
                        "target": targetCode,
                        "error": "cancelled"
                    ])
                }
            }
        }
        return encodeJsonString([
            "ok": true,
            "source": sourceCode,
            "target": targetCode,
            "translations": converted
        ])
    }

    if #available(macOS 26.0, *) {
        let key = "\(sourceCode)->\(targetCode)"
        let srcLang = Locale.Language(identifier: sourceCode)
        let tgtLang = Locale.Language(identifier: targetCode)
        let av = sharedLanguageAvailability()
        let lock = NSLock()
        let ctxAddr = userCtx.map { UInt(bitPattern: $0) } ?? 0
        let timeoutSec = max(25.0, Double(lines.count) * 1.5 + 10.0)
        var outPayload: [String: Any] = [
            "ok": false,
            "code": "timeout",
            "error": "Translation timed out"
        ]

        waitForAsync(timeoutSec) { finish in
            Task.detached {
                var availCode = getCachedAvail(key)
                if availCode == nil {
                    let status = await av.status(from: srcLang, to: tgtLang)
                    let mapped: Int32 = status == .installed ? 2 : (status == .supported ? 1 : 0)
                    setCachedAvail(key, mapped)
                    availCode = mapped
                }
                if availCode != 2 {
                    let code = availCode == 1 ? "not_installed" : "unsupported_pair"
                    lock.lock()
                    outPayload = [
                        "ok": false,
                        "code": code,
                        "source": sourceCode,
                        "target": targetCode,
                        "error": "Language pair \(sourceCode)->\(targetCode) is not installed offline"
                    ]
                    lock.unlock()
                    finish()
                    return
                }

                let session: TranslationSession
                if let cached = getCachedSessionObj(key) as? TranslationSession {
                    session = cached
                } else {
                    session = TranslationSession(installedSource: srcLang, target: tgtLang)
                    setCachedSessionObj(key, session)
                }

                do {
                    let requests = lines.enumerated().map { (idx, line) in
                        TranslationSession.Request(sourceText: line, clientIdentifier: "\(idx)")
                    }
                    var mapped = lines
                    var emittedCount = 0
                    var cancelled = false
                    for try await resp in session.translate(batch: requests) {
                        touchSessionCacheActivity()
                        let idx: Int
                        if let cid = resp.clientIdentifier,
                           let parsedIdx = Int(cid),
                           parsedIdx >= 0 && parsedIdx < mapped.count {
                            idx = parsedIdx
                        } else {
                            idx = min(emittedCount, mapped.count - 1)
                        }
                        emittedCount += 1
                        mapped[idx] = resp.targetText
                        if let cb = onLine {
                            let rawCtx = ctxAddr == 0 ? nil : UnsafeMutableRawPointer(bitPattern: ctxAddr)
                            let keepGoing = resp.targetText.withCString { cstr in
                                cb(Int32(idx), cstr, rawCtx)
                            }
                            if keepGoing == 0 {
                                cancelled = true
                                break
                            }
                        }
                    }
                    lock.lock()
                    if cancelled {
                        outPayload = [
                            "ok": false,
                            "code": "cancelled",
                            "source": sourceCode,
                            "target": targetCode,
                            "error": "cancelled"
                        ]
                    } else {
                        outPayload = [
                            "ok": true,
                            "source": sourceCode,
                            "target": targetCode,
                            "translations": mapped
                        ]
                    }
                    lock.unlock()
                } catch {
                    evictSessionCache(key)
                    let errDetail = String(describing: error)
                    let errCode = (errDetail.contains("notInstalled") || errDetail.contains("unsupportedLanguagePairing"))
                        ? "not_installed"
                        : "runtime_error"
                    lock.lock()
                    outPayload = [
                        "ok": false,
                        "code": errCode,
                        "source": sourceCode,
                        "target": targetCode,
                        "error": "\(error.localizedDescription)"
                    ]
                    lock.unlock()
                }
                finish()
            }
        }

        lock.lock()
        let finalPayload = outPayload
        lock.unlock()
        return encodeJsonString(finalPayload)
    } else {
        return encodeJsonString([
            "ok": false,
            "code": "unsupported_os",
            "source": sourceCode,
            "target": targetCode,
            "error": "macOS < 26.0 does not support headless TranslationSession"
        ])
    }
}
