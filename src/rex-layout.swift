import AppKit

struct Placement: Equatable {
    let rect: CGRect
    let focused: Bool
    let floating: Bool
    let gapOffset: CGRect
    let layerBounds: CGRect?
    var layerID: String? = nil
    var upperLayers: [CGRect] = []

    func followsLayer(from old: Placement?) -> Bool {
        guard let old, floating, old.floating, let layerID, old.layerID == layerID,
              let a = old.layerBounds, let b = layerBounds,
              a.width > 0, a.height > 0, b.width > 0, b.height > 0 else { return false }
        func same(_ x: CGFloat, _ y: CGFloat) -> Bool { abs(x - y) < 0.000001 }
        return same((old.rect.minX - a.minX) / a.width, (rect.minX - b.minX) / b.width) &&
               same((old.rect.minY - a.minY) / a.height, (rect.minY - b.minY) / b.height) &&
               same(old.rect.width / a.width, rect.width / b.width) &&
               same(old.rect.height / a.height, rect.height / b.height) &&
               same(old.gapOffset.origin.x, gapOffset.origin.x) && same(old.gapOffset.origin.y, gapOffset.origin.y) &&
               same(old.gapOffset.size.width, gapOffset.size.width) && same(old.gapOffset.size.height, gapOffset.size.height)
    }
}

enum SessionView {
    struct BlockPlacement {
        let rect: CGRect
        let gapOffset: CGRect
    }

    static func rect(_ value: Any?) -> CGRect? {
        guard let numbers = value as? [NSNumber], numbers.count == 4 else { return nil }
        return CGRect(x: numbers[0].doubleValue, y: numbers[1].doubleValue,
                      width: numbers[2].doubleValue, height: numbers[3].doubleValue)
    }

    static func find(_ block: String, in node: Any?) -> BlockPlacement? {
        if let object = node as? [String: Any] {
            if object["block_id"] as? String == block, let rect = rect(object["rect"]) {
                return BlockPlacement(rect: rect, gapOffset: .zero)
            }
            guard let split = object["split"] as? [String: Any] else { return nil }
            let parent = rect(object["rect"])
            for (branch, child) in [("before", split["before"]), ("after", split["after"])] {
                guard let found = find(block, in: child) else { continue }
                var gapOffset = found.gapOffset
                let after = branch == "after" ? 1.0 : 0.0
                if let parent, parent.width > 0, parent.height > 0 {
                    if split["direction"] as? String == "vertical" {
                        gapOffset.origin.y += after - (found.rect.minY - parent.minY) / parent.height
                        gapOffset.size.height -= found.rect.height / parent.height
                    } else {
                        gapOffset.origin.x += after - (found.rect.minX - parent.minX) / parent.width
                        gapOffset.size.width -= found.rect.width / parent.width
                    }
                }
                return BlockPlacement(rect: found.rect, gapOffset: gapOffset)
            }
        } else if let array = node as? [Any] {
            for child in array {
                if let found = find(block, in: child) { return found }
            }
        }
        return nil
    }

    static func contains(_ view: [String: Any], block: String) -> Bool {
        for window in view["windows"] as? [[String: Any]] ?? [] {
            for layer in window["layers"] as? [[String: Any]] ?? [] {
                for item in layer["blocks"] as? [[String: Any]] ?? [] where item["block_id"] as? String == block {
                    return true
                }
                if find(block, in: layer["layout"]) != nil { return true }
            }
        }
        return false
    }

