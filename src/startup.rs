//! What starts by itself when you log in: the login items, background helpers, and Titan.

use crate::{jobs, settings::Store};
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFRelease, CFType, CFTypeRef, TCFType};
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::{CFURL, CFURLRef};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    /// The login item's number, or the helper's launchd name.
    pub id: String,
    pub name: String,
    /// The .app it belongs to, for its icon.
    pub app: Option<String>,
    pub on: bool,
    /// What it starts is no longer on this Mac.
    pub missing: bool,
}

#[derive(Serialize)]
pub struct Startup {
    pub titan: bool,
    pub apps: Vec<Entry>,
    pub helpers: Vec<Entry>,
}

// The list behind "Open at Login" in System Settings. Apple marks these calls as old, but they are the
// only ones that can change other apps' entries without a permission prompt.
#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    static kLSSharedFileListSessionLoginItems: CFStringRef;
    static kLSSharedFileListItemLast: CFTypeRef;
    fn LSSharedFileListCreate(alloc: CFTypeRef, kind: CFStringRef, options: CFTypeRef) -> CFTypeRef;
    fn LSSharedFileListCopySnapshot(list: CFTypeRef, seed: *mut u32) -> CFArrayRef;
    fn LSSharedFileListItemCopyDisplayName(item: CFTypeRef) -> CFStringRef;
    fn LSSharedFileListItemCopyResolvedURL(item: CFTypeRef, flags: u32, error: *mut CFTypeRef) -> CFURLRef;
    fn LSSharedFileListItemGetID(item: CFTypeRef) -> u32;
    fn LSSharedFileListInsertItemURL(
        list: CFTypeRef, after: CFTypeRef, name: CFStringRef, icon: CFTypeRef, url: CFURLRef, set: CFTypeRef, clear: CFTypeRef,
    ) -> CFTypeRef;
    fn LSSharedFileListItemRemove(list: CFTypeRef, item: CFTypeRef) -> i32;
}

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

struct LoginItems(CFType);

impl LoginItems {
    fn open() -> Option<Self> {
        let list = unsafe { LSSharedFileListCreate(null(), kLSSharedFileListSessionLoginItems, null()) };
        (!list.is_null()).then(|| Self(unsafe { CFType::wrap_under_create_rule(list) }))
    }

    fn items(&self) -> Vec<CFType> {
        let all = unsafe { LSSharedFileListCopySnapshot(self.0.as_CFTypeRef(), &mut 0) };
        if all.is_null() {
            return vec![];
        }
        unsafe { CFArray::<CFType>::wrap_under_create_rule(all) }.iter().map(|i| i.clone()).collect()
    }
}

fn number(item: &CFType) -> String {
    unsafe { LSSharedFileListItemGetID(item.as_CFTypeRef()) }.to_string()
}

fn path_of(item: &CFType) -> Option<PathBuf> {
    // 3: never ask the user anything, never connect a network drive.
    let url = unsafe { LSSharedFileListItemCopyResolvedURL(item.as_CFTypeRef(), 3, null_mut()) };
    if url.is_null() {
        return None;
    }
    unsafe { CFURL::wrap_under_create_rule(url) }.to_path().filter(|p| p.exists())
}

fn login_items() -> Vec<Entry> {
    let me = bundle();
    LoginItems::open()
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|i| {
            let path = path_of(i);
            if path.is_some() && path == me {
                return None;
            }
            let name = unsafe { LSSharedFileListItemCopyDisplayName(i.as_CFTypeRef()) };
            let name = if name.is_null() { String::new() } else { unsafe { CFString::wrap_under_create_rule(name) }.to_string() };
            let name = name.trim().trim_end_matches(".app");
            Some(Entry {
                id: number(i),
                name: if name.is_empty() { "Unnamed item".into() } else { name.into() },
                missing: path.is_none(),
                app: path.map(|p| p.to_string_lossy().into_owned()).filter(|p| p.ends_with(".app")),
                on: true,
            })
        })
        .collect()
}

/// The login items that open something inside an app.
pub fn items_of(app: &Path) -> Vec<String> {
    let all = LoginItems::open().map(|l| l.items()).unwrap_or_default();
    all.iter().filter(|i| path_of(i).is_some_and(|p| p.starts_with(app))).map(number).collect()
}

pub fn add(app: &str) -> Result<(), String> {
    let path = Path::new(app);
    if !path.is_absolute() || !path.is_dir() || path.extension().is_none_or(|e| e != "app") {
        return Err("Titan could not find that app.".into());
    }
    let refused = || "macOS did not let Titan add that app.".to_string();
    let list = LoginItems::open().ok_or_else(refused)?;
    if list.items().iter().any(|i| path_of(i).as_deref() == Some(path)) {
        return Err("That app already opens at login.".into());
    }
    let url = CFURL::from_path(path, true).ok_or_else(refused)?;
    unsafe {
        let item = LSSharedFileListInsertItemURL(
            list.0.as_CFTypeRef(), kLSSharedFileListItemLast, null(), null(), url.as_concrete_TypeRef(), null(), null(),
        );
        if item.is_null() {
            return Err(refused());
        }
        CFRelease(item);
    }
    Ok(())
}

