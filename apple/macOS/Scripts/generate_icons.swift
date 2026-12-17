import Cocoa
import CoreGraphics
import Foundation

guard CommandLine.arguments.count >= 2 else {
    fputs("Usage: generate_icons <output_resources_dir>\n", stderr)
    exit(1)
}

let outDir = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let fm = FileManager.default
try fm.createDirectory(at: outDir, withIntermediateDirectories: true)

let workBase: URL
if let envTmp = ProcessInfo.processInfo.environment["TMPDIR"], !envTmp.isEmpty {
    workBase = URL(fileURLWithPath: envTmp, isDirectory: true)
} else {
    workBase = outDir.deletingLastPathComponent()
}
let workDir = workBase.appendingPathComponent("icon-gen-\(ProcessInfo.processInfo.processIdentifier)", isDirectory: true)
try fm.createDirectory(at: workDir, withIntermediateDirectories: true)
defer { try? fm.removeItem(at: workDir) }

func cjkFont(ofSize size: CGFloat) -> NSFont {
    if let font = NSFont(name: "PingFangTC-Semibold", size: size) {
        return font
    }
    if let font = NSFont(name: "HiraginoSans-W6", size: size) {
        return font
    }
    return NSFont.boldSystemFont(ofSize: size)
}

func makeBitmapContext(pixelSize: Int) -> (CGContext, NSBitmapImageRep) {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: pixelSize,
        pixelsHigh: pixelSize,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    rep.size = NSSize(width: pixelSize, height: pixelSize)
    let ctx = NSGraphicsContext(bitmapImageRep: rep)!
    return (ctx.cgContext, rep)
}

func drawCenteredGlyph(_ glyph: String, fontSize: CGFloat, canvasSize: CGFloat, color: NSColor, clearKnockout: Bool, in cg: CGContext) {
    NSGraphicsContext.saveGraphicsState()
    let nsCtx = NSGraphicsContext(cgContext: cg, flipped: false)
    NSGraphicsContext.current = nsCtx

    let font = cjkFont(ofSize: fontSize)
    let attrs: [NSAttributedString.Key: Any] = [
        .font: font,
        .foregroundColor: color,
    ]
    let attrStr = NSAttributedString(string: glyph, attributes: attrs)
    let line = CTLineCreateWithAttributedString(attrStr)
    let bounds = CTLineGetBoundsWithOptions(line, [.useGlyphPathBounds, .useOpticalBounds])

    let tx = (canvasSize - bounds.width) * 0.5 - bounds.origin.x
    let ty = (canvasSize - bounds.height) * 0.5 - bounds.origin.y

    cg.saveGState()
    if clearKnockout {
        cg.setBlendMode(.clear)
    }
    cg.textMatrix = .identity
    cg.textPosition = CGPoint(x: tx, y: ty)
    CTLineDraw(line, cg)
    cg.restoreGState()

    NSGraphicsContext.restoreGraphicsState()
}

func encodePNG(_ rep: NSBitmapImageRep) throws -> Data {
    guard let data = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "generate_icons", code: 2, userInfo: [NSLocalizedDescriptionKey: "Failed to encode PNG"])
    }
    return data
}

func writePNG(_ rep: NSBitmapImageRep, to url: URL) throws {
    try encodePNG(rep).write(to: url)
}

func appendUInt32BE(_ value: UInt32, to data: inout Data) {
    var be = value.bigEndian
    withUnsafeBytes(of: &be) { data.append(contentsOf: $0) }
}

func buildICNS(chunks: [(tag: String, png: Data)]) -> Data {
    var body = Data()
    for (tag, png) in chunks {
        precondition(tag.utf8.count == 4, "ICNS tag must be 4 ASCII bytes")
        body.append(contentsOf: tag.utf8)
        appendUInt32BE(UInt32(8 + png.count), to: &body)
        body.append(png)
    }
    var out = Data()
    out.append(contentsOf: "icns".utf8)
    appendUInt32BE(UInt32(8 + body.count), to: &out)
    out.append(body)
    return out
}

