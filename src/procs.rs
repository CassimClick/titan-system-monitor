//! Reads every process macOS lets us see and groups them under the app that owns them.

use serde::Serialize;
use std::collections::HashMap;
use std::time::Instant;

extern "C" {
    // Same call Activity Monitor relies on to tie helpers (e.g. Safari tabs) to their app.
    fn responsibility_get_pid_responsible_for_pid(pid: libc::pid_t) -> libc::pid_t;
}

#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: i32,
    /// Start time in mach ticks. With the pid it identifies a process even if the pid is reused.
    pub start: u64,
    pub uid: u32,
    pub path: String,
    /// The process macOS holds responsible for this one.
    pub owner: i32,
    /// "Memory" as Activity Monitor shows it, including compressed and swapped pages.
    pub mem: u64,
    /// Share of the whole machine, 0 to 100. None until two readings exist.
    pub cpu: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    App,
    Background,
    System,
}

#[derive(Clone, Debug)]
pub struct Group {
    /// The .app bundle path, or the executable path when there is no bundle.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub protected: bool,
    pub is_self: bool,
    pub procs: Vec<Proc>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub protected: bool,
    pub is_self: bool,
    pub mem: u64,
    pub cpu: Option<f32>,
    pub count: usize,
    /// Newest start time among the main processes, used to notice an app relaunching itself.
    pub start: u64,
}

impl Group {
    /// True for the app's own executables, false for things it merely launched.
    pub fn owns(&self, p: &Proc) -> bool {
        p.path == self.id || p.path.strip_prefix(&self.id).is_some_and(|r| r.starts_with('/'))
    }

    pub fn row(&self) -> Row {
        let cpus: Vec<f32> = self.procs.iter().filter_map(|p| p.cpu).collect();
        Row {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind,
            protected: self.protected,
            is_self: self.is_self,
            mem: self.procs.iter().map(|p| p.mem).sum(),
            cpu: (!cpus.is_empty()).then(|| cpus.iter().sum()),
            count: self.procs.len(),
            start: self.procs.iter().filter(|p| p.owner == p.pid).map(|p| p.start).max().unwrap_or(0),
        }
    }
}

fn rusage(pid: i32) -> Option<libc::rusage_info_v4> {
    unsafe {
        let mut r: libc::rusage_info_v4 = std::mem::zeroed();
        (libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, &mut r as *mut _ as *mut _) == 0).then_some(r)
    }
}

/// Start time of a live process, or None if it is gone.
pub fn start_of(pid: i32) -> Option<u64> {
    rusage(pid).map(|r| r.ri_proc_start_abstime)
}

fn path_of(pid: i32) -> Option<String> {
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr() as *mut _, buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

fn uid_of(pid: i32) -> Option<u32> {
    unsafe {
        let mut i: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        (libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, &mut i as *mut _ as *mut _, size) == size)
            .then_some(i.pbi_uid)
    }
}

fn all_pids() -> Vec<i32> {
    unsafe {
        let n = libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize;
        let mut v = vec![0i32; n + 64];
        let got = libc::proc_listallpids(v.as_mut_ptr() as *mut _, (v.len() * 4) as i32).max(0) as usize;
        v.truncate(got);
        v.retain(|p| *p > 0);
        v
    }
}

pub struct Scanner {
    prev: HashMap<i32, (u64, u64)>,
    prev_at: Option<Instant>,
    ns_per_tick: f64,
    cores: f64,
}

