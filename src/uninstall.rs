//! Finds installed apps, what they left on the disk, and moves all of it to the Trash.

use crate::{apps, jobs};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use serde::Serialize;
use std::collections::HashSet;
use std::os::macos::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Serialize)]
pub struct Installed {
    /// Where the .app is.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(skip)]
    pub bundle_id: Option<String>,
    /// Every name the app goes by, used to recognise its folders.
    #[serde(skip)]
    names: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub path: String,
    /// "App", "Settings", "Cache"…
    pub kind: &'static str,
    /// None where looking inside would make macOS ask about another app's private data.
    pub size: Option<u64>,
}

#[derive(Serialize)]
pub struct Outcome {
    pub removed: usize,
    pub freed: u64,
    pub failed: Vec<String>,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn text(d: &plist::Dictionary, key: &str) -> Option<String> {
    d.get(key).and_then(|v| v.as_string()).map(str::trim).filter(|s| !s.is_empty()).map(Into::into)
}

/// Shared by unrelated apps, so never proof that a folder belongs to one of them.
const VAGUE: [&str; 14] = [
    "electron", "app", "google", "microsoft", "adobe", "apple", "java", "python", "helper", "launcher", "updater",
    "caches", "logs", "jetbrains",
];

fn inspect(app: &Path, with_macos: bool) -> Option<Installed> {
    let meta = app.symlink_metadata().ok()?;
    const SF_RESTRICTED: u32 = 0x0008_0000; // part of macOS itself
    if !meta.is_dir() || meta.st_flags() & SF_RESTRICTED != 0 && !with_macos {
        return None;
    }
    let stem = app.file_stem()?.to_string_lossy().into_owned();
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).ok().and_then(|v| v.into_dictionary()).unwrap_or_default();
    let mut names = vec![stem.clone()];
    names.extend(text(&info, "CFBundleName"));
    names.extend(text(&info, "CFBundleDisplayName"));
    names.retain(|n| n.chars().count() >= 3 && !n.contains('/') && !VAGUE.contains(&n.to_lowercase().as_str()));
    names.dedup();
    Some(Installed {
        id: app.to_string_lossy().into_owned(),
        name: stem,
        version: text(&info, "CFBundleShortVersionString").unwrap_or_default(),
        bundle_id: text(&info, "CFBundleIdentifier")
            .filter(|b| b.contains('.') && !b.contains('/') && !b.to_lowercase().ends_with(".electron")),
        names,
    })
}

fn scan(roots: &[PathBuf], with_macos: bool) -> Vec<Installed> {
    let is_app = |p: &Path| p.extension().is_some_and(|e| e == "app");
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut out = vec![];
    for p in roots.iter().flat_map(|r| list(r)) {
        if is_app(&p) {
            out.extend(inspect(&p, with_macos));
        } else if p.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            out.extend(list(&p).iter().filter(|p| is_app(p)).filter_map(|p| inspect(p, with_macos)));
        }
    }
    out
}

/// Everything in both Applications folders except macOS's own apps and Titan.
pub fn installed() -> Vec<Installed> {
    tidy(scan(&[PathBuf::from("/Applications"), home().join("Applications")], false))
}

/// Every app that could open at login, macOS's own included.
pub fn openable() -> Vec<Installed> {
    tidy(scan(&["/Applications".into(), home().join("Applications"), "/System/Applications".into(), "/System/Cryptexes/App/System/Applications".into()], true))
}

fn tidy(mut v: Vec<Installed>) -> Vec<Installed> {
    let me = std::env::current_exe().unwrap_or_default();
    v.retain(|a| !me.starts_with(&a.id) && a.bundle_id.as_deref() != Some("com.titan.systemmonitor"));
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}

/// Space used on disk. Links are not followed.
pub fn size(path: &Path) -> u64 {
    let Ok(m) = path.symlink_metadata() else { return 0 };
    let own = m.st_blocks() * 512;
    if !m.is_dir() {
        return own;
    }
    own + std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum::<u64>()
}

/// (folder inside Library, what to call it, may be matched by the app's name)
const PLACES: [(&str, &str, bool); 15] = [
    ("Application Support", "Data", true),
    ("Caches", "Cache", true),
    ("Logs", "Logs", true),
    ("Preferences", "Settings", false),
    ("Preferences/ByHost", "Settings", false),
    ("Saved Application State", "Window positions", false),
    ("HTTPStorages", "Website data", false),
    ("WebKit", "Website data", false),
    ("Cookies", "Website data", false),
    ("Containers", "Private data", false),
    ("Group Containers", "Private data", false),
    ("Application Scripts", "Scripts", false),
    ("LaunchAgents", "Starts by itself", false),
    ("LaunchDaemons", "Starts by itself", false),
    ("PrivilegedHelperTools", "Helper", false),
];

