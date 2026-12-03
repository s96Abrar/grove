import Foundation
import SwiftTerm
final class D: TerminalDelegate { func send(source: Terminal, data: ArraySlice<UInt8>) {} }
let bytes = [UInt8](try! Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
let chunks: [[UInt8]] = stride(from: 0, to: bytes.count, by: 4096).map { Array(bytes[$0..<min($0 + 4096, bytes.count)]) }
for run in 1...3 {
  let t = Terminal(delegate: D(), options: TerminalOptions(cols: 120, rows: 40, scrollback: 10000))
  let start = DispatchTime.now().uptimeNanoseconds
  for c in chunks { t.feed(byteArray: c) }
  let s = Double(DispatchTime.now().uptimeNanoseconds - start) / 1e9
  print(String(format: "SwiftTerm run %d: %.3f s  %.1f MB/s", run, s, Double(bytes.count) / 1e6 / s))
}