impl Scanner {
    pub fn new() -> Self {
        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }
        extern "C" {
            fn mach_timebase_info(info: *mut Timebase) -> i32;
        }
        let mut t = Timebase { numer: 1, denom: 1 };
        unsafe { mach_timebase_info(&mut t) };
        Self {
            prev: HashMap::new(),
            prev_at: None,
            ns_per_tick: t.numer as f64 / t.denom.max(1) as f64,
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()) as f64,
        }
    }

    /// Forget the last reading, so CPU is never averaged over a long idle gap.
    pub fn reset(&mut self) {
        self.prev.clear();
        self.prev_at = None;
    }

    /// Returns readable processes and how many macOS refused to describe.
    pub fn scan(&mut self) -> (Vec<Proc>, usize) {
        let now = Instant::now();
        let elapsed = self.prev_at.map(|t| (now - t).as_nanos() as f64);
        let (mut out, mut hidden) = (Vec::with_capacity(320), 0);
        let mut next = HashMap::with_capacity(320);
        for pid in all_pids() {
            let Some(r) = rusage(pid) else {
                hidden += 1;
                continue;
            };
            let Some(path) = path_of(pid) else { continue };
            let start = r.ri_proc_start_abstime;
            let used = r.ri_user_time + r.ri_system_time;
            let cpu = match (elapsed, self.prev.get(&pid)) {
                (Some(ns), Some((s, before))) if *s == start && ns > 0.0 => {
                    let busy = used.saturating_sub(*before) as f64 * self.ns_per_tick;
                    Some((busy / ns / self.cores * 100.0).min(100.0) as f32)
                }
                _ => None,
            };
            next.insert(pid, (start, used));
            let owner = unsafe { responsibility_get_pid_responsible_for_pid(pid) };
            out.push(Proc {
                pid,
                start,
                uid: uid_of(pid).unwrap_or(0),
                path,
                owner: if owner > 0 { owner } else { pid },
                mem: r.ri_phys_footprint,
                cpu,
            });
        }
        self.prev = next;
        self.prev_at = Some(now);
        (out, hidden)
    }
}

/// "/Applications/Foo.app/Contents/…/Bar.app/…" gives "/Applications/Foo.app".
fn bundle_of(path: &str) -> Option<&str> {
    let mut end = 0;
    for part in path.split('/') {
        end += part.len();
        if part.len() > 4 && part.ends_with(".app") {
            return Some(&path[..end]);
        }
        end += 1;
    }
    None
}

fn kind_of(id: &str) -> Kind {
    let bundle = id.ends_with(".app");
    let apple = ["/System/", "/usr/libexec/", "/usr/sbin/", "/sbin/", "/Library/Apple/"]
        .iter()
        .any(|p| id.starts_with(p));
    match (apple, bundle) {
        // Safari, Mail, System Settings and friends live under /System but are ordinary apps.
        (true, true) if id.contains("/Applications/") => Kind::App,
        (true, _) => Kind::System,
        (false, true) => Kind::App,
        (false, false) => Kind::Background,
    }
}

fn display_name(id: &str) -> String {
    let versionish = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    // Some tools are installed as ".../claude/versions/2.1.0": show "claude", not "2.1.0".
    id.rsplit('/')
        .find(|s| !s.is_empty() && !versionish(s) && !matches!(*s, "versions" | "bin"))
        .or_else(|| id.rsplit('/').next())
        .unwrap_or(id)
        .trim_end_matches(".app")
        .to_string()
}

pub fn proc_name(path: &str) -> String {
    display_name(path)
}

