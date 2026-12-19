// Draws the app icon from assets/rocket-blue.png and the Gears menu bar icon from assets/logo.svg.
import AppKit
import SwiftUI

func render(_ w: Int, _ path: String, _ draw: (CGFloat) -> Void) {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: w, bitsPerSample: 8, samplesPerPixel: 4,
                               hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current!.imageInterpolation = .high
    draw(CGFloat(w))
    try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: path))
}
func rgb(_ h: Int) -> NSColor {
    NSColor(deviceRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1)
}
let color = NSImage(contentsOfFile: "assets/rocket-blue.png")!
let mono = NSImage(contentsOfFile: "assets/logo.svg")!

func appIcon(_ w: Int, _ path: String) {
    render(w, path) { s in
        // Apple's grid: the tile fills 824 of 1024 points.
        let tile = NSRect(x: s * 100 / 1024, y: s * 100 / 1024, width: s * 824 / 1024, height: s * 824 / 1024)
        let cg = NSGraphicsContext.current!.cgContext
        // The smooth corner and soft shadow macOS gives its own icons.
        let shape = RoundedRectangle(cornerRadius: s * 185.4 / 1024, style: .continuous).path(in: tile).cgPath
        cg.saveGState()
        cg.setShadow(offset: CGSize(width: 0, height: -s * 10 / 1024), blur: s * 20 / 1024, color: CGColor(gray: 0, alpha: 0.3))
        cg.addPath(shape); cg.setFillColor(CGColor(gray: 1, alpha: 1)); cg.fillPath()
        cg.restoreGState()
        cg.saveGState()
        cg.addPath(shape); cg.clip()
        NSGradient(starting: rgb(0xffffff), ending: rgb(0xdcdcfb))!.draw(in: tile, angle: -90)
        cg.restoreGState()
        let i = tile.width * 0.05
        color.draw(in: tile.insetBy(dx: i, dy: i))
    }
}
try? FileManager.default.createDirectory(atPath: "build/Titan.iconset", withIntermediateDirectories: true)
for p in [16, 32, 128, 256, 512] {
    appIcon(p, "build/Titan.iconset/icon_\(p)x\(p).png")
    appIcon(p * 2, "build/Titan.iconset/icon_\(p)x\(p)@2x.png")
}
appIcon(512, "icons/icon.png")
render(44, "icons/tray.png") { s in mono.draw(in: NSRect(x: 2, y: 2, width: s - 4, height: s - 4)) }