pub fn remove(id: &str) -> Result<(), String> {
    let list = LoginItems::open().ok_or("macOS did not let Titan read that list.")?;
    let all = list.items();
    let item = all.iter().find(|i| number(i) == id).ok_or("That app is no longer in the list.")?;
    unsafe { LSSharedFileListItemRemove(list.0.as_CFTypeRef(), item.as_CFTypeRef()) };
    // macOS can say yes and still keep it, so look again.
    let kept = LoginItems::open().is_none_or(|l| l.items().iter().any(|i| number(i) == id));
    (!kept).then_some(()).ok_or_else(|| "macOS did not let Titan remove that app. You can remove it in System Settings.".into())
}

/// Programs that run something else, so their own name says nothing.
const RUNNERS: [&str; 9] = ["sh", "bash", "zsh", "env", "open", "python3", "node", "ruby", "osascript"];

/// A launchd file that starts something at login, or None if it only runs later or on demand.
fn helper(file: &plist::Dictionary, switched: &[(String, bool)]) -> Option<Entry> {
    let yes = |k: &str| file.get(k).and_then(|v| v.as_boolean());
    let starts = yes("RunAtLoad") == Some(true) || yes("KeepAlive") == Some(true);
    let label = file.get("Label")?.as_string()?;
    if !starts || label.starts_with("com.apple.") || label.starts_with("com.titan.systemmonitor") {
        return None;
    }
    let args: Vec<&str> = file.get("ProgramArguments").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|v| v.as_string()).collect();
    let program = file.get("Program").and_then(|v| v.as_string()).or(args.first().copied())?;
    // The outermost app, so a helper inside an app shows that app's name and icon.
    let app = std::iter::once(program).chain(args.iter().copied()).find_map(|a| {
        let end = a.find(".app/").map(|i| i + 4).or(a.ends_with(".app").then_some(a.len()))?;
        a.starts_with('/').then(|| a[..end].to_string())
    });
    let stem = |p: &str| Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let file_name = Path::new(program).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match &app {
        Some(a) => stem(a),
        None if RUNNERS.contains(&file_name.as_str()) => label.to_string(),
        None => file_name,
    };
    let target = app.as_deref().unwrap_or(program);
    Some(Entry {
        id: label.into(),
        name,
        missing: target.starts_with('/') && !Path::new(target).exists(),
        on: switched.iter().find(|(l, _)| l == label).map_or(yes("Disabled") != Some(true), |(_, on)| *on),
        app,
    })
}

fn helpers() -> Vec<Entry> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let switched = jobs::switched();
    let mut out: Vec<Entry> = [home.join("Library/LaunchAgents"), "/Library/LaunchAgents".into()]
        .iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x == "plist"))
        .filter_map(|e| helper(plist::Value::from_file(e.path()).ok()?.as_dictionary()?, &switched))
        .collect();
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// Takes effect from the next login. What is running now is left alone.
pub fn switch(id: &str, on: bool) -> Result<(), String> {
    if !helpers().iter().any(|h| h.id == id) {
        return Err("That helper is no longer on this Mac.".into());
    }
    jobs::switch(id, on);
    let now = helpers().iter().find(|h| h.id == id).map(|h| h.on);
    (now == Some(on)).then_some(()).ok_or_else(|| "macOS did not let Titan change that.".into())
}

pub fn list() -> Startup {
    Startup { titan: titan() == ON, apps: login_items(), helpers: helpers() }
}

/// Titan.app itself, or None when it runs from somewhere it cannot start from later: a disk image, a
/// download macOS has not moved yet, or a bare test build.
fn bundle() -> Option<PathBuf> {
    startable(&std::env::current_exe().ok()?)
}

fn startable(exe: &Path) -> Option<PathBuf> {
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
    let temporary = app.starts_with("/Volumes") || app.components().any(|c| c.as_os_str() == "AppTranslocation");
    (!temporary).then(|| app.to_path_buf())
}

/// SMAppService's answers: 0 off, 1 on, 2 switched off by the user in System Settings, 3 not found.
const ON: isize = 1;
const REFUSED: isize = 2;