/// Renders the monochrome template badge matching macOS native Input Source icons:
/// solid black rounded square with a transparent knocked-out "中".
func renderTemplateBadge(pixelSize: Int) -> NSBitmapImageRep {
    let s = CGFloat(pixelSize)
    let scale = s / 16.0
    let (cg, rep) = makeBitmapContext(pixelSize: pixelSize)

    cg.clear(CGRect(x: 0, y: 0, width: s, height: s))

    let inset = 1.0 * scale
    let rect = CGRect(x: inset, y: inset, width: s - inset * 2.0, height: s - inset * 2.0)
    let radius = 3.0 * scale
    let path = CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)

    cg.setFillColor(NSColor.black.cgColor)
    cg.addPath(path)
    cg.fillPath()

    drawCenteredGlyph("中", fontSize: 10.5 * scale, canvasSize: s, color: .black, clearKnockout: true, in: cg)
    return rep
}

/// Renders the full-color app icon (.icns) with a dark slate-indigo squircle and crisp white "中".
func renderAppIcon(pixelSize: Int) -> NSBitmapImageRep {
    let s = CGFloat(pixelSize)
    let (cg, rep) = makeBitmapContext(pixelSize: pixelSize)

    cg.clear(CGRect(x: 0, y: 0, width: s, height: s))

    let inset = s * 0.08
    let rect = CGRect(x: inset, y: inset, width: s - inset * 2.0, height: s - inset * 2.0)
    let radius = rect.width * 0.225
    let path = CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)

    cg.saveGState()
    cg.addPath(path)
    cg.clip()

    let colors = [
        CGColor(srgbRed: 0.12, green: 0.16, blue: 0.28, alpha: 1.0),
        CGColor(srgbRed: 0.22, green: 0.28, blue: 0.48, alpha: 1.0),
    ] as CFArray
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let gradient = CGGradient(colorsSpace: space, colors: colors, locations: [0.0, 1.0])!
    cg.drawLinearGradient(gradient, start: CGPoint(x: 0, y: 0), end: CGPoint(x: 0, y: s), options: [])
    cg.restoreGState()

    cg.saveGState()
    cg.setStrokeColor(CGColor(srgbRed: 1.0, green: 1.0, blue: 1.0, alpha: 0.16))
    cg.setLineWidth(max(1.0, s * 0.015))
    cg.addPath(path)
    cg.strokePath()
    cg.restoreGState()

    drawCenteredGlyph("中", fontSize: s * 0.56, canvasSize: s, color: .white, clearKnockout: false, in: cg)
    return rep
}

func runTool(_ executable: String, arguments: [String]) throws {
    let proc = Process()
    proc.executableURL = URL(fileURLWithPath: executable)
    proc.arguments = arguments
    try proc.run()
    proc.waitUntilExit()
    if proc.terminationStatus != 0 {
        throw NSError(
            domain: "generate_icons",
            code: Int(proc.terminationStatus),
            userInfo: [NSLocalizedDescriptionKey: "\(executable) exited with \(proc.terminationStatus)"]
        )
    }
}

// 1. Multi-resolution template TIFF (16x16 @1x + 32x32 @2x)
let png1x = workDir.appendingPathComponent("ChinglishIcon.png")
let png2x = workDir.appendingPathComponent("ChinglishIcon@2x.png")
try writePNG(renderTemplateBadge(pixelSize: 16), to: png1x)
try writePNG(renderTemplateBadge(pixelSize: 32), to: png2x)

let tiffOut = outDir.appendingPathComponent("ChinglishIcon.tiff")
try runTool("/usr/bin/tiffutil", arguments: ["-cathidpicheck", png1x.path, png2x.path, "-out", tiffOut.path])

// 2. App bundle .icns icon (pure-Swift PNG-in-ICNS container)
var pngCache: [Int: Data] = [:]
for px in [16, 32, 64, 128, 256, 512, 1024] {
    pngCache[px] = try encodePNG(renderAppIcon(pixelSize: px))
}
let icnsEntries: [(String, Int)] = [
    ("icp4", 16),
    ("icp5", 32),
    ("icp6", 64),
    ("ic07", 128),
    ("ic08", 256),
    ("ic09", 512),
    ("ic10", 1024),
    ("ic11", 32),
    ("ic12", 64),
    ("ic13", 256),
    ("ic14", 512),
]
let chunks = icnsEntries.map { (tag, px) in (tag: tag, png: pngCache[px]!) }
let icnsOut = outDir.appendingPathComponent("ChinglishIcon.icns")
try buildICNS(chunks: chunks).write(to: icnsOut)
