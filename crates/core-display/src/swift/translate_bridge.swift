import Foundation
import NaturalLanguage
import Translation

private let cacheLock = NSLock()
private var cachedResolvedPairs: [String: (Locale.Language, Locale.Language)] = [:]
private var cachedSessions: [String: AnyObject] = [:]
private let sessionIdleTtlSec: TimeInterval = 120.0
private var sessionCacheGen: UInt64 = 0
private var sessionLastUsedAt: Date = .distantPast

private func scheduleSessionIdleCleanupLocked() {
    sessionLastUsedAt = Date()
    sessionCacheGen &+= 1
    let expectedGen = sessionCacheGen
    DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + sessionIdleTtlSec) {
        cacheLock.lock()
        if sessionCacheGen == expectedGen {
            cachedSessions.removeAll()
            cachedResolvedPairs.removeAll()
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

private func getCachedResolvedPair(_ key: String) -> (Locale.Language, Locale.Language)? {
    cacheLock.lock()
    defer { cacheLock.unlock() }
    if !cachedResolvedPairs.isEmpty && Date().timeIntervalSince(sessionLastUsedAt) >= sessionIdleTtlSec {
        cachedSessions.removeAll()
        cachedResolvedPairs.removeAll()
        return nil
    }
    return cachedResolvedPairs[key]
}

private func setCachedResolvedPair(_ key: String, _ pair: (Locale.Language, Locale.Language)) {
    cacheLock.lock()
    cachedResolvedPairs[key] = pair
    scheduleSessionIdleCleanupLocked()
    cacheLock.unlock()
}

private func getCachedSessionObj(_ key: String) -> AnyObject? {
    cacheLock.lock()
    defer { cacheLock.unlock() }
    if !cachedSessions.isEmpty && Date().timeIntervalSince(sessionLastUsedAt) >= sessionIdleTtlSec {
        cachedSessions.removeAll()
        cachedResolvedPairs.removeAll()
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
    cachedResolvedPairs.removeValue(forKey: key)
    cacheLock.unlock()
}

@_cdecl("omni_swift_clear_translation_cache")
public func omniSwiftClearTranslationCache() {
    cacheLock.lock()
    cachedSessions.removeAll()
    cachedResolvedPairs.removeAll()
    sessionCacheGen &+= 1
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

private func matchesNormalizedLang(_ lang: Locale.Language, code: String) -> Bool {
    let langCode = lang.languageCode?.identifier.lowercased() ?? ""
    if code == "zh-Hant" {
        guard langCode == "zh" else { return false }
        let script = lang.script?.identifier.lowercased() ?? ""
        let region = lang.region?.identifier.uppercased() ?? ""
        return script == "hant" || region == "TW" || region == "HK" || region == "MO"
    }
    if code == "zh-Hans" {
        guard langCode == "zh" else { return false }
        return !matchesNormalizedLang(lang, code: "zh-Hant")
    }
    return langCode == code.lowercased()
}

private func preferredRegions(for code: String) -> [String] {
    switch code {
    case "en": return ["US", "GB", "AU", "CA", "SG", "IN", "IE", "NZ", "ZA"]
    case "vi": return ["VN"]
    case "ja": return ["JP"]
    case "ko": return ["KR"]
    case "zh-Hans": return ["CN"]
    case "zh-Hant": return ["TW", "HK"]
    case "fr": return ["FR", "CA", "CH", "BE"]
    case "de": return ["DE", "AT", "CH"]
    case "es": return ["ES", "US", "MX", "CL"]
    default: return []
    }
}

private func candidateLanguages(for code: String, supported: [Locale.Language]) -> [Locale.Language] {
    let matching = supported.filter { matchesNormalizedLang($0, code: code) }
    var ordered: [Locale.Language] = []
    var seen: Set<String> = []

    func appendUnique(_ lang: Locale.Language) {
        let id = lang.maximalIdentifier
        if seen.insert(id).inserted {
            ordered.append(lang)
        }
    }

    let currentLang = Locale.current.language
    if matchesNormalizedLang(currentLang, code: code),
       let curRegion = currentLang.region?.identifier.uppercased() {
        for cand in matching where cand.region?.identifier.uppercased() == curRegion {
            appendUnique(cand)
        }
    }

    for region in preferredRegions(for: code) {
        for cand in matching where cand.region?.identifier.uppercased() == region {
            appendUnique(cand)
        }
    }

    for cand in matching {
        appendUnique(cand)
    }

    appendUnique(Locale.Language(identifier: code))
    return ordered
}

@available(macOS 26.0, *)
private struct ResolvedPairResult {
    let status: Int32
    let installedPairs: [(Locale.Language, Locale.Language)]
    let supportedPairs: [(Locale.Language, Locale.Language)]
}

@available(macOS 26.0, *)
private func resolveLanguagePairs(
    _ av: LanguageAvailability,
    supported: [Locale.Language],
    sourceCode: String,
    targetCode: String,
    stopAtFirstInstalled: Bool
) async -> ResolvedPairResult {
    let srcCands = candidateLanguages(for: sourceCode, supported: supported)
    let tgtCands = candidateLanguages(for: targetCode, supported: supported)

    var testPairs: [(Locale.Language, Locale.Language)] = []
    var seenKeys: Set<String> = []
    func enqueue(_ s: Locale.Language, _ t: Locale.Language) {
        let k = "\(s.maximalIdentifier)->\(t.maximalIdentifier)"
        if seenKeys.insert(k).inserted {
            testPairs.append((s, t))
        }
    }

    if let s0 = srcCands.first, let t0 = tgtCands.first {
        enqueue(s0, t0)
        for s in srcCands {
            enqueue(s, t0)
        }
        for t in tgtCands {
            enqueue(s0, t)
        }
    }
    for s in srcCands {
        for t in tgtCands {
            enqueue(s, t)
        }
    }

    var installedPairs: [(Locale.Language, Locale.Language)] = []
    var supportedPairs: [(Locale.Language, Locale.Language)] = []

    for (s, t) in testPairs {
        let st = await av.status(from: s, to: t)
        if st == .installed {
            installedPairs.append((s, t))
            if stopAtFirstInstalled {
                break
            }
        } else if st == .supported {
            supportedPairs.append((s, t))
        }
    }

    if installedPairs.isEmpty && !supportedPairs.isEmpty {
        for (s, t) in supportedPairs.prefix(6) {
            let probe = TranslationSession(installedSource: s, target: t)
            if await probe.isReady {
                installedPairs.append((s, t))
                break
            }
        }
    }

    let status: Int32 = !installedPairs.isEmpty ? 2 : (!supportedPairs.isEmpty ? 1 : 0)
    return ResolvedPairResult(
        status: status,
        installedPairs: installedPairs,
        supportedPairs: supportedPairs
    )
}

private func computeTranslationCapabilityDetail(_ targetRaw: String) -> (Int32, [String]) {
    if #available(macOS 26.0, *) {
        let trimmed = targetRaw.trimmingCharacters(in: .whitespacesAndNewlines)
        let target = normalizeIsoLang(trimmed.isEmpty ? "vi" : trimmed)
        let lock = NSLock()
        var installedSources: [String] = []
        var supportedCount: Int32 = 0

        waitForAsync(8.0) { finish in
            Task.detached {
                let av = LanguageAvailability()
                let supported = await av.supportedLanguages
                var insSources: [String] = []
                var sup: Int32 = 0
                for src in ["en", "ja", "zh-Hans", "zh-Hant", "ko", "vi"] where src != target {
                    // zh-Hans <-> zh-Hant uses Foundation ICU StringTransform, not an Apple Translation pack.
                    if (src == "zh-Hans" && target == "zh-Hant")
                        || (src == "zh-Hant" && target == "zh-Hans")
                    {
                        continue
                    }
                    let key = "\(src)->\(target)"
                    let resolved = await resolveLanguagePairs(
                        av,
                        supported: supported,
                        sourceCode: src,
                        targetCode: target,
                        stopAtFirstInstalled: true
                    )
                    if resolved.status == 2, let pair = resolved.installedPairs.first {
                        setCachedResolvedPair(key, pair)
                        insSources.append(src)
                    } else if resolved.status == 1 {
                        sup += 1
                    }
                }
                lock.lock()
                installedSources = insSources
                supportedCount = sup
                lock.unlock()
                finish()
            }
        }

        lock.lock()
        let sources = installedSources
        let sup = supportedCount
        lock.unlock()
        if !sources.isEmpty { return (2, sources) }
        if sup > 0 { return (1, []) }
        return (1, [])
    } else {
        return (0, [])
    }
}

@_cdecl("omni_swift_translation_capability")
public func omniSwiftTranslationCapability(_ targetPtr: UnsafePointer<CChar>) -> Int32 {
    let targetRaw = String(cString: targetPtr)
    return computeTranslationCapabilityDetail(targetRaw).0
}

@_cdecl("omni_swift_translation_capability_detail")
public func omniSwiftTranslationCapabilityDetail(_ targetPtr: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let targetRaw = String(cString: targetPtr)
    let (code, installedSources) = computeTranslationCapabilityDetail(targetRaw)
    return encodeJsonString([
        "code": Int(code),
        "installed_sources": installedSources
    ])
}

internal func normalizeIsoLang(_ code: String) -> String {
    let lower = code
        .trimmingCharacters(in: .whitespacesAndNewlines)
        .replacingOccurrences(of: "_", with: "-")
        .lowercased()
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
                func isMissingPackError(_ error: Error) -> Bool {
                    if TranslationError.notInstalled ~= error
                        || TranslationError.unsupportedLanguagePairing ~= error
                        || TranslationError.unsupportedSourceLanguage ~= error
                        || TranslationError.unsupportedTargetLanguage ~= error
                    {
                        return true
                    }
                    let errDetail = String(describing: error)
                    return errDetail.contains("notInstalled")
                        || errDetail.contains("unsupportedLanguagePairing")
                        || errDetail.contains("unsupportedSourceLanguage")
                        || errDetail.contains("unsupportedTargetLanguage")
                }

                let cachedPair = getCachedResolvedPair(key)
                var attempts: [(Locale.Language, Locale.Language, Bool)] = []
                var triedKeys: Set<String> = []
                var hasFreshResolve = false

                func queueAttempt(_ s: Locale.Language, _ t: Locale.Language, useCachedSession: Bool) {
                    let ak = "\(s.maximalIdentifier)->\(t.maximalIdentifier)"
                    if triedKeys.insert(ak).inserted {
                        attempts.append((s, t, useCachedSession))
                    }
                }

                if let cp = cachedPair {
                    queueAttempt(cp.0, cp.1, useCachedSession: true)
                } else {
                    hasFreshResolve = true
                    let av = LanguageAvailability()
                    let supported = await av.supportedLanguages
                    let resolved = await resolveLanguagePairs(
                        av,
                        supported: supported,
                        sourceCode: sourceCode,
                        targetCode: targetCode,
                        stopAtFirstInstalled: false
                    )
                    if !resolved.installedPairs.isEmpty {
                        setCachedResolvedPair(key, resolved.installedPairs[0])
                        for p in resolved.installedPairs.prefix(3) {
                            queueAttempt(p.0, p.1, useCachedSession: false)
                        }
                    } else if !resolved.supportedPairs.isEmpty {
                        for p in resolved.supportedPairs.prefix(3) {
                            queueAttempt(p.0, p.1, useCachedSession: false)
                        }
                    } else {
                        lock.lock()
                        outPayload = [
                            "ok": false,
                            "code": "unsupported_pair",
                            "source": sourceCode,
                            "target": targetCode,
                            "error": "Language pair \(sourceCode)->\(targetCode) is not supported offline"
                        ]
                        lock.unlock()
                        finish()
                        return
                    }
                }

                let requests = lines.enumerated().map { (idx, line) in
                    TranslationSession.Request(sourceText: line, clientIdentifier: "\(idx)")
                }

                var attemptIdx = 0
                var maxAttempts = 3
                var succeeded = false
                var cancelled = false
                var lastErrCode = "not_installed"
                var lastErrMsg = "Language pair \(sourceCode)->\(targetCode) is not installed offline"
                var finalMapped = lines

                while attemptIdx < attempts.count && attemptIdx < maxAttempts {
                    let (srcLang, tgtLang, useCachedSession) = attempts[attemptIdx]
                    attemptIdx += 1

                    let session: TranslationSession
                    if useCachedSession, let cached = getCachedSessionObj(key) as? TranslationSession {
                        session = cached
                    } else {
                        session = TranslationSession(installedSource: srcLang, target: tgtLang)
                    }

                    var emittedCount = 0
                    do {
                        var mapped = lines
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
                        if !cancelled {
                            setCachedResolvedPair(key, (srcLang, tgtLang))
                            setCachedSessionObj(key, session)
                            finalMapped = mapped
                            succeeded = true
                        }
                        break
                    } catch {
                        let missing = isMissingPackError(error)
                        let errDetail = String(describing: error)
                        fputs(
                            "[MacOmniTool][translate] \(srcLang.maximalIdentifier)->\(tgtLang.maximalIdentifier) failed: \(errDetail)\n",
                            stderr
                        )
                        lastErrCode = missing ? "not_installed" : "runtime_error"
                        lastErrMsg = "\(error.localizedDescription) [\(errDetail)]"

                        if useCachedSession {
                            evictSessionCache(key)
                        }

                        if emittedCount > 0 {
                            break
                        }

                        if useCachedSession && !hasFreshResolve {
                            hasFreshResolve = true
                            maxAttempts = 4
                            let av = LanguageAvailability()
                            let supported = await av.supportedLanguages
                            let resolved = await resolveLanguagePairs(
                                av,
                                supported: supported,
                                sourceCode: sourceCode,
                                targetCode: targetCode,
                                stopAtFirstInstalled: false
                            )
                            for p in resolved.installedPairs.prefix(3) {
                                queueAttempt(p.0, p.1, useCachedSession: false)
                            }
                            if resolved.installedPairs.isEmpty {
                                for p in resolved.supportedPairs.prefix(3) {
                                    queueAttempt(p.0, p.1, useCachedSession: false)
                                }
                            }
                        }

                        if !missing {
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
                } else if succeeded {
                    outPayload = [
                        "ok": true,
                        "source": sourceCode,
                        "target": targetCode,
                        "translations": finalMapped
                    ]
                } else {
                    evictSessionCache(key)
                    outPayload = [
                        "ok": false,
                        "code": lastErrCode,
                        "source": sourceCode,
                        "target": targetCode,
                        "error": lastErrMsg
                    ]
                }
                lock.unlock()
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
