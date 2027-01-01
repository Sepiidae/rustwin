// Draws rustwin's app icons as 1024×1024 PNGs with Core Graphics.
//   swift scripts/icons/draw.swift OUT_DIR
// scripts/make-icons.sh turns them into .icns (macOS) and .ico (Windows).
import AppKit

let size: CGFloat = 1024

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
            green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255, alpha: alpha)
}

func gradient(_ ctx: CGContext, _ path: CGPath, _ top: CGColor, _ bottom: CGColor,
              from: CGFloat = size, to: CGFloat = 0) {
    ctx.saveGState()
    ctx.addPath(path)
    ctx.clip()
    let g = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
                       colors: [top, bottom] as CFArray, locations: [0, 1])!
    ctx.drawLinearGradient(g, start: CGPoint(x: 0, y: from), end: CGPoint(x: 0, y: to), options: [])
    ctx.restoreGState()
}

/// The macOS app-icon tile: an 824 pt rounded square centred on the canvas,
/// with a soft drop shadow.
func tile(_ ctx: CGContext, top: CGColor, bottom: CGColor) -> CGPath {
    let inset: CGFloat = 100
    let rect = CGRect(x: inset, y: inset, width: size - 2 * inset, height: size - 2 * inset)
    let path = CGPath(roundedRect: rect, cornerWidth: 185, cornerHeight: 185, transform: nil)
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: color(0x000000, 0.35))
    ctx.addPath(path)
    ctx.setFillColor(bottom)
    ctx.fillPath()
    ctx.restoreGState()
    gradient(ctx, path, top, bottom, from: rect.maxY, to: rect.minY)
    return path
}

/// A glassy highlight over the top half of `clip`, like Windows 7's orb.
func gloss(_ ctx: CGContext, _ clip: CGPath, alpha: CGFloat) {
    ctx.saveGState()
    ctx.addPath(clip)
    ctx.clip()
    let shine = CGPath(ellipseIn: CGRect(x: 40, y: 560, width: size - 80, height: 620), transform: nil)
    gradient(ctx, shine, color(0xffffff, alpha), color(0xffffff, 0.02), from: 1000, to: 560)
    ctx.restoreGState()
}

func render(_ name: String, to dir: String, _ draw: (CGContext) -> Void) {
    let ctx = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8,
                        bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(ctx)
    let rep = NSBitmapImageRep(cgImage: ctx.makeImage()!)
    let png = rep.representation(using: .png, properties: [:])!
    try! png.write(to: URL(fileURLWithPath: "\(dir)/\(name).png"))
}

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "."

// Start menu: the Start button's 3×3 dots on a glossy blue tile.
render("startmenu", to: out) { ctx in
    let t = tile(ctx, top: color(0x3D8BEA), bottom: color(0x0B2F78))
    // Dots, with a faint glow.
    let dot: CGFloat = 132, gap: CGFloat = 70
    let span = 3 * dot + 2 * gap
    let origin = (size - span) / 2
    ctx.saveGState()
    ctx.setShadow(offset: .zero, blur: 30, color: color(0x9FD0FF, 0.8))
    ctx.setFillColor(color(0xffffff))
    for row in 0..<3 {
        for col in 0..<3 {
            let r = CGRect(x: origin + CGFloat(col) * (dot + gap),
                           y: origin + CGFloat(row) * (dot + gap), width: dot, height: dot)
            ctx.addPath(CGPath(roundedRect: r, cornerWidth: 34, cornerHeight: 34, transform: nil))
        }
    }
    ctx.fillPath()
    ctx.restoreGState()
    gloss(ctx, t, alpha: 0.38)
}

// Explorer: a manila folder on a sky-blue tile.
render("explorer", to: out) { ctx in
    let t = tile(ctx, top: color(0x7CC4F8), bottom: color(0x1F6FC9))
    // Back of the folder, with its tab.
    let back = CGMutablePath()
    back.move(to: CGPoint(x: 230, y: 300))
    back.addLine(to: CGPoint(x: 230, y: 700))
    back.addArc(tangent1End: CGPoint(x: 230, y: 740), tangent2End: CGPoint(x: 270, y: 740), radius: 34)
    back.addLine(to: CGPoint(x: 420, y: 740))
    back.addLine(to: CGPoint(x: 470, y: 690))
    back.addLine(to: CGPoint(x: 760, y: 690))
    back.addArc(tangent1End: CGPoint(x: 794, y: 690), tangent2End: CGPoint(x: 794, y: 650), radius: 34)
    back.addLine(to: CGPoint(x: 794, y: 300))
    back.closeSubpath()
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -14), blur: 26, color: color(0x0A2A5A, 0.45))
    ctx.addPath(back)
    ctx.setFillColor(color(0xE39B2D))
    ctx.fillPath()
    ctx.restoreGState()
    // A sheet of paper peeking out.
    let paper = CGPath(roundedRect: CGRect(x: 280, y: 380, width: 464, height: 300),
                       cornerWidth: 18, cornerHeight: 18, transform: nil)
    ctx.addPath(paper)
    ctx.setFillColor(color(0xFBFDFF))
    ctx.fillPath()
    // Front of the folder.
    let front = CGPath(roundedRect: CGRect(x: 210, y: 270, width: 604, height: 340),
                       cornerWidth: 38, cornerHeight: 38, transform: nil)
    gradient(ctx, front, color(0xFFDE7A), color(0xF2AE36), from: 610, to: 270)
    // Highlight along the front's top edge.
    ctx.addPath(CGPath(roundedRect: CGRect(x: 236, y: 582, width: 552, height: 10),
                       cornerWidth: 5, cornerHeight: 5, transform: nil))
    ctx.setFillColor(color(0xffffff, 0.55))
    ctx.fillPath()
    gloss(ctx, t, alpha: 0.22)
}

