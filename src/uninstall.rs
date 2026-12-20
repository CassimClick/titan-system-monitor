//! Finds installed apps and what they left on the disk, and deletes all of it for good.

use crate::{apps, erase, jobs, startup};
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
    /// The ids of the smaller programs inside the app. Only filled in for the app being uninstalled.
    #[serde(skip)]
    parts: Vec<String>,
    /// Shared folders that no other installed app uses. Only filled in for the app being uninstalled.
    #[serde(skip)]
    groups: Vec<String>,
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
    pub freed: u64,
    pub failed: Vec<String>,
    /// Private folders that are now empty but that macOS will not let go of.
    pub empty: usize,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn text(d: &plist::Dictionary, key: &str) -> Option<String> {
    d.get(key).and_then(|v| v.as_string()).map(str::trim).filter(|s| !s.is_empty()).map(Into::into)
}

/// Shared by unrelated apps, so never proof that a folder belongs to one of them.
const VAGUE: [&str; 38] = [
    "electron", "app", "google", "microsoft", "adobe", "apple", "java", "python", "helper", "launcher", "updater",
    "caches", "logs", "jetbrains", "mozilla", "oracle", "homebrew", "node", "npm", "pip", "nvidia", "steam",
    // macOS's own folders
    "dock", "icloud", "knowledge", "addressbook", "mobilesync", "crashreporter", "diagnosticreports", "accounts", "sync",
    "syncservices", "quick look", "network", "locale", "default", "shared", "backup",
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
        parts: vec![],
        groups: vec![],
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

/// How a folder's entries are recognised.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// The app's id in the file name.
    Id,
    /// The id, or exactly the app's name.
    Name,
    /// "Foo_<machine>.plist" or "Foo-2026-01-31-….ips".
    Report,
    /// The id written inside the plug-in.
    Plugin,
}

/// (folder inside Library, what to call it, how to match it)
const PLACES: [(&str, &str, By); 28] = [
    ("Application Support", "Data", By::Name),
    ("Application Support/FileProvider", "Data", By::Id),
    ("Application Support/com.apple.sharedfilelist/com.apple.LSSharedFileList.ApplicationRecentDocuments", "Recent files", By::Id),
    ("Application Support/CrashReporter", "Crash reports", By::Report),
    ("Caches", "Cache", By::Name),
    ("Caches/SentryCrash", "Crash reports", By::Name),
    ("Logs", "Logs", By::Name),
    ("Logs/DiagnosticReports", "Crash reports", By::Report),
    ("Preferences", "Settings", By::Id),
    ("Preferences/ByHost", "Settings", By::Id),
    ("SyncedPreferences", "Settings", By::Id),
    ("Saved Application State", "Window positions", By::Id),
    ("Autosave Information", "Unsaved work", By::Id),
    ("HTTPStorages", "Website data", By::Id),
    ("WebKit", "Website data", By::Id),
    ("Cookies", "Website data", By::Id),
    ("Containers", "Private data", By::Id),
    ("Group Containers", "Private data", By::Id),
    ("Application Scripts", "Scripts", By::Id),
    ("LaunchAgents", "Starts by itself", By::Id),
    ("LaunchDaemons", "Starts by itself", By::Id),
    ("PrivilegedHelperTools", "Helper", By::Id),
    ("Internet Plug-Ins", "Plug-in", By::Plugin),
    ("PreferencePanes", "Plug-in", By::Plugin),
    ("QuickLook", "Plug-in", By::Plugin),
    ("Services", "Plug-in", By::Plugin),
    ("Screen Savers", "Plug-in", By::Plugin),
    ("Input Methods", "Plug-in", By::Plugin),
];

/// "com.google.Chrome.beta" is another product, not a part of "com.google.Chrome".
const EDITIONS: [&str; 7] = ["for", "beta", "dev", "canary", "nightly", "alpha", "preview"];

/// Decides whether a file belongs to `app`. Only whole names count, so "Foo" never matches "Foo Pro",
/// and anything that fits another app better is left alone.
struct Match<'a> {
    app: &'a Installed,
    id: Option<String>,
    others: &'a [Installed],
}

impl<'a> Match<'a> {
    /// None when a second copy of the app is installed, which still needs the files.
    fn new(app: &'a Installed, others: &'a [Installed]) -> Option<Self> {
        let id = app.bundle_id.as_ref().map(|b| b.to_lowercase());
        let copy = others.iter().any(|o| id.is_some() && o.bundle_id.as_ref().map(|b| b.to_lowercase()) == id);
        (!copy).then_some(Self { app, id, others })
    }

