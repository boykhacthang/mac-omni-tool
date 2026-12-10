import AppKit
import ApplicationServices
import Foundation

private let popupLock = NSLock()
private var popupVisibleState = false
private var popupCgFrameState = CGRect.zero

private func primaryDisplayHeight() -> CGFloat {
    let bounds = CGDisplayBounds(CGMainDisplayID())
    if bounds.height > 0 {
        return bounds.height
    }
    return NSScreen.screens.first?.frame.size.height ?? 900.0
}

private func cocoaRectToCg(_ r: NSRect) -> CGRect {
    let ph = primaryDisplayHeight()
    return CGRect(x: r.origin.x, y: ph - r.maxY, width: r.size.width, height: r.size.height)
}

private func cgPointToCocoa(_ cgX: Double, _ cgY: Double) -> NSPoint {
    let ph = primaryDisplayHeight()
    return NSPoint(x: cgX, y: ph - cgY)
}

private struct AXSelectionSnapshot {
    let text: String
    let isEditable: Bool
    let selectionCgRect: CGRect?
}

private func axCopyAttr(_ el: AXUIElement, _ attr: String) -> CFTypeRef? {
    var out: CFTypeRef?
    let err = AXUIElementCopyAttributeValue(el, attr as CFString, &out)
    return err == .success ? out : nil
}

private func axCopyParamAttr(_ el: AXUIElement, _ attr: String, _ param: CFTypeRef) -> CFTypeRef? {
    var out: CFTypeRef?
    let err = AXUIElementCopyParameterizedAttributeValue(el, attr as CFString, param, &out)
    return err == .success ? out : nil
}

private let nonTextControlRoles: Set<String> = [
    "AXButton", "AXToolbar", "AXMenuBar", "AXMenuBarItem", "AXMenu", "AXMenuItem",
    "AXScrollBar", "AXSlider", "AXTabGroup", "AXSplitter", "AXCheckBox",
    "AXRadioButton", "AXPopUpButton", "AXImage", "AXDisclosureTriangle",
]

private let clipboardProbeSkipBundles: Set<String> = [
    "com.khacthang.mac-omni-tool",
    "com.apple.finder",
    "com.apple.dock",
    "com.apple.spotlight",
]

private func sendSyntheticCommandKey(_ keyCode: CGKeyCode) {
    let tag: Int64 = 0x4F4D_4E49_5359_4E54 // OMNI_SYNTHETIC_EVENT_TAG
    let src = CGEventSource(stateID: .hidSystemState)
    if let down = CGEvent(keyboardEventSource: src, virtualKey: keyCode, keyDown: true) {
        down.flags = .maskCommand
        down.setIntegerValueField(.eventSourceUserData, value: tag)
        down.post(tap: .cghidEventTap)
    }
    if let up = CGEvent(keyboardEventSource: src, virtualKey: keyCode, keyDown: false) {
        up.flags = .maskCommand
        up.setIntegerValueField(.eventSourceUserData, value: tag)
        up.post(tap: .cghidEventTap)
    }
}

private func stripCurrentPasteboardToPlainText() {
    let pb = NSPasteboard.general
    if let s = pb.string(forType: .string), !s.isEmpty {
        pb.clearContents()
        pb.setString(s, forType: .string)
    }
}

private func probeSelectionViaClipboard(bundleIdLower: String) -> String? {
    if clipboardProbeSkipBundles.contains(bundleIdLower) {
        return nil
    }
    let pb = NSPasteboard.general
    let beforeCount = pb.changeCount
    let snapItems: [[(NSPasteboard.PasteboardType, Data)]] = (pb.pasteboardItems ?? []).map { item in
        item.types.compactMap { t in
            if let d = item.data(forType: t) {
                return (t, d)
            }
            return nil
        }
    }

    sendSyntheticCommandKey(8) // Cmd+C

    var changed = false
    for _ in 0..<8 {
        Thread.sleep(forTimeInterval: 0.012)
        if pb.changeCount != beforeCount {
            changed = true
            break
        }
    }
    guard changed else {
        return nil
    }

    let types = pb.types ?? []
    let hasFileUrl = types.contains(.fileURL)
    let copied = hasFileUrl ? nil : pb.string(forType: .string)?.trimmingCharacters(in: .whitespacesAndNewlines)

    // Immediately restore original pasteboard contents cleanly
    pb.clearContents()
    if !snapItems.isEmpty {
        let restored: [NSPasteboardItem] = snapItems.map { pairs in
            let item = NSPasteboardItem()
            for (t, d) in pairs {
                item.setData(d, forType: t)
            }
            return item
        }
        pb.writeObjects(restored)
    }

    guard let text = copied, !text.isEmpty, text.count <= 4000 else {
        return nil
    }
    return text
}

