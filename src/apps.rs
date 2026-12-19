//! App icons, and quitting things safely.

use crate::jobs;
use crate::procs::{self, Group, Kind, Proc, Scanner};
use objc2::{rc::autoreleasepool, AnyThread};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// The Finder icon for an app, as PNG bytes.
pub fn icon_png(path: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let img = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
        let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 64.0));
        let cg = unsafe { img.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
        let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(data.to_vec())
    })
}

/// The app's own processes, without programs it merely launched.
pub fn targets(g: &Group) -> Vec<&Proc> {
    g.procs.iter().filter(|p| g.owns(p)).collect()
}

pub fn alive(p: &Proc) -> bool {
    procs::start_of(p.pid) == Some(p.start)
}

fn signal(p: &Proc, sig: i32) -> bool {
    // Checked right before sending, so a reused pid is never hit.
    alive(p) && unsafe { libc::kill(p.pid, sig) == 0 }
}

/// Asks politely. The app may show a "save changes?" window, or decide to stay in the menu bar.
pub fn quit(g: &Group) -> Result<(), String> {
    if g.protected {
        return Err(protected(g));
    }
    let targets: Vec<&Proc> = targets(g).into_iter().filter(|p| alive(p) && p.owner == p.pid).collect();
    let mut asked = false;
    if g.kind == Kind::App {
        autoreleasepool(|_| {
            for p in &targets {
                if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(p.pid) {
                    asked |= app.terminate();
                }
            }
        });
    }
    if !asked {
        for p in &targets {
            asked |= signal(p, libc::SIGTERM);
        }
    }
    asked.then_some(()).ok_or_else(|| format!("{} has already closed.", g.name))
}

fn protected(g: &Group) -> String {
    format!("{} is protected, because closing it could disrupt your Mac.", g.name)
}

fn running(id: &str) -> Option<Group> {
    let (me, uid) = (std::process::id() as i32, unsafe { libc::getuid() });
    procs::group(Scanner::new().scan().0, me, uid).into_iter().find(|g| g.id == id)
}

pub fn bundle_id(app: &str) -> Option<String> {
    let info = plist::Value::from_file(format!("{app}/Contents/Info.plist")).ok()?;
    Some(info.as_dictionary()?.get("CFBundleIdentifier")?.as_string()?.to_string())
}

/// Ends an app and everything it started, and makes sure it stays closed: launchd jobs that would
/// start it again are switched off first, and it only counts as closed after staying gone a while.
pub fn close_fully(id: &str, bundle_id: Option<&str>) -> Result<(), String> {
    let me = std::process::id() as i32;
    let began = Instant::now();
    let mut quiet_since: Option<Instant> = None;
    let mut first = true;
    loop {
        match running(id) {
            Some(g) => {
                if g.protected {
                    return Err(protected(&g));
                }
                if began.elapsed() > Duration::from_secs(8) {
                    return Err(format!("{} keeps starting again. Something else on your Mac is opening it.", g.name));
                }
                quiet_since = None;
                jobs::stop(&g.procs.iter().map(|p| p.pid).collect::<HashSet<_>>(), bundle_id);
                for p in g.procs.iter().filter(|p| p.pid != me) {
                    signal(p, libc::SIGKILL);
                }
            }
            None => {
                if first {
                    jobs::stop(&HashSet::new(), bundle_id);
                }
                if quiet_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(900) {
                    return Ok(());
                }
            }
        }
        first = false;
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Stops one process inside a group.
pub fn stop_process(g: &Group, pid: i32, start: u64, force: bool) -> Result<(), String> {
    let p = g.procs.iter().find(|p| p.pid == pid && p.start == start).ok_or("That process has already closed.")?;
    if g.protected || p.uid != unsafe { libc::getuid() } {
        return Err("That process is protected.".into());
    }
    signal(p, if force { libc::SIGKILL } else { libc::SIGTERM })
        .then_some(())
        .ok_or_else(|| "That process has already closed.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn group_for(pid: i32, start: u64, protected: bool) -> Group {
        let uid = unsafe { libc::getuid() };
        let proc_ = |pid, start, path: &str| Proc { pid, start, uid, path: path.into(), owner: pid, mem: 1, cpu: None };
        Group {
            id: "/bin/sleep".into(),
            name: "sleep".into(),
            kind: Kind::Background,
            protected,
            is_self: false,
            procs: vec![proc_(pid, start, "/bin/sleep"), proc_(1, 1, "/opt/launched-by-it")],
        }
    }

    #[test]
    fn quit_respects_guards() {
        let mut child = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let pid = child.id() as i32;
        let start = procs::start_of(pid).unwrap();
        assert_eq!(targets(&group_for(pid, start, false)).len(), 1);
        assert!(quit(&group_for(pid, start, true)).is_err(), "protected must refuse");
        assert!(quit(&group_for(pid, start + 1, false)).is_err(), "reused pid must refuse");
        assert!(child.try_wait().unwrap().is_none(), "still running after refusals");
        quit(&group_for(pid, start, false)).unwrap();
        assert!(!child.wait().unwrap().success());
    }

    #[test]
    fn closing_fully_refuses_system_parts_and_accepts_closed_apps() {
        assert!(close_fully("/System/Library/CoreServices/Finder.app", None).is_err());
        assert!(close_fully("/Applications/Not There.app", None).is_ok());
    }

    #[test]
    fn finder_icon_is_a_small_png() {
        let png = icon_png("/System/Library/CoreServices/Finder.app").unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(png.len() < 60_000, "{} bytes", png.len());
    }
}