    fn elsewhere(&self, name: &str) -> bool {
        self.others.iter().any(|o| {
            let closer = o.bundle_id.as_ref().map(|b| b.to_lowercase()).is_some_and(|b| {
                self.id.as_ref().is_none_or(|id| b.len() > id.len()) && (name == b || name.starts_with(&format!("{b}.")))
            });
            closer || o.names.iter().any(|n| n.to_lowercase() == name)
        })
    }

    fn by_id(&self, name: &str) -> bool {
        let edition = |rest: &str| EDITIONS.contains(&rest.split('.').next().unwrap_or(""));
        self.id.iter().chain(&self.app.parts).any(|id| {
            name == id
                || name.strip_prefix(&format!("{id}.")).is_some_and(|rest| !edition(rest))
                || (name.ends_with(&format!(".{id}")) && name.len() > id.len() + 1)
        })
    }

    fn by_name(&self, name: &str) -> bool {
        self.app.names.iter().any(|n| n.to_lowercase() == name)
    }

    fn by_report(&self, name: &str) -> bool {
        self.app.names.iter().any(|n| {
            let Some(rest) = name.strip_prefix(&n.to_lowercase()) else { return false };
            let date = |r: &str| r.starts_with("20") && r.len() > 10 && r.as_bytes()[4] == b'-';
            rest.strip_prefix('_').is_some_and(|r| r.len() >= 36 && (r.as_bytes()[8] == b'-' || date(r))) || rest.strip_prefix('-').is_some_and(date)
        })
    }