private func readFrontmostSelection(excludedBundles: [String]) -> AXSelectionSnapshot? {
    guard let front = NSWorkspace.shared.frontmostApplication else {
        return nil
    }
    let bundleId = (front.bundleIdentifier ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    let bundleLower = bundleId.lowercased()
    if bundleLower == "com.khacthang.mac-omni-tool" {
        return nil
    }
    for ex in excludedBundles where !ex.isEmpty {
        if ex.lowercased() == bundleLower {
            return nil
        }
    }

    let appEl = AXUIElementCreateApplication(front.processIdentifier)
    AXUIElementSetMessagingTimeout(appEl, 0.08)

    var focusedEl: AXUIElement?
    if let rawEl = axCopyAttr(appEl, kAXFocusedUIElementAttribute as String) {
        focusedEl = (rawEl as! AXUIElement)
    } else {
        let sys = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(sys, 0.08)
        if let rawSysEl = axCopyAttr(sys, kAXFocusedUIElementAttribute as String) {
            focusedEl = (rawSysEl as! AXUIElement)
        }
    }

    var role = ""
    var subrole = ""
    var isEditable = false
    var selectedText = ""
    var boundsRect: CGRect? = nil

    if let el = focusedEl {
        AXUIElementSetMessagingTimeout(el, 0.08)
        role = (axCopyAttr(el, kAXRoleAttribute as String) as? String) ?? ""
        subrole = (axCopyAttr(el, kAXSubroleAttribute as String) as? String) ?? ""
        if subrole == (kAXSecureTextFieldSubrole as String) {
            return nil
        }

        var settable = DarwinBoolean(false)
        let valueSettableErr = AXUIElementIsAttributeSettable(el, kAXValueAttribute as CFString, &settable)
        let selSettable = AXUIElementIsAttributeSettable(el, kAXSelectedTextAttribute as CFString, &settable)
        isEditable = (role != (kAXStaticTextRole as String))
            && ((valueSettableErr == .success && settable.boolValue)
                || (selSettable == .success && settable.boolValue)
                || role == (kAXTextFieldRole as String)
                || role == (kAXTextAreaRole as String)
                || role == "AXComboBox")

        selectedText = (axCopyAttr(el, kAXSelectedTextAttribute as String) as? String) ?? ""
        let selRangeRef = axCopyAttr(el, kAXSelectedTextRangeAttribute as String)

        if selectedText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, let range = selRangeRef {
            if let str = axCopyParamAttr(el, kAXStringForRangeParameterizedAttribute as String, range) as? String {
                selectedText = str
            }
        }
        if selectedText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           let markerRange = axCopyAttr(el, "AXSelectedTextMarkerRange")
        {
            if let str = axCopyParamAttr(el, "AXStringForTextMarkerRange", markerRange) as? String {
                selectedText = str
            }
        }

        if let range = selRangeRef,
           let rawBounds = axCopyParamAttr(el, kAXBoundsForRangeParameterizedAttribute as String, range)
        {
            if CFGetTypeID(rawBounds) == AXValueGetTypeID() {
                let axVal = rawBounds as! AXValue
                var rect = CGRect.zero
                if AXValueGetType(axVal) == .cgRect, AXValueGetValue(axVal, .cgRect, &rect) {
                    if rect.width > 0 && rect.height > 0 && rect.width < 2200 && rect.height < 600 {
                        boundsRect = rect
                    }
                }
            }
        }
    }

    var trimmed = selectedText.trimmingCharacters(in: .whitespacesAndNewlines)

    // Tier 2 safe fallback for Chrome / Viber (Qt) / Electron when AX returns empty selected text
    if trimmed.isEmpty && !nonTextControlRoles.contains(role) {
        if let probed = probeSelectionViaClipboard(bundleIdLower: bundleLower) {
            trimmed = probed
        }
    }

    if trimmed.isEmpty || trimmed.count > 4000 {
        return nil
    }

    return AXSelectionSnapshot(text: trimmed, isEditable: isEditable, selectionCgRect: boundsRect)
}

private func detectUrlFromSelection(_ text: String) -> URL? {
    let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
    if trimmed.isEmpty || trimmed.contains(where: { $0.isWhitespace }) {
        return nil
    }
    let low = trimmed.lowercased()
    if low.hasPrefix("http://") || low.hasPrefix("https://") {
        return URL(string: trimmed)
    }
    if low.hasPrefix("www.") && trimmed.contains(".") {
        return URL(string: "https://\(trimmed)")
    }
    if !trimmed.contains("@"), let dotIdx = trimmed.lastIndex(of: ".") {
        let tld = String(trimmed[trimmed.index(after: dotIdx)...]).lowercased()
        let allowedTlds: Set<String> = [
            "com", "org", "net", "io", "dev", "ai", "app", "vn", "jp", "co", "edu", "gov", "info", "me", "xyz",
        ]
        if allowedTlds.contains(tld) && trimmed.count >= 4 {
            return URL(string: "https://\(trimmed)")
        }
    }
    return nil
}

private func detectEmailFromSelection(_ text: String) -> String? {
    let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
    if trimmed.isEmpty || trimmed.contains(where: { $0.isWhitespace }) {
        return nil
    }
    guard let atIdx = trimmed.firstIndex(of: "@") else { return nil }
    let local = trimmed[..<atIdx]
    let domain = trimmed[trimmed.index(after: atIdx)...]
    if !local.isEmpty && domain.contains(".") && !domain.hasPrefix(".") && !domain.hasSuffix(".") {
        return trimmed
    }
    return nil
}

private struct QuickConversionResult {
    let badgeText: String
    let copyValue: String
}

private func formatVnd(_ amount: Double) -> (String, String) {
    let rounded = Int64((amount / 1000.0).rounded() * 1000.0)
    let fmt = NumberFormatter()
    fmt.numberStyle = .decimal
    fmt.groupingSeparator = ","
    let full = "\(fmt.string(from: NSNumber(value: rounded)) ?? "\(rounded)") ₫"
    if amount >= 1_000_000 {
        let m = amount / 1_000_000.0
        return (String(format: "≈ %.2fM ₫", m), full)
    } else if amount >= 1_000 {
        let k = Int((amount / 1000.0).rounded())
        return ("≈ \(k)k ₫", full)
    }
    return ("≈ \(Int(amount.rounded())) ₫", "\(Int(amount.rounded())) ₫")
}

private func quickConvertSelection(_ raw: String) -> QuickConversionResult? {
    let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    if text.isEmpty || text.count > 48 || text.contains("\n") {
        return nil
    }

    // 1. Timezone to Vietnam (UTC+7): e.g. "14:00 JST", "09:30 PST", "18:15 UTC"
    if let re = try? NSRegularExpression(
        pattern: #"^([01]?\d|2[0-3]):([0-5]\d)\s*(JST|KST|SGT|CST|UTC|GMT|PST|PDT|EST|EDT)$"#,
        options: .caseInsensitive
    ) {
        let ns = text as NSString
        if let m = re.firstMatch(in: text, range: NSRange(location: 0, length: ns.length)),
           let hh = Int(ns.substring(with: m.range(at: 1))),
           let mm = Int(ns.substring(with: m.range(at: 2)))
        {
            let tz = ns.substring(with: m.range(at: 3)).uppercased()
            let offsets: [String: Int] = [
                "JST": 9, "KST": 9, "SGT": 8, "CST": 8,
                "UTC": 0, "GMT": 0, "PST": -8, "PDT": -7, "EST": -5, "EDT": -4,
            ]
            if let srcOff = offsets[tz] {
                let vnMinutes = ((hh * 60 + mm) + (7 - srcOff) * 60 % 1440 + 1440) % 1440
                let vnH = vnMinutes / 60
                let vnM = vnMinutes % 60
                let formatted = String(format: "%02d:%02d VN", vnH, vnM)
                return QuickConversionResult(badgeText: formatted, copyValue: formatted)
            }
        }
    }

    // 2. Currency -> VND (supports prefix or suffix symbols/codes)
    let ratesToVnd: [String: Double] = [
        "$": 25_400, "USD": 25_400, "US$": 25_400,
        "¥": 168, "JPY": 168, "￥": 168,
        "€": 27_400, "EUR": 27_400,
        "£": 32_200, "GBP": 32_200,
        "CNY": 3_520, "RMB": 3_520,
        "₩": 18.2, "KRW": 18.2,
        "SGD": 19_000, "AUD": 16_600, "TWD": 790,
    ]
    if let preRe = try? NSRegularExpression(
        pattern: #"^(\$|US\$|€|£|¥|￥|₩|USD|JPY|EUR|GBP|CNY|RMB|KRW|SGD|AUD|TWD)\s*([0-9][0-9,\.]*)$"#,
        options: .caseInsensitive
    ) {
        let ns = text as NSString
        if let m = preRe.firstMatch(in: text, range: NSRange(location: 0, length: ns.length)) {
            let sym = ns.substring(with: m.range(at: 1)).uppercased()
            let numStr = ns.substring(with: m.range(at: 2)).replacingOccurrences(of: ",", with: "")
            if let val = Double(numStr), val > 0, let rate = ratesToVnd[sym] {
                let (badge, full) = formatVnd(val * rate)
                return QuickConversionResult(badgeText: badge, copyValue: full)
            }
        }
    }
    if let sufRe = try? NSRegularExpression(
        pattern: #"^([0-9][0-9,\.]*)\s*(\$|US\$|€|£|¥|￥|₩|USD|JPY|EUR|GBP|CNY|RMB|KRW|SGD|AUD|TWD)$"#,
        options: .caseInsensitive
    ) {
        let ns = text as NSString
        if let m = sufRe.firstMatch(in: text, range: NSRange(location: 0, length: ns.length)) {
            let numStr = ns.substring(with: m.range(at: 1)).replacingOccurrences(of: ",", with: "")
            let sym = ns.substring(with: m.range(at: 2)).uppercased()
            if let val = Double(numStr), val > 0, let rate = ratesToVnd[sym] {
                let (badge, full) = formatVnd(val * rate)
                return QuickConversionResult(badgeText: badge, copyValue: full)
            }
        }
    }

    // 3. Temperature & Units
    if let unitRe = try? NSRegularExpression(
        pattern: #"^(-?[0-9]+(?:\.[0-9]+)?)\s*(°?\s*[CF]|km|mi|miles|kg|lb|lbs|cm|in|inch|inches)$"#,
        options: .caseInsensitive
    ) {
        let ns = text as NSString
        if let m = unitRe.firstMatch(in: text, range: NSRange(location: 0, length: ns.length)) {
            let numStr = ns.substring(with: m.range(at: 1))
            let unit = ns.substring(with: m.range(at: 2))
                .replacingOccurrences(of: " ", with: "")
                .replacingOccurrences(of: "°", with: "")
                .lowercased()
            if let val = Double(numStr) {
                switch unit {
                case "f":
                    let c = (val - 32.0) * 5.0 / 9.0
                    let s = String(format: "%.1f°C", c)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "c":
                    let f = val * 9.0 / 5.0 + 32.0
                    let s = String(format: "%.1f°F", f)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "km":
                    let s = String(format: "%.2f mi", val * 0.621371)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "mi", "miles":
                    let s = String(format: "%.2f km", val * 1.60934)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "kg":
                    let s = String(format: "%.2f lb", val * 2.20462)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "lb", "lbs":
                    let s = String(format: "%.2f kg", val * 0.453592)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "cm":
                    let s = String(format: "%.2f in", val / 2.54)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                case "in", "inch", "inches":
                    let s = String(format: "%.1f cm", val * 2.54)
                    return QuickConversionResult(badgeText: s, copyValue: s)
                default:
                    break
                }
            }
        }
    }

    return nil
}

private func openUrlInPreferredBrowser(_ url: URL, preferChrome: Bool) {
    if preferChrome,
       let chromeUrl = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.google.Chrome")
    {
        let conf = NSWorkspace.OpenConfiguration()
        conf.activates = true
        NSWorkspace.shared.open([url], withApplicationAt: chromeUrl, configuration: conf, completionHandler: nil)
        return
    }
    NSWorkspace.shared.open(url)
}

private final class NonActivatingPopupPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

private final class PopupHoverButton: NSButton {
    private var tracking: NSTrackingArea?
    private var isHovered = false
    private let symbolIconName: String?
    var isAccent = false { didSet { refreshColors() } }
    var isSuccessTint = false { didSet { refreshColors() } }
    var isDanger = false { didSet { refreshColors() } }
    var onPress: (() -> Void)?

    init(
        title: String = "",
        symbolName: String? = nil,
        tooltip: String? = nil,
        fontSize: CGFloat = 12.0,
        weight: NSFont.Weight = .medium
    ) {
        self.symbolIconName = symbolName
        super.init(frame: .zero)
        self.title = title
        self.toolTip = tooltip
        isBordered = false
        wantsLayer = true
        layer?.cornerRadius = 6.0
        font = NSFont.systemFont(ofSize: fontSize, weight: weight)
        target = self
        action = #selector(handleClick)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)

        if let sym = symbolName,
           let baseImg = NSImage(systemSymbolName: sym, accessibilityDescription: tooltip)
        {
            let cfg = NSImage.SymbolConfiguration(pointSize: 13.0, weight: .medium)
            let sized = baseImg.withSymbolConfiguration(cfg) ?? baseImg
            sized.isTemplate = true
            self.image = sized
            self.imagePosition = title.isEmpty ? .imageOnly : .imageLeading
            self.contentTintColor = .white
        }
        refreshColors()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    @objc private func handleClick() {
        onPress?()
    }

    override var intrinsicContentSize: NSSize {
        if symbolIconName != nil && title.isEmpty {
            return NSSize(width: 30.0, height: 26.0)
        }
        let base = super.intrinsicContentSize
        return NSSize(width: base.width + 12.0, height: 26.0)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = tracking {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        isHovered = true
        refreshColors()
    }

    override func mouseExited(with event: NSEvent) {
        isHovered = false
        refreshColors()
    }

    private func refreshColors() {
        if isDanger {
            layer?.backgroundColor = (
                isHovered
                    ? NSColor(calibratedRed: 0.94, green: 0.27, blue: 0.27, alpha: 0.34)
                    : NSColor(calibratedRed: 0.94, green: 0.27, blue: 0.27, alpha: 0.16)
            ).cgColor
        } else if isAccent {
            layer?.backgroundColor = (
                isHovered
                    ? NSColor(calibratedRed: 0.23, green: 0.51, blue: 0.96, alpha: 0.98)
                    : NSColor(calibratedRed: 0.18, green: 0.44, blue: 0.88, alpha: 0.86)
            ).cgColor
        } else if isSuccessTint {
            layer?.backgroundColor = (
                isHovered
                    ? NSColor(calibratedRed: 0.06, green: 0.72, blue: 0.51, alpha: 0.32)
                    : NSColor(calibratedRed: 0.06, green: 0.72, blue: 0.51, alpha: 0.18)
            ).cgColor
        } else {
            layer?.backgroundColor = (
                isHovered
                    ? NSColor(calibratedWhite: 1.0, alpha: 0.16)
                    : NSColor(calibratedWhite: 1.0, alpha: 0.05)
            ).cgColor
        }

        let fgColor: NSColor = if isDanger {
            NSColor(calibratedRed: 0.99, green: 0.65, blue: 0.65, alpha: 1.0)
        } else if isSuccessTint {
            NSColor(calibratedRed: 0.43, green: 0.95, blue: 0.74, alpha: 1.0)
        } else {
            .white
        }
        contentTintColor = fgColor

        if !title.isEmpty {
            attributedTitle = NSAttributedString(
                string: title,
                attributes: [
                    .foregroundColor: fgColor,
                    .font: font ?? NSFont.systemFont(ofSize: 12.0, weight: .medium),
                ]
            )
        }
    }
}

private final class SelectionPopupController {
    static let shared = SelectionPopupController()

    private var panel: NonActivatingPopupPanel?
    private var rootBox: NSView?
    private var rootStack: NSStackView?
    private var actionRow: NSStackView?

    private var translateSection: NSStackView?
    private var translateWidthCons: NSLayoutConstraint?
    private var translatePairLabel: NSTextField?
    private var langButtons: [(String, PopupHoverButton)] = []
    private var translateScroll: NSScrollView?
    private var translateTextView: NSTextView?
    private var heightConstraint: NSLayoutConstraint?

    private var textToolsSection: NSStackView?
    private var statsLabel: NSTextField?
    private var copyTrButton: PopupHoverButton?
    private var closeTrButton: PopupHoverButton?
    private var upperCaseBtn: PopupHoverButton?
    private var lowerCaseBtn: PopupHoverButton?
    private var titleCaseBtn: PopupHoverButton?

    private var currentText = ""
    private var currentEditable = false
    private var currentTargetLang = "vi"
    private var currentPreferChrome = true
    private var currentStrings: [String: String] = [:]

    private func uiStr(_ key: String, _ fallback: String) -> String {
        if let v = currentStrings[key], !v.isEmpty {
            return v
        }
        return fallback
    }
    private var anchorCgX = 0.0
    private var anchorCgY = 0.0
    private var anchorSelRect: CGRect? = nil
    private var translateExpanded = false
    private var textToolsExpanded = false
    private var latestTranslatedText = ""
    private var translateSeq: UInt64 = 0

    private func ensurePanel() -> NonActivatingPopupPanel {
        if let p = panel {
            return p
        }

        let p = NonActivatingPopupPanel(
            contentRect: NSRect(x: 100, y: 100, width: 220, height: 40),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        p.level = NSWindow.Level(rawValue: 26)
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        p.becomesKeyOnlyIfNeeded = true
        p.hidesOnDeactivate = false

        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor(calibratedRed: 0.06, green: 0.09, blue: 0.16, alpha: 0.96).cgColor
        container.layer?.cornerRadius = 10.0
        container.layer?.borderWidth = 1.0
        container.layer?.borderColor = NSColor(calibratedRed: 0.58, green: 0.64, blue: 0.72, alpha: 0.28).cgColor
        container.translatesAutoresizingMaskIntoConstraints = false

        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6.0
        stack.detachesHiddenViews = true
        stack.translatesAutoresizingMaskIntoConstraints = false

        let actRow = NSStackView()
        actRow.orientation = .horizontal
        actRow.alignment = .centerY
        actRow.spacing = 4.0

        // Expandable inline translation section (detached until user toggles Translate)
        let trSection = NSStackView()
        trSection.orientation = .vertical
        trSection.alignment = .leading
        trSection.spacing = 6.0

        let divider = NSView()
        divider.wantsLayer = true
        divider.layer?.backgroundColor = NSColor(calibratedWhite: 1.0, alpha: 0.12).cgColor
        divider.translatesAutoresizingMaskIntoConstraints = false
        divider.heightAnchor.constraint(equalToConstant: 1.0).isActive = true

        let trHeader = NSStackView()
        trHeader.orientation = .horizontal
        trHeader.alignment = .centerY
        trHeader.spacing = 4.0

        let pairLbl = NSTextField(labelWithString: "AUTO → VI")
        pairLbl.font = NSFont.systemFont(ofSize: 11.5, weight: .semibold)
        pairLbl.textColor = NSColor(calibratedRed: 0.58, green: 0.77, blue: 0.99, alpha: 1.0)
        pairLbl.setContentHuggingPriority(.required, for: .horizontal)
        trHeader.addArrangedSubview(pairLbl)

        var builtLangs: [(String, PopupHoverButton)] = []
        for (code, lbl, tip) in [
            ("vi", "VI", "Tiếng Việt"),
            ("en", "EN", "English"),
            ("ja", "JA", "Tiếng Nhật"),
            ("zh-Hans", "ZH-S", "Trung Giản thể"),
            ("zh-Hant", "ZH-T", "Trung Phồn thể"),
        ] {
            let b = PopupHoverButton(title: lbl, tooltip: tip, fontSize: 11.0, weight: .semibold)
            b.onPress = { [weak self] in
                self?.switchTranslationTarget(code)
            }
            trHeader.addArrangedSubview(b)
            builtLangs.append((code, b))
        }

        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        trHeader.addArrangedSubview(spacer)

        let cpTr = PopupHoverButton(symbolName: "doc.on.doc", tooltip: "Copy bản dịch")
        cpTr.onPress = { [weak self] in
            self?.copyLatestTranslation()
        }
        trHeader.addArrangedSubview(cpTr)

        let clsTr = PopupHoverButton(symbolName: "xmark", tooltip: "Đóng")
        clsTr.isDanger = true
        clsTr.onPress = { [weak self] in
            self?.hide()
        }
        trHeader.addArrangedSubview(clsTr)

        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.translatesAutoresizingMaskIntoConstraints = false
        let tv = NSTextView()
        tv.isEditable = false
        tv.isSelectable = true
        tv.drawsBackground = false
        tv.font = NSFont.systemFont(ofSize: 12.8, weight: .regular)
        tv.textColor = .white
        tv.textContainerInset = NSSize(width: 2.0, height: 2.0)
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        scroll.documentView = tv

        let hCons = scroll.heightAnchor.constraint(equalToConstant: 44.0)
        hCons.isActive = true
        let wCons = scroll.widthAnchor.constraint(greaterThanOrEqualToConstant: 370.0)
        wCons.isActive = false

        trSection.addArrangedSubview(divider)
        trSection.addArrangedSubview(trHeader)
        trSection.addArrangedSubview(scroll)
        divider.widthAnchor.constraint(equalTo: trSection.widthAnchor).isActive = true
        trHeader.widthAnchor.constraint(equalTo: trSection.widthAnchor).isActive = true
        scroll.widthAnchor.constraint(equalTo: trSection.widthAnchor).isActive = true

        // Expandable Aa text tools mini-drawer (Word/Char count + UPPER / lower / Title)
        let ttSection = NSStackView()
        ttSection.orientation = .vertical
        ttSection.alignment = .leading
        ttSection.spacing = 6.0

        let ttDiv = NSView()
        ttDiv.wantsLayer = true
        ttDiv.layer?.backgroundColor = NSColor(calibratedWhite: 1.0, alpha: 0.12).cgColor
        ttDiv.translatesAutoresizingMaskIntoConstraints = false
        ttDiv.heightAnchor.constraint(equalToConstant: 1.0).isActive = true

        let ttRow = NSStackView()
        ttRow.orientation = .horizontal
        ttRow.alignment = .centerY
        ttRow.spacing = 4.0

        let stLbl = NSTextField(labelWithString: "0w · 0c")
        stLbl.font = NSFont.monospacedDigitSystemFont(ofSize: 11.0, weight: .medium)
        stLbl.textColor = NSColor(calibratedRed: 0.58, green: 0.64, blue: 0.72, alpha: 1.0)
        stLbl.setContentHuggingPriority(.required, for: .horizontal)
        ttRow.addArrangedSubview(stLbl)

        let upperBtn = PopupHoverButton(title: "UPPER", tooltip: "Đổi thành CHỮ HOA", fontSize: 11.0, weight: .semibold)
        upperBtn.onPress = { [weak self] in
            self?.applyCaseTransform { $0.uppercased() }
        }
        ttRow.addArrangedSubview(upperBtn)

        let lowerBtn = PopupHoverButton(title: "lower", tooltip: "Đổi thành chữ thường", fontSize: 11.0, weight: .semibold)
        lowerBtn.onPress = { [weak self] in
            self?.applyCaseTransform { $0.lowercased() }
        }
        ttRow.addArrangedSubview(lowerBtn)

        let titleBtn = PopupHoverButton(title: "Title", tooltip: "Viết Hoa Đầu Từ", fontSize: 11.0, weight: .semibold)
        titleBtn.onPress = { [weak self] in
            self?.applyCaseTransform { $0.localizedCapitalized }
        }
        ttRow.addArrangedSubview(titleBtn)

        ttSection.addArrangedSubview(ttDiv)
        ttSection.addArrangedSubview(ttRow)
        ttDiv.widthAnchor.constraint(equalTo: ttSection.widthAnchor).isActive = true
        ttRow.widthAnchor.constraint(equalTo: ttSection.widthAnchor).isActive = true

        stack.addArrangedSubview(actRow)

        container.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: container.topAnchor, constant: 6.0),
            stack.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: -6.0),
            stack.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 7.0),
            stack.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -7.0),
        ])

        p.contentView = container
        panel = p
        rootBox = container
        rootStack = stack
        actionRow = actRow
        translateSection = trSection
        translateWidthCons = wCons
        translatePairLabel = pairLbl
        langButtons = builtLangs
        translateScroll = scroll
        translateTextView = tv
        heightConstraint = hCons
        textToolsSection = ttSection
        statsLabel = stLbl
        copyTrButton = cpTr
        closeTrButton = clsTr
        self.upperCaseBtn = upperBtn
        self.lowerCaseBtn = lowerBtn
        self.titleCaseBtn = titleBtn
        return p
    }

    private func attachSubSection(_ sec: NSStackView?) {
        guard let stack = rootStack, let sec = sec else { return }
        if !stack.arrangedSubviews.contains(sec) {
            stack.addArrangedSubview(sec)
            sec.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        sec.isHidden = false
    }

    private func detachSubSection(_ sec: NSStackView?) {
        guard let stack = rootStack, let sec = sec else { return }
        sec.isHidden = true
        if stack.arrangedSubviews.contains(sec) {
            stack.removeArrangedSubview(sec)
            sec.removeFromSuperview()
        }
    }

    private func rebuildActionButtons() {
        guard let actRow = actionRow else { return }
        for view in actRow.arrangedSubviews {
            actRow.removeArrangedSubview(view)
            view.removeFromSuperview()
        }

        let copyBtn = PopupHoverButton(
            symbolName: "doc.on.doc",
            tooltip: uiStr("popup.copy", "Copy")
        )
        copyBtn.onPress = { [weak self] in
            guard let self = self else { return }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(self.currentText, forType: .string)
            self.hide()
        }
        actRow.addArrangedSubview(copyBtn)

        if currentEditable {
            let cutBtn = PopupHoverButton(symbolName: "scissors", tooltip: uiStr("popup.cut", "Cut"))
            cutBtn.onPress = { [weak self] in
                self?.hide()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) {
                    sendSyntheticCommandKey(7) // Cmd+X
                }
            }
            actRow.addArrangedSubview(cutBtn)

            let pasteBtn = PopupHoverButton(
                symbolName: "doc.on.clipboard",
                tooltip: uiStr("popup.paste_plain", "Paste Plain Text")
            )
            pasteBtn.onPress = { [weak self] in
                self?.hide()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) {
                    stripCurrentPasteboardToPlainText()
                    sendSyntheticCommandKey(9) // Cmd+V
                }
            }
            actRow.addArrangedSubview(pasteBtn)
        }

        if let url = detectUrlFromSelection(currentText) {
            let linkBtn = PopupHoverButton(
                symbolName: "link",
                tooltip: uiStr("popup.open_url", "Open URL")
            )
            linkBtn.onPress = { [weak self] in
                guard let self = self else { return }
                let pref = self.currentPreferChrome
                self.hide()
                openUrlInPreferredBrowser(url, preferChrome: pref)
            }
            actRow.addArrangedSubview(linkBtn)
        } else if let email = detectEmailFromSelection(currentText),
                  let mailUrl = URL(string: "mailto:\(email)")
        {
            let mailBtn = PopupHoverButton(
                symbolName: "envelope",
                tooltip: uiStr("popup.send_email", "Send Email")
            )
            mailBtn.onPress = { [weak self] in
                self?.hide()
                NSWorkspace.shared.open(mailUrl)
            }
            actRow.addArrangedSubview(mailBtn)
        }

        let searchBtn = PopupHoverButton(
            symbolName: "magnifyingglass",
            tooltip: uiStr("popup.web_search", "Web Search")
        )
        searchBtn.onPress = { [weak self] in
            guard let self = self else { return }
            let pref = self.currentPreferChrome
            let q = self.currentText
            self.hide()
            if let encoded = q.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
               let url = URL(string: "https://www.google.com/search?q=\(encoded)")
            {
                openUrlInPreferredBrowser(url, preferChrome: pref)
            }
        }
        actRow.addArrangedSubview(searchBtn)

        let mapsBtn = PopupHoverButton(
            symbolName: "map",
            tooltip: uiStr("popup.open_maps", "Open Maps")
        )
        mapsBtn.onPress = { [weak self] in
            guard let self = self else { return }
            let pref = self.currentPreferChrome
            let q = self.currentText
            self.hide()
            if let encoded = q.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
               let url = URL(string: "https://www.google.com/maps/search/?api=1&query=\(encoded)")
            {
                openUrlInPreferredBrowser(url, preferChrome: pref)
            }
        }
        actRow.addArrangedSubview(mapsBtn)

        let caseBtn = PopupHoverButton(
            symbolName: "textformat",
            tooltip: uiStr("popup.text_tools", "Word Count & Case Transform (Aa)")
        )
        caseBtn.onPress = { [weak self] in
            self?.toggleTextToolsDrawer()
        }
        actRow.addArrangedSubview(caseBtn)

        if let conv = quickConvertSelection(currentText) {
            let tip = uiStr("popup.click_to_copy", "Click to copy: {value}")
                .replacingOccurrences(of: "{value}", with: conv.copyValue)
            let convBtn = PopupHoverButton(
                title: conv.badgeText,
                tooltip: tip,
                fontSize: 11.5,
                weight: .semibold
            )
            convBtn.isSuccessTint = true
            convBtn.onPress = { [weak self] in
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(conv.copyValue, forType: .string)
                self?.hide()
            }
            actRow.addArrangedSubview(convBtn)
        }

        let trBtn = PopupHoverButton(
            symbolName: "globe",
            tooltip: uiStr("popup.quick_translate", "Quick Translate")
        )
        trBtn.isAccent = true
        trBtn.onPress = { [weak self] in
            self?.toggleTranslationDrawer()
        }
        actRow.addArrangedSubview(trBtn)
    }

    private func toggleTextToolsDrawer() {
        if textToolsExpanded {
            textToolsExpanded = false
            detachSubSection(textToolsSection)
            layoutAndPositionPanel()
            return
        }
        translateExpanded = false
        translateSeq &+= 1
        translateWidthCons?.isActive = false
        detachSubSection(translateSection)

        let wordCount = currentText.split { $0.isWhitespace }.count
        let charCount = currentText.count
        statsLabel?.stringValue = "\(wordCount)w · \(charCount)c"
        textToolsExpanded = true
        attachSubSection(textToolsSection)
        layoutAndPositionPanel()
    }

    private func applyCaseTransform(_ transform: (String) -> String) {
        let transformed = transform(currentText)
        let shouldPaste = currentEditable
        hide()
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(transformed, forType: .string)
        if shouldPaste {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) {
                sendSyntheticCommandKey(9) // Cmd+V replaces selected text cleanly
            }
        }
    }

    private func toggleTranslationDrawer() {
        if translateExpanded {
            translateExpanded = false
            translateSeq &+= 1
            translateWidthCons?.isActive = false
            detachSubSection(translateSection)
            layoutAndPositionPanel()
            return
        }
        startInlineTranslation(targetLang: currentTargetLang)
    }

    private func switchTranslationTarget(_ target: String) {
        currentTargetLang = target
        startInlineTranslation(targetLang: target)
    }

    private func refreshLangPills() {
        for (code, btn) in langButtons {
            btn.isAccent = (code == currentTargetLang)
        }
    }

    private func compactTag(_ code: String) -> String {
        switch code {
        case "zh-Hans": return "ZH-S"
        case "zh-Hant": return "ZH-T"
        default: return code.uppercased()
        }
    }

    private func startInlineTranslation(targetLang: String) {
        textToolsExpanded = false
        detachSubSection(textToolsSection)

        translateExpanded = true
        translateWidthCons?.isActive = true
        attachSubSection(translateSection)
        refreshLangPills()

        let textSnapshot = currentText
        let tgt = normalizeIsoLang(targetLang)
        translateSeq &+= 1
        let mySeq = translateSeq

        let srcGuessPtr = textSnapshot.withCString { omniSwiftDetectLang($0) }
        let srcCode = srcGuessPtr.map {
            let s = String(cString: $0)
            omniSwiftFreeStr($0)
            return s
        } ?? "en"

        translatePairLabel?.stringValue = "\(compactTag(srcCode)) → \(compactTag(tgt))"
        latestTranslatedText = ""
        updateTranslateDisplayText(uiStr("popup.translating", "Translating..."))

        if srcCode == tgt {
            latestTranslatedText = textSnapshot
            updateTranslateDisplayText(textSnapshot)
            return
        }

        let lines = textSnapshot
            .components(separatedBy: "\n")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        let payloadLines = lines.isEmpty ? [textSnapshot] : lines
        guard let jsonData = try? JSONSerialization.data(withJSONObject: payloadLines, options: []),
              let jsonStr = String(data: jsonData, encoding: .utf8)
        else {
            return
        }

        let notInstalledTpl = uiStr(
            "popup.not_installed",
            "⚠️ Offline language pack not installed ({src} → {tgt}) in macOS Settings."
        )
        let trFailedStr = uiStr("popup.translation_failed", "Translation failed")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            class StreamBridgeCtx {
                let controller: SelectionPopupController
                let expectedSeq: UInt64
                var lines: [String]
                init(controller: SelectionPopupController, expectedSeq: UInt64, count: Int) {
                    self.controller = controller
                    self.expectedSeq = expectedSeq
                    self.lines = Array(repeating: "", count: count)
                }
            }

            guard let strongSelf = self else { return }
            let box = StreamBridgeCtx(controller: strongSelf, expectedSeq: mySeq, count: payloadLines.count)
            let rawPtr = Unmanaged.passUnretained(box).toOpaque()

            let cb: OmniTranslateLineCallback = { idx, cstr, ctxPtr in
                guard let ctxPtr = ctxPtr else { return 0 }
                let ctxObj = Unmanaged<StreamBridgeCtx>.fromOpaque(ctxPtr).takeUnretainedValue()
                let i = Int(idx)
                let text = String(cString: cstr)
                if i >= 0 && i < ctxObj.lines.count {
                    ctxObj.lines[i] = text
                }
                let joined = ctxObj.lines.filter { !$0.isEmpty }.joined(separator: "\n")
                DispatchQueue.main.async {
                    guard ctxObj.controller.translateSeq == ctxObj.expectedSeq else { return }
                    ctxObj.controller.latestTranslatedText = joined
                    ctxObj.controller.updateTranslateDisplayText(joined)
                }
                return 1
            }

            let resPtr = srcCode.withCString { cSrc in
                tgt.withCString { cTgt in
                    jsonStr.withCString { cJson in
                        omniSwiftTranslateStream(cSrc, cTgt, cJson, cb, rawPtr)
                    }
                }
            }
            guard let resPtr = resPtr else { return }
            let respStr = String(cString: resPtr)
            omniSwiftFreeStr(resPtr)
            let partialLines = box.lines

            if let data = respStr.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            {
                let ok = (obj["ok"] as? Bool) ?? false
                let code = (obj["code"] as? String) ?? ""
                let outText: String
                if ok, let arr = obj["translations"] as? [String] {
                    outText = arr.joined(separator: "\n")
                } else if code == "not_installed" {
                    outText = notInstalledTpl
                        .replacingOccurrences(of: "{src}", with: srcCode.uppercased())
                        .replacingOccurrences(of: "{tgt}", with: tgt.uppercased())
                } else {
                    let err = (obj["error"] as? String) ?? trFailedStr
                    outText = "⚠️ \(err)"
                }
                DispatchQueue.main.async { [weak self] in
                    guard let self = self, self.translateSeq == mySeq else { return }
                    if ok {
                        self.latestTranslatedText = outText
                    } else if partialLines.allSatisfy({ $0.isEmpty }) {
                        self.latestTranslatedText = ""
                    }
                    self.updateTranslateDisplayText(outText)
                }
            }
        }
    }

    private func copyLatestTranslation() {
        let toCopy = latestTranslatedText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !toCopy.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(toCopy, forType: .string)
        hide()
    }

    private func updateTranslateDisplayText(_ text: String) {
        guard let tv = translateTextView, let hCons = heightConstraint else { return }
        tv.string = text
        let measureW: CGFloat = max((panel?.frame.width ?? 400.0) - 24.0, 350.0)
        let storage = NSTextStorage(
            string: text,
            attributes: [.font: NSFont.systemFont(ofSize: 12.8, weight: .regular)]
        )
        let container = NSTextContainer(size: NSSize(width: measureW, height: .greatestFiniteMagnitude))
        let mgr = NSLayoutManager()
        mgr.addTextContainer(container)
        storage.addLayoutManager(mgr)
        mgr.ensureLayout(for: container)
        let used = mgr.usedRect(for: container)
        let targetH = min(max(used.height + 12.0, 32.0), 190.0)
        hCons.constant = targetH
        layoutAndPositionPanel()
    }

    private func layoutAndPositionPanel() {
        guard let p = panel, let container = rootBox else { return }
        container.layoutSubtreeIfNeeded()
        let fitSize = container.fittingSize
        let w = max(fitSize.width, 64.0)
        let h = max(fitSize.height, 36.0)

        let cocoaCursor = cgPointToCocoa(anchorCgX, anchorCgY)
        let targetScreen = NSScreen.screens.first(where: { $0.frame.contains(cocoaCursor) })
            ?? NSScreen.main
            ?? NSScreen.screens.first
        let vis = targetScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)

        let anchorX: CGFloat
        let anchorTopCocoaY: CGFloat
        let anchorBotCocoaY: CGFloat
        if let selRect = anchorSelRect {
            let ph = primaryDisplayHeight()
            let selMidX = selRect.midX
            let selCocoaTop = ph - selRect.minY
            let selCocoaBot = ph - selRect.maxY
            anchorX = abs(selMidX - cocoaCursor.x) <= 280.0 ? selMidX : cocoaCursor.x
            anchorTopCocoaY = selCocoaTop
            anchorBotCocoaY = selCocoaBot
        } else {
            anchorX = cocoaCursor.x
            anchorTopCocoaY = cocoaCursor.y + 10.0
            anchorBotCocoaY = cocoaCursor.y - 18.0
        }

        var px = anchorX - w * 0.5
        px = min(max(px, vis.minX + 8.0), vis.maxX - w - 8.0)

        var py = anchorTopCocoaY + 10.0
        if py + h > vis.maxY - 8.0 {
            let belowY = anchorBotCocoaY - h - 10.0
            if belowY >= vis.minY + 8.0 {
                py = belowY
            } else {
                py = max(vis.minY + 8.0, min(py, vis.maxY - h - 8.0))
            }
        }

        let frame = NSRect(x: round(px), y: round(py), width: round(w), height: round(h))
        p.setFrame(frame, display: true)
        p.orderFrontRegardless()

        let cgFrame = cocoaRectToCg(frame)
        popupLock.lock()
        popupVisibleState = true
        popupCgFrameState = cgFrame
        popupLock.unlock()
    }

    private func refreshSubdrawerTooltips() {
        copyTrButton?.toolTip = uiStr("popup.copy_translation", "Copy translation")
        closeTrButton?.toolTip = uiStr("popup.close", "Close")
        upperCaseBtn?.toolTip = uiStr("popup.case_upper", "Convert to UPPERCASE")
        lowerCaseBtn?.toolTip = uiStr("popup.case_lower", "Convert to lowercase")
        titleCaseBtn?.toolTip = uiStr("popup.case_title", "Convert to Title Case")
        for (code, btn) in langButtons {
            let (key, fallback): (String, String) = {
                switch code {
                case "vi": return ("popup.lang_vi", "Vietnamese")
                case "en": return ("popup.lang_en", "English")
                case "ja": return ("popup.lang_ja", "Japanese")
                case "zh-Hans": return ("popup.lang_zh_hans", "Chinese (Simplified)")
                case "zh-Hant": return ("popup.lang_zh_hant", "Chinese (Traditional)")
                default: return ("", code.uppercased())
                }
            }()
            if !key.isEmpty {
                btn.toolTip = uiStr(key, fallback)
            }
        }
    }

    func show(
        cgX: Double,
        cgY: Double,
        snap: AXSelectionSnapshot,
        targetLang: String,
        preferChrome: Bool,
        strings: [String: String]
    ) {
        _ = ensurePanel()
        currentText = snap.text
        currentEditable = snap.isEditable
        currentTargetLang = normalizeIsoLang(targetLang)
        currentPreferChrome = preferChrome
        currentStrings = strings
        anchorCgX = cgX
        anchorCgY = cgY
        anchorSelRect = snap.selectionCgRect
        translateExpanded = false
        textToolsExpanded = false
        latestTranslatedText = ""
        translateSeq &+= 1
        translateWidthCons?.isActive = false
        detachSubSection(translateSection)
        detachSubSection(textToolsSection)
        refreshSubdrawerTooltips()
        rebuildActionButtons()
        layoutAndPositionPanel()
    }

    func hide() {
        translateSeq &+= 1
        translateExpanded = false
        textToolsExpanded = false
        translateWidthCons?.isActive = false
        detachSubSection(translateSection)
        detachSubSection(textToolsSection)
        panel?.orderOut(nil)
        popupLock.lock()
        popupVisibleState = false
        popupCgFrameState = .zero
        popupLock.unlock()
    }
}