/// "com.google.Chrome.beta" is another product, not a part of "com.google.Chrome".
const EDITIONS: [&str; 7] = ["for", "beta", "dev", "canary", "nightly", "alpha", "preview"];

/// Files in one Library folder that clearly belong to `app`. Only whole names count, so "Foo" never
/// matches "Foo Pro", and anything that fits another installed app better is left alone.
fn leftovers(library: &Path, app: &Installed, others: &[Installed]) -> Vec<(PathBuf, &'static str)> {
    let low = |s: &str| s.to_lowercase();
    let id = app.bundle_id.as_deref().map(low);
    if others.iter().any(|o| o.bundle_id.as_deref().map(low) == id && id.is_some()) {
        return vec![]; // a second copy still needs these
    }
    let belongs_elsewhere = |name: &str| {
        others.iter().any(|o| {
            let closer = o.bundle_id.as_deref().map(low).is_some_and(|b| {
                id.as_ref().is_none_or(|id| b.len() > id.len()) && (name == b || name.starts_with(&format!("{b}.")))
            });
            closer || o.names.iter().any(|n| low(n) == name)
        })
    };
    let by_id = |name: &str| {
        id.as_ref().is_some_and(|id| {
            let edition = |rest: &str| EDITIONS.contains(&rest.split('.').next().unwrap_or(""));
            name == id || name.strip_prefix(&format!("{id}.")).is_some_and(|rest| !edition(rest)) || (name.ends_with(&format!(".{id}")) && name.len() > id.len() + 1)
        })
    };
    let mut out = vec![];
    for (folder, kind, named) in PLACES {
        for e in std::fs::read_dir(library.join(folder)).into_iter().flatten().flatten() {
            let name = low(&e.file_name().to_string_lossy());
            let hit = by_id(&name) || (named && app.names.iter().any(|n| low(n) == name)) || (folder.starts_with("Launch") && runs_from(&e.path(), &app.id));
            if hit && !belongs_elsewhere(&name) {
                out.push((e.path(), kind));
            }
        }
        // "Google Chrome" keeps its data in "Google/Chrome".
        if named {
            for n in &app.names {
                if let Some((maker, rest)) = n.split_once(' ') {
                    let p = library.join(folder).join(maker).join(rest);
                    if !rest.contains("..") && p.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                        out.push((p, kind));
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// True when a launchd file starts something inside the app.
fn runs_from(file: &Path, app: &str) -> bool {
    let Some(d) = plist::Value::from_file(file).ok().and_then(|v| v.into_dictionary()) else { return false };
    let first = d.get("ProgramArguments").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|v| v.as_string());
    let inside = |p: &str| p.strip_prefix(app).is_some_and(|r| r.starts_with('/'));
    first.is_some_and(inside) || text(&d, "Program").is_some_and(|p| inside(&p))
}

fn find(id: &str) -> Result<(Installed, Vec<Installed>), String> {
    let mut all = installed();
    let i = all.iter().position(|a| a.id == id).ok_or("That app is no longer installed.")?;
    Ok((all.remove(i), all))
}

pub fn is_installed(id: &str) -> bool {
    find(id).is_ok()
}

/// What uninstalling would remove. The app itself comes first.
pub fn plan(id: &str) -> Result<Vec<Item>, String> {
    let (app, others) = find(id)?;
    let mut items = vec![Item { path: app.id.clone(), kind: "App", size: Some(size(Path::new(&app.id))) }];
    for library in [home().join("Library"), PathBuf::from("/Library")] {
        for (p, kind) in leftovers(&library, &app, &others) {
            let private = kind == "Private data" || kind == "Scripts";
            items.push(Item { size: (!private).then(|| size(&p)), path: p.to_string_lossy().into_owned(), kind });
        }
    }
    Ok(items)
}

fn gone(p: &str) -> bool {
    Path::new(p).symlink_metadata().is_err()
}

fn trash(path: &str) {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let _ = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None);
    });
}

/// Finder can ask for the administrator password, which Titan never sees.
fn trash_with_finder(paths: &[&String]) {
    let script = "on run argv\nset l to {}\nrepeat with p in argv\nset end of l to (POSIX file (contents of p)) as alias\nend repeat\nwith timeout of 300 seconds\ntell application \"Finder\" to delete l\nend timeout\nend run";
    let _ = Command::new("/usr/bin/osascript").arg("-e").arg(script).args(paths).output();
}

/// Closes the app, then moves it and the chosen files to the Trash. `chosen` is checked against a
/// fresh plan, so nothing outside it can be removed.
pub fn uninstall(id: &str, chosen: &[String]) -> Result<Outcome, String> {
    let (app, _) = find(id)?;
    let wanted: HashSet<&String> = chosen.iter().collect();
    let items: Vec<Item> = plan(id)?.into_iter().filter(|i| i.path == app.id || wanted.contains(&i.path)).collect();
    apps::close_fully(&app.id, app.bundle_id.as_deref())?;
    for i in items.iter().filter(|i| i.path.contains("/Library/LaunchAgents/")) {
        jobs::stop_file(Path::new(&i.path));
    }
    // The app goes first: if that is refused, its settings are still intact.
    trash(&app.id);
    if !gone(&app.id) {
        trash_with_finder(&[&app.id]);
    }
    if !gone(&app.id) {
        return Err(format!("macOS did not let Titan remove {}. Nothing was deleted.", app.name));
    }
    for i in &items[1..] {
        trash(&i.path);
    }
    let left: Vec<&String> = items.iter().map(|i| &i.path).filter(|p| !gone(p)).collect();
    if !left.is_empty() {
        trash_with_finder(&left);
    }
    let (done, failed): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| gone(&i.path));
    Ok(Outcome {
        removed: done.len(),
        freed: done.iter().filter_map(|i| i.size).sum(),
        failed: failed.iter().map(|i| i.path.clone()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temp(tag: &str) -> Temp {
        let d = std::env::temp_dir().join(format!("titan-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Temp(d)
    }
    fn app(dir: &Path, name: &str, id: &str) {
        let c = dir.join(format!("{name}.app/Contents"));
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("Info.plist"), format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>")).unwrap();
    }
    fn split(mut all: Vec<Installed>, name: &str) -> (Installed, Vec<Installed>) {
        let i = all.iter().position(|a| a.name == name).unwrap();
        (all.remove(i), all)
    }
    fn found(lib: &Path, all: Vec<Installed>, name: &str) -> Vec<String> {
        let (a, o) = split(all, name);
        leftovers(lib, &a, &o).iter().map(|(p, _)| p.strip_prefix(lib).unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn takes_the_apps_files_and_nobody_elses() {
        let t = temp("left");
        let (apps, lib) = (t.0.join("Applications"), t.0.join("Library"));
        app(&apps, "Foo", "com.acme.foo");
        app(&apps, "Foo Pro", "com.acme.foo.pro");
        app(&apps, "Acme Paint", "com.acme.paint");
        std::fs::create_dir_all(apps.join("Suite")).unwrap();
        app(&apps.join("Suite"), "Nested", "com.acme.nested");
        std::os::unix::fs::symlink(apps.join("Foo.app"), apps.join("Alias.app")).unwrap();
        for f in [
            "Application Support/Foo", "Application Support/Foo Pro", "Application Support/Foobar", "Application Support/Acme/Paint",
            "Application Support/Acme/Other", "Caches/com.acme.foo", "Caches/com.acme.foobar", "Preferences/com.acme.foo.plist",
            "Preferences/com.acme.foo.pro.plist", "Preferences/com.acme.foo.beta.plist", "Caches/com.acme.foo.ShipIt", "Group Containers/TEAM1.com.acme.foo", "Containers/com.acme.foo", "LaunchAgents/x.plist", "Preferences/Foo",
        ] {
            let p = lib.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            if f.ends_with(".plist") {
                let run = apps.join("Foo.app/Contents/MacOS/Foo");
                std::fs::write(p, format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>ProgramArguments</key><array><string>{}</string></array></dict></plist>", run.display())).unwrap();
            } else {
                std::fs::create_dir_all(p).unwrap();
            }
        }
        let all = scan(&[apps], false);
        assert_eq!(all.len(), 4, "nested apps are found, links are not");
        assert_eq!(
            found(&lib, all.clone(), "Foo"),
            ["Application Support/Foo", "Caches/com.acme.foo", "Caches/com.acme.foo.ShipIt", "Containers/com.acme.foo", "Group Containers/TEAM1.com.acme.foo", "LaunchAgents/x.plist", "Preferences/com.acme.foo.plist"]
        );
        assert_eq!(found(&lib, all.clone(), "Foo Pro"), ["Application Support/Foo Pro", "Preferences/com.acme.foo.pro.plist"]);
        assert_eq!(found(&lib, all.clone(), "Acme Paint"), ["Application Support/Acme/Paint"]);
        assert!(found(&lib, all, "Nested").is_empty());
    }

    #[test]
    fn a_second_copy_keeps_the_settings() {
        let t = temp("copy");
        app(&t.0.join("A"), "Foo", "com.acme.foo");
        app(&t.0.join("A"), "Foo old", "com.acme.foo");
        std::fs::create_dir_all(t.0.join("Library/Caches/com.acme.foo")).unwrap();
        assert!(found(&t.0.join("Library"), scan(&[t.0.join("A")], false), "Foo").is_empty());
    }

    #[test]
    fn unknown_apps_are_refused() {
        assert!(plan("/System/Applications/Mail.app").is_err());
        assert!(plan("/Applications/../System/Library").is_err());
        assert!(uninstall("/Applications", &[]).is_err());
        assert!(installed().iter().all(|a| a.name != "Safari"));
    }
}
