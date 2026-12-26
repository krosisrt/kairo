// The grid's bench in WKWebView, the web view of Skein on macOS (SKEIN-68):
//   python3 -m http.server -b 127.0.0.1 -d <dist> 8931 &  swift wkwebview.swift http://127.0.0.1:8931/index.html <shot.png>
// It shows a window for about a minute. The wheel's events go straight to the view: no permission.
import AppKit
import WebKit

final class Bench: NSObject, WKScriptMessageHandler {
  var view: WKWebView!
  var timer: Timer?
  var sent = 0
  func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
    guard let text = m.body as? String, let d = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any], let what = d["what"] as? String else { return }
    switch what {
    case "wheel": wheel()
    case "wheel-end":
      timer?.invalidate()
      view.takeSnapshot(with: nil) { image, _ in
        if let t = image?.tiffRepresentation, let png = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:]) { try? png.write(to: URL(fileURLWithPath: CommandLine.arguments[2])) }
      }
    case "done": exit(0)
    default:
      if let data = d["data"], let out = try? JSONSerialization.data(withJSONObject: data, options: [.sortedKeys]) { print(String(decoding: out, as: UTF8.self)); fflush(stdout) }
    }
  }
  // A trackpad's flick, again and again: 120 events a second, up to 160 px each, slowing down.
  func wheel() {
    sent = 0
    timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 120, repeats: true) { [self] _ in
      let push = Int32(160.0 * pow(0.97, Double(sent % 100)))
      sent += 1
      guard let e = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -push, wheel2: 0, wheel3: 0) else { return }
      let on = view.window!.convertPoint(toScreen: NSPoint(x: 700, y: 400))
      e.location = CGPoint(x: on.x, y: NSScreen.screens[0].frame.height - on.y)
      if let n = NSEvent(cgEvent: e) { view.scrollWheel(with: n) }
    }
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let bench = Bench()
let config = WKWebViewConfiguration()
config.userContentController.add(bench, name: "bench")
let window = NSWindow(contentRect: NSRect(x: 80, y: 80, width: 1400, height: 900), styleMask: [.titled], backing: .buffered, defer: false)
window.title = "Skein grid bench (closes by itself)"
bench.view = WKWebView(frame: window.contentView!.bounds, configuration: config)
bench.view.autoresizingMask = [.width, .height]
window.contentView!.addSubview(bench.view)
window.orderFrontRegardless()
print("{\"screenHz\": \(NSScreen.main?.maximumFramesPerSecond ?? 0)}")
bench.view.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
DispatchQueue.main.asyncAfter(deadline: .now() + 180) { print("no answer in 180 s"); exit(1) }
app.run()
