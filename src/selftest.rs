//! Test builds only (`cargo run --release --features selftest`). Follows the steps in the file named by
//! TITAN_STEPS: `window <tab> wait-ms <tab> picture-name or - <tab> javascript`, saving pictures of
//! Titan's own pages next to it.

use block2::RcBlock;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{NSDictionary, NSError};
use objc2_web_kit::WKWebView;
use std::{sync::mpsc, thread, time::Duration};
use tauri::{AppHandle, Manager};

fn act(app: &AppHandle, label: &str, js: &str) -> String {
    match js {
        "@icons" => {
            // `label` is the file name here: what the Dock shows now, and the menu bar picture.
            let dir = std::path::PathBuf::from(std::env::var("TITAN_STEPS").unwrap()).parent().unwrap().to_path_buf();
            let (id, art) = crate::logo::current(&app.state::<crate::settings::Store>());
            let _ = std::fs::write(dir.join(format!("{label}-menubar.png")), crate::logo::menu_bar(&art).unwrap_or_default());
            let to = dir.join(format!("{label}-dock.png"));
            let _ = app.run_on_main_thread(move || {
                let mtm = objc2::MainThreadMarker::new().unwrap();
                let img = objc2_app_kit::NSApplication::sharedApplication(mtm).applicationIconImage();
                let rep = img.and_then(|i| i.TIFFRepresentation()).and_then(|d| NSBitmapImageRep::imageRepWithData(&d));
                let png = rep.and_then(|r| unsafe { r.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) });
                let _ = std::fs::write(to, png.map(|p| p.to_vec()).unwrap_or_default());
            });
            return id;
        }
        "@about" => {
            // Opens "About Titan" through the real menu, then draws that window. `label` is the file name.
            let to = std::path::PathBuf::from(std::env::var("TITAN_STEPS").unwrap()).with_file_name(format!("{label}.png"));
            let (tx, rx) = mpsc::channel();
            let a = app.clone();
            let _ = app.run_on_main_thread(move || unsafe {
                use objc2::{msg_send, rc::Retained, runtime::AnyObject};
                let ns = objc2_app_kit::NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
                let bar: Retained<AnyObject> = msg_send![&ns, mainMenu];
                let item: Retained<AnyObject> = msg_send![&bar, itemAtIndex: 0isize];
                let menu: Retained<AnyObject> = msg_send![&item, submenu];
                let first: Retained<AnyObject> = msg_send![&menu, itemAtIndex: 0isize];
                let title: Retained<objc2_foundation::NSString> = msg_send![&first, title];
                let _: () = msg_send![&menu, performActionForItemAtIndex: 0isize];
                let _ = tx.send(title.to_string());
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(900));
                    let _ = a.run_on_main_thread(move || {
                        let ns = objc2_app_kit::NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
                        let all: Retained<AnyObject> = msg_send![&ns, windows];
                        let n: usize = msg_send![&all, count];
                        for i in 0..n {
                            let w: Retained<AnyObject> = msg_send![&all, objectAtIndex: i];
                            let panel: bool = msg_send![&w, isKindOfClass: objc2::class!(NSPanel)];
                            let shown: bool = msg_send![&w, isVisible];
                            if !panel || !shown { continue; }
                            let view: Retained<AnyObject> = msg_send![&w, contentView];
                            let r: objc2_foundation::NSRect = msg_send![&view, bounds];
                            let rep: Option<Retained<NSBitmapImageRep>> = msg_send![&view, bitmapImageRepForCachingDisplayInRect: r];
                            let Some(rep) = rep else { continue };
                            let _: () = msg_send![&view, cacheDisplayInRect: r, toBitmapImageRep: &*rep];
                            let png = rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new());
                            let _ = std::fs::write(&to, png.map(|p| p.to_vec()).unwrap_or_default());
                            let _: () = msg_send![&w, close];
                        }
                    });
                });
            });
            return rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default();
        }
        "@top" => {
            return format!("{:?}", app.get_webview_window(label).map(|w| w.set_always_on_top(true)));
        }
        "@popover" => {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                let rect = a.tray_by_id("titan").and_then(|t| t.rect().ok().flatten());
                match rect {
                    Some(r) => crate::windows::toggle_popover(&a, r),
                    None => eprintln!("no tray position"),
                }
            });
            return "toggled".into();
        }
        "@reopen" => {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || crate::windows::open_main(&a));
            return "reopened".into();
        }
        "@close" => {
            let _ = app.get_webview_window(label).map(|w| w.close());
            return "closed".into();
        }
        "@where" => {
            let Some(w) = app.get_webview_window(label) else { return "no window".into() };
            return format!("shown {} visible {:?} at {:?} size {:?}", crate::windows::is_shown(&w), w.is_visible(), w.outer_position(), w.outer_size());
        }
        _ => {}
    }
    let Some(w) = app.get_webview_window(label) else { return "no window".into() };
    let (tx, rx) = mpsc::channel();
    let _ = w.eval_with_callback(js, move |r| drop(tx.send(r)));
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| "no answer".into())
}

fn picture(app: &AppHandle, label: &str, path: String) {
    let Some(w) = app.get_webview_window(label) else { return };
    let (tx, rx) = mpsc::channel();
    let _ = w.with_webview(move |v| unsafe {
        let view = &*(v.inner() as *const WKWebView);
        let done = RcBlock::new(move |img: *mut NSImage, _: *mut NSError| {
            if let Some(rep) = img.as_ref().and_then(|i| i.TIFFRepresentation()).and_then(|d| NSBitmapImageRep::imageRepWithData(&d)) {
                if let Some(png) = rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) {
                    let _ = std::fs::write(&path, png.to_vec());
                }
            }
            let _ = tx.send(());
        });
        view.takeSnapshotWithConfiguration_completionHandler(None, &done);
    });
    let _ = rx.recv_timeout(Duration::from_secs(4));
}

pub fn run(app: AppHandle) {
    let Ok(file) = std::env::var("TITAN_STEPS") else { return };
    let dir = std::path::Path::new(&file).parent().unwrap().to_path_buf();
    let steps = std::fs::read_to_string(&file).unwrap();
    thread::spawn(move || {
        for line in steps.lines().filter(|l| !l.trim().is_empty()) {
            let p: Vec<&str> = line.splitn(4, '\t').collect();
            let out = act(&app, p[0], p[3]);
            println!("{} {} => {out}", p[0], p[2]);
            thread::sleep(Duration::from_millis(p[1].parse().unwrap()));
            if p[2] != "-" {
                picture(&app, p[0], dir.join(format!("{}.png", p[2])).to_string_lossy().into());
            }
        }
        app.exit(0);
    });
}