@_cdecl("omni_swift_try_show_selection_popup")
public func omniSwiftTryShowSelectionPopup(
    _ cgX: Double,
    _ cgY: Double,
    _ targetLangPtr: UnsafePointer<CChar>,
    _ preferChrome: Int32,
    _ excludedJsonPtr: UnsafePointer<CChar>,
    _ stringsJsonPtr: UnsafePointer<CChar>
) -> Int32 {
    let targetLang = String(cString: targetLangPtr)
    let exJson = String(cString: excludedJsonPtr)
    let stringsJson = String(cString: stringsJsonPtr)
    var excluded: [String] = []
    if let data = exJson.data(using: .utf8),
       let arr = try? JSONSerialization.jsonObject(with: data) as? [String]
    {
        excluded = arr
    }
    var uiStrings: [String: String] = [:]
    if let data = stringsJson.data(using: .utf8),
       let dict = try? JSONSerialization.jsonObject(with: data) as? [String: String]
    {
        uiStrings = dict
    }

    // Read selection strictly OFF main thread (with 80ms AX messaging timeout + safe Cmd+C fallback)
    guard let snap = readFrontmostSelection(excludedBundles: excluded) else {
        return 0
    }

    popupLock.lock()
    popupVisibleState = true
    popupLock.unlock()

    DispatchQueue.main.async {
        SelectionPopupController.shared.show(
            cgX: cgX,
            cgY: cgY,
            snap: snap,
            targetLang: targetLang,
            preferChrome: preferChrome != 0,
            strings: uiStrings
        )
    }
    return 1
}

