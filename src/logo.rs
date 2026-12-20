//! The logo the user picked, drawn for the Dock, the menu bar and Titan's own windows.

use crate::settings::{self, Store};
use objc2::{rc::autoreleasepool, rc::Retained, AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSBezierPath, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSGradient,
    NSGraphicsContext, NSImage, NSImageInterpolation,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize};
use tauri::{image::Image, AppHandle, Manager};

pub const CUSTOM: &str = "custom";
/// id, name, picture. The first is the app icon and what a new user gets.
pub const BUILT_IN: [(&str, &str, &[u8]); 2] = [
    ("rocket-blue", "Blue rocket", include_bytes!("../assets/rocket-blue.png")),
    ("rocket-purple", "Purple rocket", include_bytes!("../assets/rocket-purple.png")),
];
/// What an uploaded logo may be. The page checks the first two as well, to answer faster.
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;

fn square(side: f64, inset: f64) -> NSRect {
    NSRect::new(NSPoint::new(inset, inset), NSSize::new(side - 2.0 * inset, side - 2.0 * inset))
}

fn draw(px: isize, paint: impl FnOnce(f64)) -> Option<Retained<NSBitmapImageRep>> {
    unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), px, px, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )?;
        let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&ctx));
        ctx.setImageInterpolation(NSImageInterpolation::High);
        paint(px as f64);
        NSGraphicsContext::restoreGraphicsState_class();
        Some(rep)
    }
}

fn png(rep: &NSBitmapImageRep) -> Option<Vec<u8>> {
    unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.map(|d| d.to_vec())
}

fn decode(bytes: &[u8]) -> Option<Retained<NSImage>> {
    let img = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))?;
    let s = img.size();
    (img.isValid() && s.width > 0.0 && s.height > 0.0).then_some(img)
}

/// Width and height from the start of a PNG file. None for anything that is not a PNG, whatever its name.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    (bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)? == b"IHDR").then_some((number(16)?, number(20)?))
}

/// Turns an uploaded PNG into a square 512 px one, keeping its proportions.
pub fn normalise(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = png_size(bytes).ok_or("Choose a PNG picture.")?;
    if bytes.len() > MAX_BYTES {
        return Err("That picture is too large. Choose a PNG under 2 MB.".into());
    }
    if w.max(h) > MAX_SIDE {
        return Err(format!("That picture is {w} by {h} pixels. Choose one up to {MAX_SIDE} by {MAX_SIDE}."));
    }
    autoreleasepool(|_| {
        let img = decode(bytes)?;
        let size = img.size();
        let rep = draw(512, |s| {
            let k = s / size.width.max(size.height);
            let (w, h) = (size.width * k, size.height * k);
            img.drawInRect(NSRect::new(NSPoint::new((s - w) / 2.0, (s - h) / 2.0), NSSize::new(w, h)));
        })?;
        png(&rep)
    })
    .ok_or_else(|| "Titan could not read that file as a picture.".into())
}

/// True when the art already reaches all four sides, so it needs no tile behind it.
fn fills(rep: &NSBitmapImageRep) -> bool {
    let (w, h) = (rep.pixelsWide(), rep.pixelsHigh());
    [(w / 2, 4), (w / 2, h - 5), (4, h / 2), (w - 5, h / 2)]
        .iter()
        .all(|&(x, y)| rep.colorAtX_y(x, y).is_some_and(|c| c.alphaComponent() > 0.9))
}

/// `art` on a rounded tile. `margin` is the empty edge, as a share of the side.
fn tile(art: &[u8], px: isize, margin: f64) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let img = decode(art)?;
        let full = fills(&*NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(art))?.downcast::<NSBitmapImageRep>().ok()?);
        let rep = draw(px, |s| {
            let r = square(s, s * margin);
            let corner = r.size.width * 185.0 / 824.0;
            let shape = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, corner, corner);
            if full {
                shape.addClip();
                img.drawInRect(r);
            } else {
                let top = NSColor::colorWithDeviceRed_green_blue_alpha(1.0, 1.0, 1.0, 1.0);
                let low = NSColor::colorWithDeviceRed_green_blue_alpha(0.863, 0.863, 0.984, 1.0);
                if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &top, &low) {
                    g.drawInBezierPath_angle(&shape, -90.0);
                }
                img.drawInRect(square(s, s * margin + r.size.width * 0.15));
            }
        })?;
        png(&rep)
    })
}

/// How a logo looks inside Titan's windows.
pub fn mark(art: &[u8]) -> Option<Vec<u8>> {
    tile(art, 160, 0.0)
}

pub fn menu_bar(art: &[u8]) -> Option<Vec<u8>> {
    let full = autoreleasepool(|_| NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(art)).map(|r| r.downcast::<NSBitmapImageRep>().is_ok_and(|r| fills(&r))))?;
    if full {
        return tile(art, 44, 0.04);
    }
    autoreleasepool(|_| {
        let img = decode(art)?;
        let rep = draw(44, |s| img.drawInRect(square(s, 1.0)))?;
        png(&rep)
    })
}

fn custom_path(store: &Store) -> std::path::PathBuf {
    store.dir.join("logo.png")
}

pub fn custom(store: &Store) -> Option<Vec<u8>> {
    std::fs::read(custom_path(store)).ok()
}

