import Foundation

final class LeafOutput {
    let queue = DispatchQueue(label: "leaf.surface.output")

    func send(kind: UInt8, _ body: Data, written: (() -> Void)? = nil) {
        var header = Data([kind])
        var length = UInt32(body.count).littleEndian
        header.append(Data(bytes: &length, count: 4))
        queue.async {
            do {
                try FileHandle.standardOutput.write(contentsOf: header)
                try FileHandle.standardOutput.write(contentsOf: body)
            } catch {
                exit(0)
            }
            written?()
        }
    }

    func tell(_ object: [String: Any]) -> Bool {
        guard let data = try? JSONSerialization.data(withJSONObject: object) else { return false }
        send(kind: UInt8(ascii: "J"), data)
        return true
    }

    func close() {
        _ = tell(["closed": [String: Any]()])
        queue.async { exit(0) }
    }
}
