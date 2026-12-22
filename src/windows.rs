//! Both windows are built on demand and thrown away after use, so an idle Titan has no web view.

use crate::panel;
use crate::sampler::Shared;
use crate::settings::Store;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::utils::config::WindowEffectsConfig;
use tauri::window::{Effect, EffectState};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalPosition, Rect, Theme, TitleBarStyle};
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const POPOVER: (f64, f64) = (384.0, 624.0);
const KEEP_POPOVER: Duration = Duration::from_secs(45);

static HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// Bumped on every show or hide, so an old clean-up timer knows it is out of date.
static TURN: AtomicU64 = AtomicU64::new(0);

fn effects(effect: Effect, radius: Option<f64>) -> WindowEffectsConfig {
    WindowEffectsConfig { effects: vec![effect], state: Some(EffectState::Active), radius, color: None, interactive: false }
}

fn native_theme(app: &AppHandle) -> Theme {
    if app.state::<Store>().get().dark { Theme::Dark } else { Theme::Light }
}

/// Hands the saved theme to a page before it draws, so it never flashes the wrong colours.
fn look_script(app: &AppHandle) -> String {
    format!("window.__LOOK__ = {};", app.state::<Store>().get().look())
}

/// Switches the blur behind open windows to match.
pub fn apply_look(app: &AppHandle) {
    for label in ["main", "popover"] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.set_theme(Some(native_theme(app)));
            if label == "popover" {
                panel::paint(&w);
            }
        }
    }
}

pub fn open_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Titan")
        .inner_size(1080.0, 720.0)
        .min_inner_size(920.0, 580.0)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .theme(Some(native_theme(app)))
        .initialization_script(look_script(app))
        .traffic_light_position(LogicalPosition::new(20.0, 24.0))
        .transparent(true)
        .effects(effects(Effect::HudWindow, None))
        .center()
        .build();
    match built {
        Ok(w) => {
            // The panel opens without making Titan the active app, so opening the window has to.
            let _ = w.set_focus();
            let app = app.clone();
            w.on_window_event(move |e| {
                if matches!(e, WindowEvent::Destroyed) {
                    app.state::<Shared>().set_visible("main", false);
                }
            });
        }
        Err(e) => eprintln!("could not open the window: {e}"),
    }
}

fn build_popover(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, "popover", WebviewUrl::App("popover.html".into()))
        .title("Titan")
        .inner_size(POPOVER.0, POPOVER.1)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .theme(Some(native_theme(app)))
        .initialization_script(format!("{} window.__PINNED__ = {};", look_script(app), app.state::<Store>().get().pinned))
        .accept_first_mouse(true)
        .visible(false)
        .effects(effects(Effect::Popover, Some(16.0)))
        .build()?;
    let handle = app.clone();
    w.on_window_event(move |e| {
        if matches!(e, WindowEvent::Destroyed) {
            handle.state::<Shared>().set_visible("popover", false);
        }
    });
    panel::adopt(app, &w)?;
    Ok(w)
}

/// Whether this window is on screen. Tauri does not know about the panel.
pub fn is_shown(w: &WebviewWindow) -> bool {
    if w.label() == "popover" { panel::is_open() } else { w.is_visible().unwrap_or(true) }
}

/// The user clicked somewhere else. A pinned panel stays.
pub fn popover_left(app: &AppHandle) {
    if !app.state::<Store>().get().pinned {
        hide_popover(app);
    }
}

pub fn hide_popover(app: &AppHandle) {
    if !panel::is_open() {
        return;
    }
    panel::hide();
    app.state::<Shared>().set_visible("popover", false);
    *HIDDEN_AT.lock().unwrap() = Some(Instant::now());
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(KEEP_POPOVER);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if TURN.load(Ordering::SeqCst) == turn {
                panel::drop_panel();
                if let Some(w) = handle.get_webview_window("popover") {
                    let _ = w.destroy();
                }
            }
        });
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    x: f64,
    y: f64,
    w: f64,
    scale: f64,
}

