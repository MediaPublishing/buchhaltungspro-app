// Zeichnet die kleinen JPG-Dateien für logo.rs. Alle Bilder sind erfunden, Ort und Kamera auch.
// Aufruf auf einem Mac: swiftc bilder.swift -o /tmp/bilder && /tmp/bilder <Zielordner>
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let ziel = URL(fileURLWithPath: CommandLine.arguments[1])

/// 96 mal 64 Punkte: oben links rot, oben rechts grün, unten links blau, unten rechts weiß
func bild(_ raum: CGColorSpace, _ info: CGImageAlphaInfo) -> CGImage {
    let c = CGContext(data: nil, width: 96, height: 64, bitsPerComponent: 8, bytesPerRow: 0, space: raum, bitmapInfo: info.rawValue)!
    let farben: [(CGFloat, CGFloat, CGFloat, CGFloat, CGFloat)] = [(0, 32, 1, 0, 0), (48, 32, 0, 1, 0), (0, 0, 0, 0, 1), (48, 0, 1, 1, 1)]
    for (x, y, r, g, b) in farben {
        c.setFillColor(red: r, green: g, blue: b, alpha: 1)
        c.fill(CGRect(x: x, y: y, width: 48, height: 32))
    }
    return c.makeImage()!
}

func schreibe(_ name: String, _ b: CGImage, _ mehr: [CFString: Any] = [:]) {
    let d = CGImageDestinationCreateWithURL(ziel.appendingPathComponent(name) as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
    var p: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.95]
    p.merge(mehr) { $1 }
    CGImageDestinationAddImage(d, b, p as CFDictionary)
    precondition(CGImageDestinationFinalize(d))
}

let rgb = bild(CGColorSpace(name: CGColorSpace.sRGB)!, .noneSkipLast)
schreibe("foto.jpg", rgb, [
    kCGImagePropertyOrientation: 6,
    kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFMake: "Erfundene Kamera", kCGImagePropertyTIFFModel: "Modell Probe"],
    kCGImagePropertyGPSDictionary: [kCGImagePropertyGPSLatitude: 47.5, kCGImagePropertyGPSLatitudeRef: "N", kCGImagePropertyGPSLongitude: 8.5, kCGImagePropertyGPSLongitudeRef: "E"],
])
schreibe("progressiv.jpg", rgb, [kCGImagePropertyJFIFDictionary: [kCGImagePropertyJFIFIsProgressive: true]])
schreibe("grau.jpg", bild(CGColorSpace(name: CGColorSpace.genericGrayGamma2_2)!, .none))
schreibe("cmyk.jpg", bild(CGColorSpace(name: CGColorSpace.genericCMYK)!, .none))