fn service() -> Retained<AnyObject> {
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

fn titan() -> isize {
    autoreleasepool(|_| unsafe { msg_send![&service(), status] })
}

fn register(on: bool) {
    autoreleasepool(|_| {
        let none = null_mut::<*mut AnyObject>();
        let _: bool = unsafe {
            if on { msg_send![&service(), registerAndReturnError: none] } else { msg_send![&service(), unregisterAndReturnError: none] }
        };
    });
}

/// Starts Titan at login unless the user has said no. Asking once per place Titan is kept means that
/// removing it in System Settings sticks, and moving Titan does not lose it.
pub fn by_default(store: &Store) {
    let (s, Some(app)) = (store.get(), bundle()) else { return };
    let here = app.to_string_lossy().into_owned();
    if !s.login || s.login_path == here || titan() == REFUSED {
        return;
    }
    register(true);
    if titan() == ON {
        let _ = store.set(|s| s.login_path = here);
    }
}

pub fn set_titan(store: &Store, on: bool) -> Result<(), String> {
    let app = bundle().ok_or("Move Titan to your Applications folder first, then switch this on.")?;
    register(on);
    if (titan() == ON) != on {
        if on && titan() == REFUSED {
            open_settings();
            return Err("Titan is switched off in System Settings. Switch it on there.".into());
        }
        return Err("macOS did not let Titan change that.".into());
    }
    store.set(|s| {
        s.login = on;
        s.login_path = app.to_string_lossy().into_owned();
    })
}

pub fn open_settings() {
    autoreleasepool(|_| {
        let _: () = unsafe { msg_send![class!(SMAppService), openSystemSettingsLoginItems] };
    });
}

/// True when macOS is opening Titan because the user just logged in. Only known while starting.
pub fn at_login() -> bool {
    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    autoreleasepool(|_| unsafe {
        let manager: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: Option<Retained<AnyObject>> = msg_send![&manager, currentAppleEvent];
        let Some(event) = event else { return false };
        let kind: u32 = msg_send![&event, eventID];
        let why: Option<Retained<AnyObject>> = msg_send![&event, paramDescriptorForKeyword: code(b"prdt")];
        let why: u32 = why.map_or(0, |w| msg_send![&w, enumCodeValue]);
        kind == code(b"oapp") && why == code(b"lgit")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str, switched: &[(String, bool)]) -> Option<Entry> {
        let xml = format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>{body}</dict></plist>");
        helper(plist::Value::from_reader_xml(xml.as_bytes()).unwrap().as_dictionary().unwrap(), switched)
    }

    #[test]
    fn helpers_show_the_app_they_belong_to() {
        let args = |a: &[&str]| format!("<key>ProgramArguments</key><array>{}</array>", a.iter().map(|s| format!("<string>{s}</string>")).collect::<String>());
        let job = |label: &str, rest: &str| format!("<key>Label</key><string>{label}</string><key>RunAtLoad</key><true/>{rest}");
        let name = |body: &str| read(body, &[]).unwrap().name;

        let inner = read(&job("a.b", &args(&["/Applications/Foo.app/Contents/Helpers/Bar.app/Contents/MacOS/Bar"])), &[]).unwrap();
        assert_eq!((inner.name.as_str(), inner.app.as_deref(), inner.missing, inner.on), ("Foo", Some("/Applications/Foo.app"), true, true));
        assert_eq!(name(&job("a.b", &args(&["/usr/bin/open", "-a", "/Applications/Foo.app"]))), "Foo");
        assert_eq!(name(&job("my.script", &args(&["/bin/bash", "/tmp/x.sh"]))), "my.script");
        assert_eq!(name(&job("brew.redis", &args(&["/opt/redis-server"]))), "redis-server");
        assert!(!read(&job("a.b", &args(&["/bin/ls"])), &[]).unwrap().missing);
    }

    #[test]
    fn only_what_starts_at_login_is_listed_and_switches_win() {
        let program = "<key>Program</key><string>/bin/ls</string>";
        assert!(read(&format!("<key>Label</key><string>a</string><key>StartInterval</key><integer>9</integer>{program}"), &[]).is_none());
        assert!(read(&format!("<key>Label</key><string>com.apple.x</string><key>RunAtLoad</key><true/>{program}"), &[]).is_none());
        let off = format!("<key>Label</key><string>a</string><key>KeepAlive</key><true/><key>Disabled</key><true/>{program}");
        assert!(!read(&off, &[]).unwrap().on);
        assert!(read(&off, &[("a".into(), true)]).unwrap().on);
    }

    #[test]
    fn titan_only_starts_from_a_place_that_lasts() {
        let at = |p: &str| startable(Path::new(p));
        assert_eq!(at("/Applications/Titan.app/Contents/MacOS/Titan"), Some("/Applications/Titan.app".into()));
        assert_eq!(at("/Volumes/Titan 1.0/Titan.app/Contents/MacOS/Titan"), None);
        assert_eq!(at("/private/var/folders/x/T/AppTranslocation/1/d/Titan.app/Contents/MacOS/Titan"), None);
        assert_eq!(at("/code/target/release/titan"), None);
    }
}