/// The icon's position arrives multiplied by its own screen's scale, which differs between a
/// Retina display and an ordinary one, so each screen is tried with its own scale. A menu bar is at the
/// top of its screen, or just above it while hidden by a full screen app, so the nearest top edge wins.
fn screen_of(px: f64, py: f64, screens: &[Screen]) -> Option<Screen> {
    let away = |s: &Screen| (py / s.scale - s.y).abs();
    let under = |s: &&Screen| {
        let x = px / s.scale + 1.0;
        x >= s.x && x < s.x + s.w
    };
    screens.iter().filter(under).min_by(|a, b| away(a).total_cmp(&away(b))).or(screens.first()).copied()
}

/// Left edge for a panel centred under the icon but kept on screen. All in points.
fn place(icon_x: f64, icon_w: f64, screen_x: f64, screen_w: f64) -> f64 {
    let x = icon_x + icon_w / 2.0 - POPOVER.0 / 2.0;
    x.min(screen_x + screen_w - POPOVER.0 - 8.0).max(screen_x + 8.0)
}

pub fn toggle_popover(app: &AppHandle, icon: Rect) {
    if panel::is_open() {
        return hide_popover(app);
    }
    // Clicking the icon first takes focus from the panel, which hides it. That click means "close".
    if HIDDEN_AT.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return;
    }
    if app.get_webview_window("popover").is_none() {
        if let Err(e) = build_popover(app) {
            return eprintln!("could not open the panel: {e}");
        }
    }
    let pos: PhysicalPosition<f64> = icon.position.to_physical(1.0);
    let screens: Vec<Screen> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let scale = m.scale_factor();
            let at: LogicalPosition<f64> = m.position().to_logical(scale);
            let size: LogicalSize<f64> = m.size().to_logical(scale);
            Screen { x: at.x, y: at.y, w: size.width, scale }
        })
        .collect();
    let Some(screen) = screen_of(pos.x, pos.y, &screens) else { return };
    let at: LogicalPosition<f64> = icon.position.to_logical(screen.scale);
    let size: LogicalSize<f64> = icon.size.to_logical(screen.scale);
    TURN.fetch_add(1, Ordering::SeqCst);
    // Over a full screen app the menu bar slides away, and the icon goes above the screen with it.
    let top = (at.y + size.height).max(screen.y) + 4.0;
    panel::show(place(at.x, size.width, screen.x, screen.w), top);
    app.state::<Shared>().set_visible("popover", true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_screen_with_mixed_scales() {
        // An ultrawide monitor above a Retina MacBook.
        let wide = Screen { x: 0.0, y: 0.0, w: 3440.0, scale: 1.0 };
        let book = Screen { x: 1003.0, y: 1440.0, w: 1680.0, scale: 2.0 };
        let all = [wide, book];
        assert_eq!(screen_of(2689.0, 0.0, &all), Some(wide));
        assert_eq!(screen_of(1932.0 * 2.0, 1440.0 * 2.0, &all), Some(book));
        assert_eq!(screen_of(-9999.0, 0.0, &all), Some(wide));
        // The MacBook's menu bar slid away under a full screen app: the icon is above that screen.
        assert_eq!(screen_of(1932.0 * 2.0, (1440.0 - 44.0) * 2.0, &all), Some(book));
        assert_eq!(screen_of(2689.0, -44.0, &all), Some(wide));
        assert_eq!(screen_of(0.0, 0.0, &[]), None);
    }

    #[test]
    fn panel_stays_on_screen() {
        assert_eq!(place(700.0, 40.0, 0.0, 1440.0), 528.0);
        assert_eq!(place(1420.0, 20.0, 0.0, 1440.0), 1440.0 - 384.0 - 8.0);
        assert_eq!(place(0.0, 20.0, 0.0, 1440.0), 8.0);
        assert_eq!(place(-1440.0, 20.0, -1440.0, 1440.0), -1432.0);
    }
}
