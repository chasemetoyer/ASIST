// make-icon <out.iconset>: draws A.S.I.S.T.'s icon (U1.5) into every size iconutil expects.
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "AppIcon.iconset"
try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)

func render(_ px: Int) -> Data {
    let s = CGFloat(px)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                               bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    // macOS icon grid: the tile fills ~80% of the canvas with a continuous-corner radius.
    let inset = s * 0.1, tile = NSRect(x: inset, y: inset, width: s - 2 * inset, height: s - 2 * inset)
    // U1.5 (docs/U1-5-IDENTITY.md §2.6): Design A's paper and ink. The paper tile, a hairline edge so it
    // holds on a light Dock, and an original serif "A" drawn as shapes (never set in another's font).
    let paper = NSColor(calibratedRed: 0xf7 / 255.0, green: 0xf5 / 255.0, blue: 0xf0 / 255.0, alpha: 1)
    let ink = NSColor(calibratedRed: 0x1b / 255.0, green: 0x1a / 255.0, blue: 0x17 / 255.0, alpha: 1)
    let hairline = NSColor(calibratedRed: 0xc6 / 255.0, green: 0xc3 / 255.0, blue: 0xbe / 255.0, alpha: 1)
    let shape = NSBezierPath(roundedRect: tile, xRadius: tile.width * 0.225, yRadius: tile.width * 0.225)
    paper.setFill()
    shape.fill()
    hairline.setStroke()
    shape.lineWidth = max(1, tile.width * 0.012)
    shape.stroke()
    // The "A", in a 100-unit box (y flipped for AppKit): a thick right stem, a thin left one, a crossbar and
    // two feet, each filled in ink.
    let unit = tile.width / 100, ox = tile.minX, oy = tile.minY
    let parts: [[(CGFloat, CGFloat)]] = [
        [(46, 18), (56, 18), (79, 78), (67, 78)],
        [(46, 18), (50.5, 18), (30, 78), (25.5, 78)],
        [(35, 56), (62, 56), (62, 61), (35, 61)],
        [(18, 76), (37, 76), (37, 80), (18, 80)],
        [(60, 76), (87, 76), (87, 80), (60, 80)],
    ]
    ink.setFill()
    for part in parts {
        let path = NSBezierPath()
        for (i, p) in part.enumerated() {
            let point = NSPoint(x: ox + p.0 * unit, y: oy + (100 - p.1) * unit)
            if i == 0 { path.move(to: point) } else { path.line(to: point) }
        }
        path.close()
        path.fill()
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

for base in [16, 32, 128, 256, 512] {
    try! render(base).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base).png"))
    try! render(base * 2).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base)@2x.png"))
}