    static func placement(_ view: [String: Any], block: String) -> Placement? {
        guard let active = view["active_window_id"] as? String,
              let window = (view["windows"] as? [[String: Any]])?.first(where: { $0["window_id"] as? String == active })
        else { return nil }
        let focused = window["focused_block_id"] as? String == block
        if let zoomed = window["zoomed_block_id"] as? String, !zoomed.isEmpty {
            let full = CGRect(x: 0, y: 0, width: 1, height: 1)
            return zoomed == block ? Placement(rect: full, focused: focused, floating: false, gapOffset: .zero, layerBounds: nil) : nil
        }
        let layers = window["layers"] as? [[String: Any]] ?? []
        for (index, layer) in layers.enumerated() {
            guard let kind = layer["kind"] as? String, kind == "tiled" || kind == "floating",
                  layer["state"] as? String != "minimized",
                  let found = find(block, in: layer["layout"]) else { continue }
            var upperLayers = [CGRect]()
            for upper in layers.dropFirst(index + 1) {
                guard upper["state"] as? String != "minimized", let layout = upper["layout"], !(layout is NSNull) else { continue }
                guard let bounds = rect(upper["bounds"]) else { return nil }
                upperLayers.append(bounds)
            }
            return Placement(rect: found.rect, focused: focused, floating: kind == "floating",
                             gapOffset: found.gapOffset, layerBounds: rect(layer["bounds"]),
                             layerID: layer["layer_id"] as? String, upperLayers: upperLayers)
        }
        return nil
    }
}

struct Chrome: Equatable {
    var top: CGFloat, left: CGFloat, right: CGFloat, bottom: CGFloat
    var gap: CGFloat, header: CGFloat, radius: CGFloat
    var floatTop: CGFloat

    static let cardRadius: CGFloat = 10
    static let minimumBody = CGSize(width: 81, height: 61)
    static let domain = "com.superlogical.rex" as CFString

    static func setting(_ key: String) -> Any? {
        CFPreferencesCopyAppValue("Workspace.\(key)" as CFString, domain)
    }

    static func sessionID(from value: Any?) -> String? {
        guard let data = value as? Data ?? (value as? String)?.data(using: .utf8),
              let info = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let id = info["sessionID"] as? String, !id.isEmpty else { return nil }
        return id
    }

    static func shownSession() -> String? {
        CFPreferencesAppSynchronize(domain)
        return sessionID(from: setting("lastFocusedSession"))
    }

    static func current(fullScreen: Bool = false, setting: (String) -> Any? = Chrome.setting) -> Chrome {
        CFPreferencesAppSynchronize(domain)
        let compact = setting("paneDensity") as? String == "compact"
        let edge: CGFloat = compact ? 0 : 8
        var chrome = Chrome(top: compact ? 41 : 46, left: edge, right: edge, bottom: edge,
                            gap: compact ? 1 : 8, header: compact ? 34 : 36, radius: compact ? 0 : cardRadius,
                            floatTop: compact ? 41 : 46)
        let headers = setting("paneHeaderVisibility") as? String
            ?? (((setting("showsPaneHeaders") as? NSNumber)?.boolValue ?? true) ? "always" : "never")
        if headers != "always" { chrome.header = 0 }
        let vertical = setting("tabStyle") as? String == "vertical"
        let bottomTabs = !vertical && setting("tabBarEdge") as? String == "bottom"
        let toolbar = setting("toolbarBehavior") as? String ?? "alwaysShow"
        if vertical || toolbar != "alwaysShow" { chrome.top = edge }
        if bottomTabs && toolbar == "alwaysShow" {
            chrome.bottom = chrome.top
            chrome.top = edge
        }
        var needsTitleStrip = bottomTabs
        if vertical {
            let collapsed = (setting("sidebarCollapsed") as? NSNumber)?.boolValue ?? false
            let onRight = setting("sidebarPosition") as? String == "right"
            if !collapsed {
                let width = CGFloat((setting("sidebarWidth") as? NSNumber)?.doubleValue ?? 240)
                if onRight { chrome.right = width } else { chrome.left = width }
            }
            needsTitleStrip = onRight || collapsed
        }
        chrome.floatTop = chrome.top + (needsTitleStrip && !fullScreen && toolbar == "alwaysShow" ? 34 : 0)
        return chrome
    }

    static func appearance() -> NSAppearance? {
        CFPreferencesAppSynchronize(domain)
        switch setting("appearance") as? String {
        case "light": return NSAppearance(named: .aqua)
        case "dark": return NSAppearance(named: .darkAqua)
        default: return nil
        }
    }

    func floatingFrame(_ layer: CGRect, in window: CGRect) -> CGRect {
        let width = window.width - left - right
        let height = window.height - floatTop - bottom
        return CGRect(x: window.minX + left + layer.minX * width,
                      y: window.minY + floatTop + layer.minY * height,
                      width: layer.width * width, height: layer.height * height)
    }