pub fn group(procs: Vec<Proc>, my_pid: i32, my_uid: u32) -> Vec<Group> {
    let paths: HashMap<i32, String> = procs.iter().map(|p| (p.pid, p.path.clone())).collect();
    let mut map: HashMap<String, Vec<Proc>> = HashMap::new();
    for p in procs {
        let owner = paths.get(&p.owner).map(String::as_str);
        let id = owner
            .and_then(bundle_of)
            .or_else(|| bundle_of(&p.path))
            .or(owner)
            .unwrap_or(&p.path)
            .to_string();
        map.entry(id).or_default().push(p);
    }
    map.into_iter()
        .map(|(id, mut procs)| {
            procs.sort_by(|a, b| b.mem.cmp(&a.mem));
            let kind = kind_of(&id);
            let mut g = Group { name: display_name(&id), kind, protected: false, is_self: false, procs, id };
            g.is_self = g.procs.iter().any(|p| p.pid == my_pid && g.owns(p));
            let foreign = g.procs.iter().any(|p| g.owns(p) && p.uid != my_uid);
            g.protected = kind == Kind::System || g.is_self || foreign;
            g
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: i32, owner: i32, path: &str) -> Proc {
        Proc { pid, start: pid as u64, uid: 501, path: path.into(), owner, mem: 100, cpu: Some(1.0) }
    }
    fn find<'a>(g: &'a [Group], name: &str) -> &'a Group {
        g.iter().find(|g| g.name == name).unwrap_or_else(|| panic!("no group {name}"))
    }

    #[test]
    fn helpers_join_their_app() {
        let g = group(
            vec![
                p(10, 10, "/Applications/Foo.app/Contents/MacOS/Foo"),
                p(11, 10, "/Applications/Foo.app/Contents/Frameworks/Foo Helper.app/Contents/MacOS/Foo Helper"),
                p(12, 10, "/System/Library/Frameworks/WebKit.framework/com.apple.WebKit.WebContent"),
            ],
            1,
            501,
        );
        assert_eq!(g.len(), 1);
        let r = g[0].row();
        assert_eq!((r.name.as_str(), r.count, r.mem, r.kind), ("Foo", 3, 300, Kind::App));
        assert_eq!(r.cpu, Some(3.0));
        assert!(!r.protected);
        assert!(!g[0].owns(&g[0].procs[2]), "launched, not owned");
    }

    #[test]
    fn similar_paths_are_not_owned() {
        let g = group(vec![p(10, 10, "/Applications/Foo.app/Contents/MacOS/Foo")], 1, 501);
        assert!(!g[0].owns(&p(2, 2, "/Applications/Foo.app.old/x")));
        assert!(g[0].owns(&p(2, 2, "/Applications/Foo.app/Contents/x")));
    }

    #[test]
    fn system_things_are_protected_but_apple_apps_are_not() {
        let g = group(
            vec![
                p(1, 1, "/sbin/launchd"),
                p(2, 2, "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder"),
                p(3, 3, "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari"),
                p(4, 4, "/opt/homebrew/bin/node"),
            ],
            99,
            501,
        );
        assert!(find(&g, "launchd").protected);
        assert!(find(&g, "Finder").protected);
        assert!(!find(&g, "Safari").protected);
        assert_eq!(find(&g, "Safari").kind, Kind::App);
        assert_eq!(find(&g, "node").kind, Kind::Background);
    }

    #[test]
    fn self_and_other_users_are_protected() {
        let mut other = p(5, 5, "/opt/tool");
        other.uid = 0;
        let g = group(vec![p(7, 7, "/Applications/Titan.app/Contents/MacOS/titan"), other], 7, 501);
        assert!(find(&g, "Titan").protected && find(&g, "Titan").is_self);
        assert!(find(&g, "tool").protected);
    }

    #[test]
    fn version_folders_get_a_readable_name() {
        assert_eq!(display_name("/Users/a/.local/share/claude/versions/2.1.3"), "claude");
        assert_eq!(display_name("/Applications/Visual Studio Code.app"), "Visual Studio Code");
    }

    #[test]
    fn live_scan_sees_this_process() {
        let mut s = Scanner::new();
        s.scan();
        let t = Instant::now();
        let mut x = 0u64;
        while t.elapsed().as_millis() < 300 {
            x = std::hint::black_box(x.wrapping_add(1));
        }
        let (procs, _) = s.scan();
        let me = procs.iter().find(|p| p.pid == std::process::id() as i32).expect("self visible");
        assert!(me.mem > 100_000);
        // One busy thread should read as roughly one core's share of the machine.
        let share = 100.0 / s.cores as f32;
        let cpu = me.cpu.unwrap();
        assert!(cpu > share * 0.5 && cpu < share * 2.5, "cpu {cpu}, one core {share}");
    }
}