// Task Manager: a green CPU graph on a black screen, on a slate tile.
render("taskmgr", to: out) { ctx in
    let t = tile(ctx, top: color(0x5B6B82), bottom: color(0x1C2533))
    // The screen, with a thin bezel.
    let screen = CGRect(x: 210, y: 250, width: 604, height: 524)
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -10), blur: 22, color: color(0x000000, 0.5))
    ctx.addPath(CGPath(roundedRect: screen.insetBy(dx: -14, dy: -14),
                       cornerWidth: 44, cornerHeight: 44, transform: nil))
    ctx.setFillColor(color(0xC9D3DF))
    ctx.fillPath()
    ctx.restoreGState()
    let glass = CGPath(roundedRect: screen, cornerWidth: 30, cornerHeight: 30, transform: nil)
    ctx.addPath(glass)
    ctx.setFillColor(color(0x000000))
    ctx.fillPath()
    ctx.saveGState()
    ctx.addPath(glass)
    ctx.clip()
    // Grid.
    ctx.setStrokeColor(color(0x008040))
    ctx.setLineWidth(6)
    var x = screen.minX + 60
    while x < screen.maxX { ctx.move(to: CGPoint(x: x, y: screen.minY)); ctx.addLine(to: CGPoint(x: x, y: screen.maxY)); x += 100 }
    var y = screen.minY + 52
    while y < screen.maxY { ctx.move(to: CGPoint(x: screen.minX, y: y)); ctx.addLine(to: CGPoint(x: screen.maxX, y: y)); y += 100 }
    ctx.strokePath()
    // The CPU line, with a filled area beneath.
    let ys: [CGFloat] = [0.22, 0.30, 0.26, 0.48, 0.40, 0.72, 0.55, 0.62, 0.38, 0.50, 0.80, 0.58]
    let line = CGMutablePath()
    for (i, v) in ys.enumerated() {
        let p = CGPoint(x: screen.minX + CGFloat(i) * screen.width / CGFloat(ys.count - 1),
                        y: screen.minY + 30 + v * (screen.height - 80))
        if i == 0 { line.move(to: p) } else { line.addLine(to: p) }
    }
    let area = line.mutableCopy()!
    area.addLine(to: CGPoint(x: screen.maxX, y: screen.minY))
    area.addLine(to: CGPoint(x: screen.minX, y: screen.minY))
    area.closeSubpath()
    ctx.addPath(area)
    ctx.setFillColor(color(0x00FF00, 0.22))
    ctx.fillPath()
    ctx.setShadow(offset: .zero, blur: 24, color: color(0x00FF00, 0.9))
    ctx.addPath(line)
    ctx.setStrokeColor(color(0x39FF4A))
    ctx.setLineWidth(22)
    ctx.setLineJoin(.round)
    ctx.setLineCap(.round)
    ctx.strokePath()
    ctx.restoreGState()
    gloss(ctx, t, alpha: 0.18)
}