    fn fits(&self, file: &Path, by: By) -> bool {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let hit = match by {
            By::Id => self.by_id(&name) || self.app.groups.contains(&name),
            By::Name => self.by_id(&name) || self.by_name(&name),
            By::Report => return self.by_report(&name),
            By::Plugin => return apps::bundle_id(&file.to_string_lossy()).is_some_and(|b| self.by_id(&b.to_lowercase()) && !self.elsewhere(&b.to_lowercase())),
        };
        hit && !self.elsewhere(&name)
    }
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

/// Files in one Library folder that clearly belong to `app`.
fn leftovers(library: &Path, app: &Installed, others: &[Installed]) -> Vec<(PathBuf, &'static str)> {
    let Some(m) = Match::new(app, others) else { return vec![] };
    let mut out = vec![];
    for (folder, kind, by) in PLACES {
        for p in entries(&library.join(folder)) {
            let starts = folder.starts_with("Launch") && runs_from(&p, &app.id) && !m.elsewhere(&p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
            // A folder that Titan looks inside is never itself a leftover.
            let place = PLACES.iter().any(|(f, ..)| library.join(f) == p);
            if (m.fits(&p, by) || starts) && !place {
                out.push((p, kind));
            }
        }
        // "Google Chrome" keeps its data in "Google/Chrome".
        if by == By::Name {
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

/// Temporary files and caches macOS keeps outside the Library folders, and the folder all users share.
fn elsewhere_on_disk(app: &Installed, others: &[Installed]) -> Vec<(PathBuf, &'static str)> {
    let Some(m) = Match::new(app, others) else { return vec![] };
    let private = |which| {
        let mut b = [0u8; 1024];
        let n = unsafe { libc::confstr(which, b.as_mut_ptr().cast(), b.len()) };
        (n > 1 && n <= b.len()).then(|| PathBuf::from(String::from_utf8_lossy(&b[..n - 1]).into_owned()))
    };
    let temporary = [libc::_CS_DARWIN_USER_CACHE_DIR, libc::_CS_DARWIN_USER_TEMP_DIR].into_iter().filter_map(private);
    let mut out: Vec<_> = temporary.flat_map(|d| entries(&d).collect::<Vec<_>>()).filter(|p| m.fits(p, By::Id)).map(|p| (p, "Temporary files")).collect();
    out.extend(entries(Path::new("/Users/Shared")).filter(|p| m.fits(p, By::Name)).map(|p| (p, "Shared data")));
    out
}

/// Ids of the helpers and extensions inside an app, as long as they are clearly its own: many apps
/// carry the same borrowed parts, such as updaters.
fn parts(app: &Installed, others: &[Installed]) -> Vec<String> {
    let Some(id) = app.bundle_id.as_ref().map(|b| b.to_lowercase()) else { return vec![] };
    let maker = |b: &str| b.split('.').take(2).collect::<Vec<_>>().join(".");
    const HOSTS: [&str; 6] = ["com.github", "io.github", "org.sparkle-project", "com.electron", "com.apple", "com.google"];
    let alone = !HOSTS.contains(&maker(&id).as_str()) && !others.iter().any(|o| o.bundle_id.as_ref().is_some_and(|b| maker(&b.to_lowercase()) == maker(&id)));
    fn walk(dir: &Path, depth: u8, out: &mut Vec<String>) {
        for p in entries(dir).filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir())) {
            if p.extension().is_some_and(|e| e == "app" || e == "appex" || e == "xpc") {
                out.extend(apps::bundle_id(&p.to_string_lossy()));
            }
            if depth > 0 {
                walk(&p, depth - 1, out);
            }
        }
    }
    let mut found = vec![];
    for d in ["Library", "PlugIns", "Extensions", "XPCServices", "Helpers", "Frameworks", "SharedSupport"] {
        walk(&Path::new(&app.id).join("Contents").join(d), 6, &mut found);
    }
    let mut v: Vec<String> = found.into_iter().map(|b| b.to_lowercase()).filter(|b| b.starts_with(&format!("{id}.")) || (alone && maker(b) == maker(&id) && b.split('.').count() > 2)).collect();
    v.sort();
    v.dedup();
    v
}

/// The shared folders an app says it uses, from its signature.
fn declared_groups(app: &str) -> Vec<String> {
    let Ok(out) = Command::new("/usr/bin/codesign").args(["-d", "--entitlements", "-", "--xml", app]).output() else { return vec![] };
    let Some(d) = plist::Value::from_reader_xml(&out.stdout[..]).ok().and_then(|v| v.into_dictionary()) else { return vec![] };
    let list = d.get("com.apple.security.application-groups").and_then(|v| v.as_array()).into_iter().flatten();
    list.filter_map(|v| v.as_string()).map(str::to_lowercase).collect()
}

fn own_groups(app: &Installed, others: &[Installed]) -> Vec<String> {
    let mut mine = declared_groups(&app.id);
    mine.retain(|g| entries(&home().join("Library/Group Containers")).any(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == *g)));
    for o in others {
        if mine.is_empty() {
            break;
        }
        let theirs = declared_groups(&o.id);
        mine.retain(|g| !theirs.contains(g));
    }
    mine
}

/// True when a launchd file starts something inside the app.
fn runs_from(file: &Path, app: &str) -> bool {
    let Some(d) = plist::Value::from_file(file).ok().and_then(|v| v.into_dictionary()) else { return false };
    let first = d.get("ProgramArguments").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|v| v.as_string());
    let inside = |p: &str| p.strip_prefix(app).is_some_and(|r| r.starts_with('/'));
    first.is_some_and(inside) || text(&d, "Program").is_some_and(|p| inside(&p))
}

/// The app and every other one, macOS's own included, so a file of theirs is never taken for this app's.
fn find(id: &str) -> Result<(Installed, Vec<Installed>), String> {
    let mut app = installed().into_iter().find(|a| a.id == id).ok_or("That app is no longer installed.")?;
    let others: Vec<_> = openable().into_iter().filter(|a| a.id != id).collect();
    app.parts = parts(&app, &others);
    Ok((app, others))
}

pub fn is_installed(id: &str) -> bool {
    installed().iter().any(|a| a.id == id)
}

fn all_leftovers(app: &Installed, others: &[Installed]) -> Vec<(PathBuf, &'static str)> {
    let mut v = leftovers(&home().join("Library"), app, others);
    v.extend(leftovers(Path::new("/Library"), app, others));
    v.extend(elsewhere_on_disk(app, others));
    v
}

fn items(app: &Installed, others: &[Installed]) -> Vec<Item> {
    let mut items = vec![Item { path: app.id.clone(), kind: "App", size: Some(size(Path::new(&app.id))) }];
    for (p, kind) in all_leftovers(app, others) {
        let private = kind == "Private data" || kind == "Scripts";
        items.push(Item { size: (!private).then(|| size(&p)), path: p.to_string_lossy().into_owned(), kind });
    }
    items
}

/// What uninstalling would delete. The app itself comes first.
pub fn plan(id: &str) -> Result<Vec<Item>, String> {
    let (mut app, others) = find(id)?;
    app.groups = own_groups(&app, &others);
    Ok(items(&app, &others))
}

/// Closes the app, then deletes it and the chosen files for good. `chosen` is checked against a fresh
/// plan, so nothing outside it can be deleted.
pub fn uninstall(id: &str, chosen: &[String]) -> Result<Outcome, String> {
    let (mut app, others) = find(id)?;
    app.groups = own_groups(&app, &others);
    let wanted: HashSet<&String> = chosen.iter().collect();
    let (items, kept): (Vec<Item>, Vec<Item>) = items(&app, &others).into_iter().partition(|i| i.path == app.id || wanted.contains(&i.path));
    let only_copy = Match::new(&app, &others).is_some();

    apps::close_fully(&app.id, app.bundle_id.as_deref())?;
    for part in &app.parts {
        jobs::stop(&HashSet::new(), Some(part));
    }
    for i in items.iter().filter(|i| i.path.contains("/Library/LaunchAgents/")) {
        jobs::stop_file(Path::new(&i.path));
    }
    let at_login = startup::items_of(Path::new(&app.id));

    // One password question for everything that needs it. The app goes first: if that is refused,
    // nothing else has been touched.
    let (locked, open): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| erase::needs_admin(Path::new(&i.path)));
    let locked: Vec<&Path> = locked.iter().map(|i| Path::new(&i.path)).collect();
    let app_path = Path::new(&app.id);
    if locked.contains(&app_path) {
        erase::as_admin(&locked, &app.name);
    } else {
        erase::erase(app_path);
    }
    if erase::exists(app_path) {
        return Err(if locked.contains(&app_path) {
            format!("{} was not removed, because macOS did not get an administrator password. Its files are still here.", app.name)
        } else {
            format!("macOS did not let Titan delete {}. Allow Titan in System Settings > Privacy & Security > App Management, then try again.", app.name)
        });
    }
    if !locked.contains(&app_path) && !locked.is_empty() {
        erase::as_admin(&locked, &app.name);
    }
    for i in &at_login {
        let _ = startup::remove(i);
    }
    if only_copy {
        forget(&app);
    }
    for i in &open {
        let p = Path::new(&i.path);
        // macOS keeps settings in memory and would write them back.
        if i.kind == "Settings" && p.extension().is_some_and(|e| e == "plist") {
            if let Some(domain) = p.file_stem() {
                quiet(Command::new("/usr/bin/defaults").arg("delete").arg(domain));
            }
        }
        erase::erase(p);
    }

