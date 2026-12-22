mod apps;
mod drives;
mod erase;
mod jobs;
mod logo;
mod panel;
mod procs;
mod sampler;
#[cfg(feature = "selftest")]
mod selftest;
mod settings;
mod startup;
mod tray;
mod uninstall;
mod windows;

use base64::Engine;
use procs::Group;
use sampler::{Point, Shared, Tick};
use serde::Serialize;
use settings::Store;
use std::sync::Mutex;
use tauri::menu::{AboutMetadata, Menu, MenuItemKind, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, Wry};

/// "1.0" for 1.0.0, "1.0.1" for 1.0.1.
fn short_version() -> &'static str {
    let v = env!("CARGO_PKG_VERSION");
    v.strip_suffix(".0").unwrap_or(v)
}

/// "20 December 2026", from the newest entry in the changelog.
fn released() -> &'static str {
    let top = include_str!("../CHANGELOG.md").lines().find_map(|l| l.strip_prefix("## ")).unwrap_or_default();
    top.split_once('(').map_or("", |(_, date)| date.trim_end_matches(')'))
}

#[derive(Serialize)]
struct About {
    version: &'static str,
    released: &'static str,
}

#[tauri::command]
fn about() -> About {
    About { version: short_version(), released: released() }
}

/// macOS's usual menus, with who made Titan in "About Titan".
fn menus(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.first() {
        let about = AboutMetadata {
            name: Some("Titan".into()),
            version: Some(short_version().into()),
            short_version: Some(String::new()),
            credits: Some(format!("Released {}\nDeveloped by {}", released(), env!("CARGO_PKG_AUTHORS"))),
            copyright: Some(concat!("© 2026 ", env!("CARGO_PKG_AUTHORS")).into()),
            ..Default::default()
        };
        first.remove_at(0)?;
        first.insert(&PredefinedMenuItem::about(app, None, Some(about))?, 0)?;
    }
    Ok(menu)
}

#[derive(Serialize)]
struct Start {
    history: Vec<Point>,
    last: Option<Tick>,
}

#[derive(Serialize)]
struct Child {
    pid: i32,
    start: u64,
    name: String,
    mem: u64,
    cpu: Option<f32>,
    /// False for programs the app launched, which quitting the app leaves alone.
    own: bool,
}

#[tauri::command]
fn start(shared: State<Shared>) -> Start {
    Start {
        history: shared.history.lock().unwrap().iter().cloned().collect(),
        last: shared.last.lock().unwrap().clone(),
    }
}

#[tauri::command]
fn visible(window: WebviewWindow, shared: State<Shared>, on: bool) {
    // The panel's page can load before it is shown, so trust the window, not just the page.
    shared.set_visible(window.label(), on && windows::is_shown(&window));
}

#[tauri::command]
fn children(shared: State<Shared>, id: String) -> Vec<Child> {
    let groups = shared.groups.lock().unwrap();
    let Some(g) = groups.iter().find(|g| g.id == id) else { return vec![] };
    g.procs
        .iter()
        .take(40)
        .map(|p| Child {
            pid: p.pid,
            start: p.start,
            name: procs::proc_name(&p.path),
            mem: p.mem,
            cpu: p.cpu,
            own: g.owns(p),
        })
        .collect()
}

fn lookup(shared: &Shared, id: &str) -> Result<Group, String> {
    let groups = shared.groups.lock().unwrap();
    groups.iter().find(|g| g.id == id).cloned().ok_or_else(|| "That app has already closed.".into())
}

/// Gives macOS a moment to clean up, then updates the list without waiting for the next tick.
fn refresh_soon(shared: &Shared) {
    std::thread::sleep(std::time::Duration::from_millis(350));
    shared.nudge();
}

#[tauri::command(async)]
fn quit(shared: State<Shared>, id: String, force: bool) -> Result<(), String> {
    let g = lookup(&shared, &id)?;
    let done = if force {
        apps::close_fully(&g.id, apps::bundle_id(&g.id).as_deref())
    } else {
        apps::quit(&g)
    };
    refresh_soon(&shared);
    done
}

#[tauri::command(async)]
fn installed() -> Vec<uninstall::Installed> {
    uninstall::installed()
}

#[tauri::command(async)]
fn app_size(id: String) -> u64 {
    if uninstall::is_installed(&id) { uninstall::size(std::path::Path::new(&id)) } else { 0 }
}

#[tauri::command(async)]
fn uninstall_plan(id: String) -> Result<Vec<uninstall::Item>, String> {
    uninstall::plan(&id)
}

#[tauri::command(async)]
fn uninstall(shared: State<Shared>, id: String, paths: Vec<String>) -> Result<uninstall::Outcome, String> {
    let done = uninstall::uninstall(&id, &paths);
    refresh_soon(&shared);
    done
}

#[tauri::command(async)]
fn startup_list() -> startup::Startup {
    startup::list()
}

#[tauri::command(async)]
fn startup_choices() -> Vec<uninstall::Installed> {
    uninstall::openable()
}

#[tauri::command(async)]
fn startup_add(id: String) -> Result<(), String> {
    startup::add(&id)
}

#[tauri::command(async)]
fn startup_remove(id: String) -> Result<(), String> {
    startup::remove(&id)
}

#[tauri::command(async)]
fn startup_switch(id: String, on: bool) -> Result<(), String> {
    startup::switch(&id, on)
}

#[tauri::command(async)]
fn startup_titan(store: State<Store>, on: bool) -> Result<(), String> {
    startup::set_titan(&store, on)
}