/// The saved logo, or the original if an uploaded one has gone missing.
pub fn current(store: &Store) -> (String, Vec<u8>) {
    let id = store.get().logo;
    if id == CUSTOM {
        if let Some(art) = custom(store).filter(|a| decode(a).is_some()) {
            return (id, art);
        }
    }
    let b = BUILT_IN.iter().find(|b| b.0 == id).unwrap_or(&BUILT_IN[0]);
    (b.0.into(), b.2.to_vec())
}

/// Saves the choice. `upload` is a new picture from `normalise`.
pub fn choose(store: &Store, id: &str, upload: Option<Vec<u8>>) -> Result<(), String> {
    if id == CUSTOM {
        match upload {
            Some(art) => settings::write(&custom_path(store), &art).map_err(|e| format!("Titan could not save that: {e}"))?,
            None if custom(store).is_some() => {}
            None => return Err("Upload a picture first.".into()),
        }
    } else if !BUILT_IN.iter().any(|b| b.0 == id) {
        return Err("Titan does not know that logo.".into());
    }
    store.set(|s| s.logo = id.into())
}

/// Puts the saved logo in the Dock and menu bar. Call on the main thread.
pub fn apply(app: &AppHandle) {
    let (id, art) = current(&app.state::<Store>());
    if let Some(tray) = app.tray_by_id("titan") {
        if let Some(i) = menu_bar(&art).and_then(|p| Image::from_bytes(&p).ok()) {
            if let Err(e) = tray.set_icon(Some(i)) {
                eprintln!("could not change the menu bar icon: {e}");
            }
        }
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    autoreleasepool(|_| {
        // Apple's icon grid leaves 100 of 1024 points empty on each side.
        let drawn = if id == BUILT_IN[0].0 { Some(include_bytes!("../icons/icon.png").to_vec()) } else { tile(&art, 512, 100.0 / 1024.0) };
        let Some(icon) = drawn.and_then(|p| decode(&p)) else { return };
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&icon)) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A red picture, twice as wide as it is high.
    fn wide() -> Vec<u8> {
        autoreleasepool(|_| unsafe {
            let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), 200, 100, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
            ).unwrap();
            let red = NSColor::colorWithDeviceRed_green_blue_alpha(1.0, 0.0, 0.0, 1.0);
            (0..200).for_each(|x| (0..100).for_each(|y| rep.setColor_atX_y(&red, x, y)));
            png(&rep).unwrap()
        })
    }

    fn alpha(png: &[u8], x: isize, y: isize) -> f64 {
        let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(png)).unwrap().downcast::<NSBitmapImageRep>().unwrap();
        rep.colorAtX_y(x, y).unwrap().alphaComponent()
    }

    #[test]
    fn built_in_logos_draw_everywhere() {
        for (id, _, art) in BUILT_IN {
            let m = mark(art).unwrap();
            assert!(alpha(&m, 80, 80) > 0.9 && alpha(&m, 0, 0) < 0.1, "{id}: solid middle, round corners");
            assert!(menu_bar(art).is_some(), "{id}");
        }
    }

    #[test]
    fn uploads_keep_their_proportions() {
        let art = normalise(&wide()).unwrap();
        assert!(alpha(&art, 256, 256) > 0.9, "drawn in the middle");
        assert!(alpha(&art, 256, 20) < 0.1, "a wide picture is not stretched");
    }

    #[test]
    fn uploads_must_be_small_png_files() {
        let says = |b: &[u8]| normalise(b).unwrap_err();
        let png = wide();
        for other in [&b""[..], b"not a picture", b"<svg xmlns='http://www.w3.org/2000/svg'/>", b"\xff\xd8\xff\xe0 a jpeg", &png[..12]] {
            assert_eq!(says(other), "Choose a PNG picture.");
        }
        let mut heavy = png.clone();
        heavy.resize(MAX_BYTES, 0);
        assert!(normalise(&heavy).is_ok(), "exactly 2 MB is fine");
        heavy.push(0);
        assert!(says(&heavy).contains("under 2 MB"));
        let mut huge = png.clone();
        huge[16..20].copy_from_slice(&5000u32.to_be_bytes());
        assert!(says(&huge).contains("5000 by 100"));
        assert!(normalise(&png[..60]).is_err(), "a damaged file");
    }

    #[test]
    fn choosing_saves_and_survives_a_missing_file() {
        let dir = std::env::temp_dir().join(format!("titan-logo-{}", std::process::id()));
        let store = Store::at(dir.clone());
        assert_eq!(current(&store).0, "rocket-blue");
        assert!(choose(&store, CUSTOM, None).is_err(), "nothing uploaded yet");
        assert!(choose(&store, "../x", None).is_err());
        choose(&store, "rocket-purple", None).unwrap();
        assert_eq!(current(&store).0, "rocket-purple");
        store.set(|s| s.logo = "gears".into()).unwrap();
        assert_eq!(current(&store).0, "rocket-blue", "a logo Titan no longer has");
        choose(&store, CUSTOM, Some(normalise(&wide()).unwrap())).unwrap();
        assert_eq!(current(&Store::at(dir.clone())).0, CUSTOM);
        std::fs::remove_file(dir.join("logo.png")).unwrap();
        assert_eq!(current(&store).0, "rocket-blue");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
