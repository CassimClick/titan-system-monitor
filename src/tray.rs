//! The menu bar icon: live reading, click for the panel, right-click for options.

use crate::{sampler::Stats, settings::Store, windows};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    #[default]
    Memory,
    Cpu,
    Temperature,
    Both,
    Icon,
}

const CHOICES: [(Show, &str, &str); 5] = [
    (Show::Memory, "show-memory", "Memory"),
    (Show::Cpu, "show-cpu", "Processor"),
    (Show::Both, "show-both", "Memory and Processor"),
    (Show::Temperature, "show-temperature", "Temperature"),
    (Show::Icon, "show-icon", "Icon Only"),
];

struct State {
    show: Show,
    title: Option<String>,
    last: Option<(f32, f32, Option<f32>)>,
}

struct Tray {
    icon: TrayIcon,
    checks: Vec<CheckMenuItem<Wry>>,
    state: Mutex<State>,
}

fn title(show: Show, cpu: f32, mem: f32, temp: Option<f32>) -> Option<String> {
    let t = temp.map_or("–".into(), |t| format!("{t:.0}°"));
    match show {
        Show::Memory => Some(format!("{mem:.0}%")),
        Show::Cpu => Some(format!("{cpu:.0}%")),
        Show::Temperature => Some(t),
        Show::Both => Some(format!("RAM {mem:.0}%  CPU {cpu:.0}%")),
        Show::Icon => None,
    }
}

fn refresh(tray: &Tray) {
    let mut s = tray.state.lock().unwrap();
    let Some((cpu, mem, temp)) = s.last else { return };
    let new = title(s.show, cpu, mem, temp);
    if new != s.title {
        // An empty string, not None, is what clears the old text.
        let _ = tray.icon.set_title(Some(new.clone().unwrap_or_default()));
        s.title = new;
    }
}

pub fn update(app: &AppHandle, s: &Stats) {
    if let Some(tray) = app.try_state::<Tray>() {
        tray.state.lock().unwrap().last = Some((s.cpu, s.mem_pct(), s.temp));
        refresh(&tray);
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = app.state::<Store>().get().menu_bar;
    let checks = CHOICES
        .iter()
        .map(|(c, id, label)| CheckMenuItem::with_id(app, *id, *label, true, *c == show, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let sub = Submenu::new(app, "Show in Menu Bar", true)?;
    for c in &checks {
        sub.append(c)?;
    }
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open Titan", true, None::<&str>)?,
            &sub,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit Titan", true, None::<&str>)?,
        ],
    )?;
    let icon = TrayIconBuilder::with_id("titan")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("Titan")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => windows::open_main(app),
            "quit" => app.exit(0),
            id => {
                let Some((choice, ..)) = CHOICES.iter().find(|c| c.1 == id) else { return };
                let Some(tray) = app.try_state::<Tray>() else { return };
                for (c, item) in CHOICES.iter().zip(&tray.checks) {
                    let _ = item.set_checked(c.0 == *choice);
                }
                tray.state.lock().unwrap().show = *choice;
                refresh(&tray);
                if let Err(e) = app.state::<Store>().set(|s| s.menu_bar = *choice) {
                    eprintln!("{e}");
                }
            }
        })
        .on_tray_icon_event(|tray, e| {
            // "Up" only: macOS reports both halves of a click and reacting to each would flicker.
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = e {
                windows::toggle_popover(tray.app_handle(), rect);
            }
        })
        .build(app)?;
    app.manage(Tray { icon, checks, state: Mutex::new(State { show, title: None, last: None }) });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(title(Show::Memory, 12.4, 78.6, None).unwrap(), "79%");
        assert_eq!(title(Show::Both, 12.4, 78.6, None).unwrap(), "RAM 79%  CPU 12%");
        assert_eq!(title(Show::Temperature, 0.0, 0.0, Some(58.8)).unwrap(), "59°");
        assert_eq!(title(Show::Temperature, 0.0, 0.0, None).unwrap(), "–");
        assert_eq!(title(Show::Icon, 0.0, 0.0, None), None);
    }
}
