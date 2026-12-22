//! The window that holds the menu bar panel. macOS keeps ordinary windows off a full screen app's space;
//! only a panel that opens without making its own app active may appear there. Tauri cannot make one, so
//! Titan moves the page out of Tauri's window and into this. Everything here runs on the main thread.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSPanel, NSResponder, NSScreen, NSStatusWindowLevel, NSView, NSWindow, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, WebviewWindow};

thread_local! {
    static PANEL: RefCell<Option<(Retained<Panel>, AppHandle)>> = const { RefCell::new(None) };
    static CLICKS: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}
static OPEN: AtomicBool = AtomicBool::new(false);

define_class!(
    // SAFETY: NSPanel may be subclassed, and nothing here changes how it is stored or freed.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TitanPanel"]
    struct Panel;

    impl Panel {
        /// A window without a title bar says no by default, and then Escape would not reach the page.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            left();
        }
    }
);

fn left() {
    let app = PANEL.with_borrow(|p| p.as_ref().map(|p| p.1.clone()));
    if let Some(app) = app {
        crate::windows::popover_left(&app);
    }
}

/// Hears clicks in other apps, only while the panel is open. The full screen app stays the active one, so
/// macOS does not always take the keyboard away from the panel when the user returns to it.
fn listen(on: bool) {
    if let Some(old) = CLICKS.take() {
        unsafe { NSEvent::removeMonitor(&old) };
    }
    if on {
        let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        CLICKS.set(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &RcBlock::new(|_: NonNull<NSEvent>| left())));
    }
}

/// Takes over the page of a window that has not been shown.
pub fn adopt(app: &AppHandle, from: &WebviewWindow) -> tauri::Result<()> {
    let mtm = MainThreadMarker::new().ok_or(tauri::Error::WindowNotFound)?;
    // SAFETY: Tauri hands out its own live NSWindow, and this is the main thread.
    let old: &NSWindow = unsafe { &*from.ns_window()?.cast() };
    let page = old.contentView().ok_or(tauri::Error::WindowNotFound)?;
    let size = old.contentRectForFrameRect(old.frame());
    let panel: Retained<Panel> = unsafe {
        msg_send![
            Panel::alloc(mtm),
            initWithContentRect: size,
            styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    };
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);
    // Panels vanish when their app is not the active one, which is the whole point here.
    panel.setHidesOnDeactivate(false);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    old.setContentView(Some(&NSView::new(mtm)));
    panel.setContentView(Some(&page));
    PANEL.set(Some((panel, app.clone())));
    paint(from);
    // Lets the page hear the keyboard.
    from.with_webview(|v| {
        if let Some(p) = self::panel() {
            // SAFETY: a WKWebView is a responder.
            p.makeFirstResponder(Some(unsafe { &*v.inner().cast::<NSResponder>() }));
        }
    })
}

/// Copies the light or dark setting from Tauri's window.
pub fn paint(from: &WebviewWindow) {
    let Ok(old) = from.ns_window() else { return };
    let look: Option<Retained<AnyObject>> = unsafe { msg_send![old.cast::<AnyObject>(), appearance] };
    if let Some(p) = panel() {
        let _: () = unsafe { msg_send![&p, setAppearance: look.as_deref()] };
    }
}

fn panel() -> Option<Retained<Panel>> {
    PANEL.with_borrow(|p| p.as_ref().map(|p| p.0.clone()))
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

/// Shows the panel with its top left corner here, measured from the top left of the main screen.
pub fn show(x: f64, y: f64) {
    let (Some(p), Some(mtm)) = (panel(), MainThreadMarker::new()) else { return };
    let height = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
    p.setFrameTopLeftPoint(NSPoint::new(x, height - y)); // macOS counts from the bottom
    OPEN.store(true, Ordering::SeqCst);
    p.makeKeyAndOrderFront(None);
    listen(true);
}

pub fn hide() {
    OPEN.store(false, Ordering::SeqCst); // first, because hiding also takes the focus away
    listen(false);
    if let Some(p) = panel() {
        p.orderOut(None);
    }
}

pub fn drop_panel() {
    hide();
    let old = PANEL.take();
    if let Some((p, _)) = old {
        p.setContentView(None);
        p.close();
    }
}