#[tauri::command(async)]
fn startup_settings() {
    startup::open_settings();
}

#[tauri::command(async)]
fn stop_process(shared: State<Shared>, id: String, pid: i32, start: u64, force: bool) -> Result<(), String> {
    apps::stop_process(&lookup(&shared, &id)?, pid, start, force)?;
    refresh_soon(&shared);
    Ok(())
}

#[tauri::command(async)]
fn icon(id: String) -> Option<String> {
    if !id.ends_with(".app") || !std::path::Path::new(&id).is_dir() {
        return None;
    }
    let png = apps::icon_png(&id)?;
    Some(data_url(&png))
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

#[derive(Serialize)]
struct Logo {
    id: String,
    name: String,
    src: String,
}

#[derive(Serialize)]
struct Logos {
    chosen: String,
    list: Vec<Logo>,
}

/// A picture picked in Settings but not saved yet.
#[derive(Default)]
struct Upload(Mutex<Option<Vec<u8>>>);

#[tauri::command(async)]
fn logo(store: State<Store>) -> Option<String> {
    logo::mark(&logo::current(&store).1).map(|p| data_url(&p))
}

#[tauri::command(async)]
fn logos(store: State<Store>, upload: State<Upload>) -> Logos {
    *upload.0.lock().unwrap() = None;
    let own = logo::custom(&store);
    let mut all: Vec<(&str, &str, &[u8])> = logo::BUILT_IN.to_vec();
    if let Some(own) = &own {
        all.push((logo::CUSTOM, "Your picture", own));
    }
    let list = all
        .into_iter()
        .filter_map(|(id, name, art)| Some(Logo { id: id.into(), name: name.into(), src: data_url(&logo::mark(art)?) }))
        .collect();
    Logos { chosen: logo::current(&store).0, list }
}

/// Checks an uploaded file and returns how it will look. `data` is base64.
#[tauri::command(async)]
fn upload_logo(upload: State<Upload>, data: String) -> Result<String, String> {
    let unreadable = || "Titan could not read that file as a picture.".to_string();
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| unreadable())?;
    let art = logo::normalise(&bytes)?;
    let seen = logo::mark(&art).ok_or_else(unreadable)?;
    *upload.0.lock().unwrap() = Some(art);
    Ok(data_url(&seen))
}

#[tauri::command(async)]
fn save_logo(app: AppHandle, store: State<Store>, upload: State<Upload>, id: String) -> Result<(), String> {
    let art = upload.0.lock().unwrap().clone();
    logo::choose(&store, &id, art)?;
    if id == logo::CUSTOM {
        *upload.0.lock().unwrap() = None;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || logo::apply(&handle));
    let _ = app.emit("logo", ());
    Ok(())
}

#[tauri::command]
fn set_look(app: AppHandle, window: WebviewWindow, store: State<Store>, theme: String, mode: String, clear: Option<u8>) -> Result<(), String> {
    if !settings::THEMES.contains(&theme.as_str()) || !["light", "dark"].contains(&mode.as_str()) || clear.is_some_and(|c| c > 100) {
        return Err("Titan does not know that theme.".into());
    }
    store.set(|s| {
        s.theme = theme;
        s.dark = mode == "dark";
        s.clear = clear;
    })?;
    windows::apply_look(&app);
    let mut look = store.get().look();
    look["from"] = window.label().into(); // that window has already changed
    let _ = app.emit("look", look);
    Ok(())
}

#[tauri::command]
fn open_main(app: AppHandle) {
    windows::hide_popover(&app);
    windows::open_main(&app);
}

#[tauri::command]
fn hide_popover(app: AppHandle) {
    windows::hide_popover(&app);
}

#[tauri::command]
fn pin(store: State<Store>, on: bool) -> Result<(), String> {
    store.set(|s| s.pinned = on)
}

#[tauri::command]
fn exit(app: AppHandle) {
    app.exit(0);
}

fn main() {
    tauri::Builder::default()
        .menu(menus)
        .manage(Shared::default())
        .manage(Upload::default())
        .invoke_handler(tauri::generate_handler![
            about, start, visible, children, quit, stop_process, icon, open_main, hide_popover, pin, exit,
            logo, logos, upload_logo, save_logo, set_look,
            installed, app_size, uninstall_plan, uninstall,
            startup_list, startup_choices, startup_add, startup_remove, startup_switch, startup_titan, startup_settings
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            app.manage(Store::open(&handle)?);
            tray::create(&handle)?;
            logo::apply(&handle);
            // At login Titan waits in the menu bar instead of putting a window in the way.
            if !startup::at_login() {
                windows::open_main(&handle);
            }
            startup::by_default(&app.state::<Store>());
            #[cfg(feature = "selftest")]
            selftest::run(handle.clone());
            std::thread::spawn(move || sampler::run(handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Titan could not start")
        .run(|app, event| match event {
            // Closing the window keeps Titan in the menu bar and Dock. Only Quit (code set) ends it.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Reopen { .. } => windows::open_main(app),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changelog_starts_with_this_version_and_its_date() {
        let top = include_str!("../CHANGELOG.md").lines().find(|l| l.starts_with("## ")).unwrap();
        assert!(top.starts_with(&format!("## {} (", short_version())), "{top}");
        let parts: Vec<&str> = released().split(' ').collect();
        assert!(parts.len() == 3 && parts[0].parse::<u8>().is_ok() && parts[2].parse::<u16>().is_ok(), "{parts:?}");
    }
}