// Disk Usage: a two-ring sunburst on a deep teal tile.
render("diskusage", to: out) { ctx in
    let t = tile(ctx, top: color(0x2E8C9A), bottom: color(0x0F3B47))
    let c = CGPoint(x: size / 2, y: size / 2 - 6)
    // Angles clockwise from the top, as fractions of a turn.
    func arc(_ r0: CGFloat, _ r1: CGFloat, _ a0: CGFloat, _ a1: CGFloat, _ fill: CGColor) {
        let toCG = { (a: CGFloat) in CGFloat.pi / 2 - a * 2 * CGFloat.pi }
        let p = CGMutablePath()
        p.addArc(center: c, radius: r1, startAngle: toCG(a0), endAngle: toCG(a1), clockwise: true)
        p.addArc(center: c, radius: r0, startAngle: toCG(a1), endAngle: toCG(a0), clockwise: false)
        p.closeSubpath()
        ctx.addPath(p)
        ctx.setFillColor(fill)
        ctx.fillPath()
        ctx.addPath(p)
        ctx.setStrokeColor(color(0xFFFFFF))
        ctx.setLineWidth(8)
        ctx.strokePath()
    }
    // White backing disc with a shadow.
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -10), blur: 24, color: color(0x000000, 0.45))
    ctx.addEllipse(in: CGRect(x: c.x - 330, y: c.y - 330, width: 660, height: 660))
    ctx.setFillColor(color(0xFFFFFF))
    ctx.fillPath()
    ctx.restoreGState()
    let inner: [(CGFloat, CGFloat, UInt32)] = [
        (0.00, 0.42, 0xC0392B), (0.42, 0.66, 0x2E9E44), (0.66, 0.84, 0x3D5AFE), (0.84, 1.00, 0xF1C40F),
    ]
    for (a0, a1, col) in inner { arc(120, 215, a0, a1, color(col)) }
    let outer: [(CGFloat, CGFloat, UInt32)] = [
        (0.00, 0.20, 0xE06655), (0.20, 0.33, 0xE88A7C), (0.33, 0.42, 0xF0ADA3),
        (0.42, 0.55, 0x5CC46E), (0.55, 0.63, 0x8BD897),
        (0.66, 0.78, 0x7489FF), (0.78, 0.84, 0xA4B2FF),
        (0.84, 0.93, 0xF5D650),
    ]
    for (a0, a1, col) in outer { arc(215, 310, a0, a1, color(col)) }
    // The hole, showing the total.
    ctx.addEllipse(in: CGRect(x: c.x - 112, y: c.y - 112, width: 224, height: 224))
    ctx.setFillColor(color(0x6E7091))
    ctx.fillPath()
    gloss(ctx, t, alpha: 0.18)
}

// Taskbar: a Windows 7-style bar (orb and two window buttons) along the
// bottom of a blue desktop tile.
render("taskbar", to: out) { ctx in
    let t = tile(ctx, top: color(0x4FA3EC), bottom: color(0x0F3F8C))
    // A window floating on the desktop.
    let win = CGRect(x: 250, y: 430, width: 524, height: 330)
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 26, color: color(0x06204A, 0.5))
    ctx.addPath(CGPath(roundedRect: win, cornerWidth: 26, cornerHeight: 26, transform: nil))
    ctx.setFillColor(color(0xF4F8FD))
    ctx.fillPath()
    ctx.restoreGState()
    let title = CGPath(roundedRect: CGRect(x: win.minX, y: win.maxY - 70, width: win.width, height: 70),
                       cornerWidth: 26, cornerHeight: 26, transform: nil)
    gradient(ctx, title, color(0x9BD0FA), color(0x5FA6E6), from: win.maxY, to: win.maxY - 70)
    // The bar, clipped to the tile's rounded bottom.
    ctx.saveGState()
    ctx.addPath(t)
    ctx.clip()
    let bar = CGPath(rect: CGRect(x: 0, y: 100, width: size, height: 210), transform: nil)
    gradient(ctx, bar, color(0x24456F, 0.97), color(0x081528, 0.98), from: 310, to: 100)
    ctx.setFillColor(color(0xA9D2F5, 0.6))
    ctx.fill(CGRect(x: 0, y: 306, width: size, height: 5))
    ctx.restoreGState()
    // Start orb.
    let orb = CGRect(x: 160, y: 140, width: 130, height: 130)
    ctx.saveGState()
    ctx.setShadow(offset: .zero, blur: 26, color: color(0x7CC8FF, 0.9))
    gradient(ctx, CGPath(ellipseIn: orb, transform: nil), color(0x4BA2F0), color(0x154E9E),
             from: orb.maxY, to: orb.minY)
    ctx.restoreGState()
    ctx.setFillColor(color(0xffffff))
    for row in 0..<3 {
        for col in 0..<3 {
            ctx.fillEllipse(in: CGRect(x: orb.midX - 44 + CGFloat(col) * 34,
                                       y: orb.midY - 44 + CGFloat(row) * 34, width: 20, height: 20))
        }
    }
    // Window buttons: the active one lit.
    let active = CGPath(roundedRect: CGRect(x: 330, y: 140, width: 220, height: 130),
                        cornerWidth: 18, cornerHeight: 18, transform: nil)
    gradient(ctx, active, color(0xA6D3FF, 0.75), color(0x4F8FDA, 0.6), from: 270, to: 140)
    ctx.addPath(active)
    ctx.setStrokeColor(color(0xCFE7FF, 0.9))
    ctx.setLineWidth(5)
    ctx.strokePath()
    ctx.addPath(CGPath(roundedRect: CGRect(x: 580, y: 140, width: 220, height: 130),
                       cornerWidth: 18, cornerHeight: 18, transform: nil))
    ctx.setStrokeColor(color(0xCFE7FF, 0.35))
    ctx.strokePath()
    for x in [370, 620] as [CGFloat] {
        ctx.addPath(CGPath(roundedRect: CGRect(x: x, y: 180, width: 50, height: 50),
                           cornerWidth: 10, cornerHeight: 10, transform: nil))
        ctx.setFillColor(color(0xF2C14E))
        ctx.fillPath()
    }
    gloss(ctx, t, alpha: 0.18)
}
