// Draws the TinyWord app icon. Usage: swift make_icon.swift out.png
import AppKit

let size: CGFloat = 1024
let out = CommandLine.arguments[1]

let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size), pixelsHigh: Int(size),
                           bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                           colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
let ctx = NSGraphicsContext.current!.cgContext

func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: a)
}

// macOS icon grid: 824×824 body, centered, corner radius ≈ 185.
let body = NSRect(x: 100, y: 100, width: 824, height: 824)
let squircle = NSBezierPath(roundedRect: body, xRadius: 185, yRadius: 185)

// Drop shadow under the body.
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: rgb(0, 0, 0, 0.35).cgColor)
rgb(37, 99, 235).setFill()
squircle.fill()
ctx.restoreGState()

// Blue gradient background.
NSGradient(starting: rgb(59, 130, 246), ending: rgb(30, 64, 175))!.draw(in: squircle, angle: -90)

// White page with a folded top-right corner.
let page = NSRect(x: 262, y: 190, width: 500, height: 640)
let fold: CGFloat = 120
let pagePath = NSBezierPath()
pagePath.move(to: NSPoint(x: page.minX + 28, y: page.minY))
pagePath.line(to: NSPoint(x: page.maxX - 28, y: page.minY))
pagePath.curve(to: NSPoint(x: page.maxX, y: page.minY + 28),
               controlPoint1: NSPoint(x: page.maxX - 12, y: page.minY), controlPoint2: NSPoint(x: page.maxX, y: page.minY + 12))
pagePath.line(to: NSPoint(x: page.maxX, y: page.maxY - fold))
pagePath.line(to: NSPoint(x: page.maxX - fold, y: page.maxY))
pagePath.line(to: NSPoint(x: page.minX + 28, y: page.maxY))
pagePath.curve(to: NSPoint(x: page.minX, y: page.maxY - 28),
               controlPoint1: NSPoint(x: page.minX + 12, y: page.maxY), controlPoint2: NSPoint(x: page.minX, y: page.maxY - 12))
pagePath.line(to: NSPoint(x: page.minX, y: page.minY + 28))
pagePath.curve(to: NSPoint(x: page.minX + 28, y: page.minY),
               controlPoint1: NSPoint(x: page.minX, y: page.minY + 12), controlPoint2: NSPoint(x: page.minX + 12, y: page.minY))
pagePath.close()

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -10), blur: 24, color: rgb(10, 25, 80, 0.45).cgColor)
rgb(255, 255, 255).setFill()
pagePath.fill()
ctx.restoreGState()

// The folded corner flap.
let flap = NSBezierPath()
flap.move(to: NSPoint(x: page.maxX - fold, y: page.maxY))
flap.line(to: NSPoint(x: page.maxX - fold + 14, y: page.maxY - fold + 14))
flap.curve(to: NSPoint(x: page.maxX - fold + 34, y: page.maxY - fold),
           controlPoint1: NSPoint(x: page.maxX - fold + 16, y: page.maxY - fold + 4), controlPoint2: NSPoint(x: page.maxX - fold + 24, y: page.maxY - fold))
flap.line(to: NSPoint(x: page.maxX, y: page.maxY - fold))
flap.close()
NSGradient(starting: rgb(226, 232, 240), ending: rgb(203, 213, 225))!.draw(in: flap, angle: -45)

// Big serif "Aa" — the app is about large, readable text.
let font = NSFont(name: "Georgia-Bold", size: 300) ?? NSFont.boldSystemFont(ofSize: 300)
let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: rgb(30, 58, 138)]
let text = NSAttributedString(string: "Aa", attributes: attrs)
let ts = text.size()
text.draw(at: NSPoint(x: page.midX - ts.width / 2 - 10, y: 455))

// Text lines below.
rgb(148, 163, 184).setFill()
let lineX = page.minX + 70
for (i, w) in [360.0, 330.0, 360.0, 230.0].enumerated() {
    let y = 400 - CGFloat(i) * 52
    NSBezierPath(roundedRect: NSRect(x: lineX, y: y, width: CGFloat(w), height: 22), xRadius: 11, yRadius: 11).fill()
}

NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