@_cdecl("omni_swift_hide_selection_popup")
public func omniSwiftHideSelectionPopup() {
    popupLock.lock()
    let wasVisible = popupVisibleState
    popupVisibleState = false
    popupCgFrameState = .zero
    popupLock.unlock()
    if !wasVisible {
        return
    }
    if Thread.isMainThread {
        SelectionPopupController.shared.hide()
    } else {
        DispatchQueue.main.async {
            SelectionPopupController.shared.hide()
        }
    }
}

@_cdecl("omni_swift_is_selection_popup_visible")
public func omniSwiftIsSelectionPopupVisible() -> Int32 {
    popupLock.lock()
    let vis = popupVisibleState
    popupLock.unlock()
    return vis ? 1 : 0
}

@_cdecl("omni_swift_is_point_in_selection_popup")
public func omniSwiftIsPointInSelectionPopup(_ cgX: Double, _ cgY: Double) -> Int32 {
    popupLock.lock()
    let vis = popupVisibleState
    let rect = popupCgFrameState
    popupLock.unlock()
    if !vis {
        return 0
    }
    let pt = CGPoint(x: cgX, y: cgY)
    return rect.insetBy(dx: -4.0, dy: -4.0).contains(pt) ? 1 : 0
}

@_cdecl("omni_swift_hide_selection_popup_if_outside")
public func omniSwiftHideSelectionPopupIfOutside(_ cgX: Double, _ cgY: Double) -> Int32 {
    popupLock.lock()
    let vis = popupVisibleState
    let rect = popupCgFrameState
    popupLock.unlock()
    if !vis {
        return 0
    }
    let pt = CGPoint(x: cgX, y: cgY)
    if rect.insetBy(dx: -4.0, dy: -4.0).contains(pt) {
        return 0
    }
    omniSwiftHideSelectionPopup()
    return 1
}