    func body(_ placement: Placement, in window: CGRect) -> CGRect? {
        let top = placement.floating ? floatTop : self.top
        let width = window.width - left - right
        let height = window.height - top - bottom
        let fraction = placement.rect
        let gapOffset = placement.gapOffset
        let x = window.minX + left + fraction.minX * width + gapOffset.origin.x * gap
        let y = window.minY + top + fraction.minY * height + gapOffset.origin.y * gap
        let right = x + fraction.width * width + gapOffset.size.width * gap
        let bottom = y + fraction.height * height + gapOffset.size.height * gap
        let border: CGFloat = radius > 0 || placement.floating ? 1 : 0
        let bodyX = x.rounded() + border
        let bodyY = y.rounded() + max(header, border)
        let body = CGRect(x: bodyX, y: bodyY, width: right.rounded() - border - bodyX,
                          height: bottom.rounded() - border - bodyY)
        guard body.size.width >= Self.minimumBody.width, body.size.height >= Self.minimumBody.height else { return nil }
        for layer in placement.upperLayers {
            if !floatingFrame(layer, in: window).intersection(body).isEmpty { return nil }
        }
        return body
    }
}

struct RexWindow {
    let number: CGWindowID
    let pid: pid_t
    let bounds: CGRect
}

enum WindowServer {
    static func list() -> [[String: Any]] {
        CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    }

    static func above(_ number: CGWindowID) -> [[String: Any]] {
        CGWindowListCopyWindowInfo([.optionOnScreenAboveWindow], number) as? [[String: Any]] ?? []
    }

    static func rexWindows(_ list: [[String: Any]]) -> [RexWindow] {
        list.compactMap { item in
            guard let owner = item[kCGWindowOwnerName as String] as? String,
                  owner == "Rex" || owner.hasPrefix("Rex "),
                  item[kCGWindowLayer as String] as? Int == 0,
                  let number = item[kCGWindowNumber as String] as? CGWindowID,
                  let pid = item[kCGWindowOwnerPID as String] as? pid_t,
                  let dictionary = item[kCGWindowBounds as String] as? NSDictionary,
                  let bounds = CGRect(dictionaryRepresentation: dictionary),
                  bounds.width > 200, bounds.height > 150 else { return nil }
            return RexWindow(number: number, pid: pid, bounds: bounds)
        }
    }

    static let isFullScreen: (CGWindowID) -> Bool = {
        typealias Connection = @convention(c) () -> UInt32
        typealias CopySpaces = @convention(c) (UInt32, UInt32, CFArray) -> Unmanaged<CFArray>?
        typealias SpaceType = @convention(c) (UInt32, UInt64) -> Int32
        let loaded = UnsafeMutableRawPointer(bitPattern: -2)
        guard let connection = dlsym(loaded, "CGSMainConnectionID"),
              let copy = dlsym(loaded, "CGSCopySpacesForWindows"),
              let kind = dlsym(loaded, "CGSSpaceGetType") else { return { _ in false } }
        let mainConnection = unsafeBitCast(connection, to: Connection.self)
        let copySpaces = unsafeBitCast(copy, to: CopySpaces.self)
        let spaceType = unsafeBitCast(kind, to: SpaceType.self)
        return { window in
            let cid = mainConnection()
            let allSpaces: UInt32 = 7
            let spaces = copySpaces(cid, allSpaces, [window] as CFArray)?.takeRetainedValue() as? [NSNumber] ?? []
            return spaces.contains { spaceType(cid, $0.uint64Value) == 4 }
        }
    }()

    static func bounds(of number: CGWindowID) -> CGRect? {
        let info = CGWindowListCopyWindowInfo([.optionIncludingWindow], number) as? [[String: Any]] ?? []
        guard let item = info.first, (item[kCGWindowIsOnscreen as String] as? Bool) ?? false,
              let dictionary = item[kCGWindowBounds as String] as? NSDictionary else { return nil }
        return CGRect(dictionaryRepresentation: dictionary)
    }
}