    // Some things come back a moment later, such as settings or a last crash report.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let mut all: Vec<PathBuf> = items.iter().map(|i| i.path.clone().into()).collect();
    for (p, _) in all_leftovers(&app, &others) {
        if !kept.iter().any(|k| Path::new(&k.path) == p) && !all.contains(&p) {
            all.push(p);
        }
    }
    for p in all.iter().filter(|p| erase::exists(p)) {
        erase::erase(p);
    }
    let (empty, failed): (Vec<&PathBuf>, Vec<&PathBuf>) = all.iter().filter(|p| erase::exists(p)).partition(|p| erase::only_a_marker(p));
    Ok(Outcome {
        freed: items.iter().filter(|i| !erase::exists(Path::new(&i.path))).filter_map(|i| i.size).sum(),
        failed: failed.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        empty: empty.len(),
    })
}

/// Clears what macOS itself remembers: the app's privacy permissions and its place in "Open With".
fn forget(app: &Installed) {
    if let Some(id) = &app.bundle_id {
        quiet(Command::new("/usr/bin/tccutil").args(["reset", "All", id]));
    }
    quiet(Command::new("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister").args(["-u", &app.id]));
}

fn quiet(c: &mut Command) {
    use std::process::Stdio;
    let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status();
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
            "Application Support/CrashReporter/Foo_DD5ED843-768C-58E1-8E04-B7E2CE8848AE.plist", "Application Support/CrashReporter/Foo Pro_DD5ED843-768C-58E1-8E04-B7E2CE8848AE.plist",
            "Logs/DiagnosticReports/Foo-2026-12-19-183612.ips", "Logs/DiagnosticReports/Foo-bar.ips", "Containers/com.acme.widget", "Group Containers/team1.shared",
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
            ["Application Support/CrashReporter/Foo_DD5ED843-768C-58E1-8E04-B7E2CE8848AE.plist", "Application Support/Foo", "Caches/com.acme.foo", "Caches/com.acme.foo.ShipIt", "Containers/com.acme.foo", "Group Containers/TEAM1.com.acme.foo", "LaunchAgents/x.plist", "Logs/DiagnosticReports/Foo-2026-12-19-183612.ips", "Preferences/com.acme.foo.plist"]
        );
        // With the ids of its parts and its own shared folder known, those go too.
        let (mut foo, others) = split(all.clone(), "Foo");
        foo.parts = vec!["com.acme.widget".into()];
        foo.groups = vec!["team1.shared".into()];
        let more: Vec<_> = leftovers(&lib, &foo, &others).into_iter().map(|(p, _)| p).collect();
        assert!(more.contains(&lib.join("Containers/com.acme.widget")) && more.contains(&lib.join("Group Containers/team1.shared")));
        assert_eq!(found(&lib, all.clone(), "Foo Pro"), ["Application Support/CrashReporter/Foo Pro_DD5ED843-768C-58E1-8E04-B7E2CE8848AE.plist", "Application Support/Foo Pro", "Preferences/com.acme.foo.pro.plist"]);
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
