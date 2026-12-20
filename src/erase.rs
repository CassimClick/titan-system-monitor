//! Deletes files for good. Nothing here uses the Trash, so callers decide first and delete second.

use std::ffi::CString;
use std::os::macos::fs::MetadataExt;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path};
use std::process::Command;

pub fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// The last check before anything is deleted: a full path to one thing inside a known kind of folder,
/// never a folder that macOS or other apps share.
fn allowed(p: &Path) -> bool {
    let plain = p.is_absolute() && p.components().skip(1).all(|c| matches!(c, Component::Normal(_)));
    let home = std::env::var_os("HOME").unwrap_or_default();
    let deeper = |root: &Path, by: usize| p.strip_prefix(root).is_ok_and(|r| r.components().count() >= by);
    let home = Path::new(&home);
    plain
        && (deeper(&home.join("Library"), 2) && home.components().count() > 1
            || deeper(Path::new("/Library"), 2)
            || deeper(Path::new("/Users/Shared"), 1)
            || deeper(Path::new("/private/var/folders"), 4)
            || deeper(Path::new("/var/folders"), 4)
            || (p.extension().is_some_and(|e| e == "app") && (deeper(Path::new("/Applications"), 1) || deeper(&home.join("Applications"), 1))))
}

/// Deletes as much as macOS allows and carries on past anything it refuses. Links are deleted, not followed.
pub fn erase(p: &Path) {
    if allowed(p) {
        wipe(p);
    }
}

fn wipe(p: &Path) {
    let Ok(m) = p.symlink_metadata() else { return };
    let attempt = || if m.is_dir() { std::fs::remove_dir(p) } else { std::fs::remove_file(p) };
    if m.is_dir() {
        if m.permissions().mode() & 0o700 != 0o700 {
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700));
        }
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            wipe(&e.path());
        }
    }
    if attempt().is_err() && m.st_flags() != 0 {
        // Files locked in Finder's Get Info window.
        if let Ok(c) = CString::new(p.as_os_str().as_bytes()) {
            unsafe { libc::lchflags(c.as_ptr(), 0) };
        }
        let _ = attempt();
    }
}

/// True when some of it belongs to the system administrator.
pub fn needs_admin(p: &Path) -> bool {
    let uid = unsafe { libc::getuid() };
    let writable = |d: &Path| CString::new(d.as_os_str().as_bytes()).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 });
    fn inside(d: &Path, uid: u32, writable: &dyn Fn(&Path) -> bool) -> bool {
        let Ok(m) = d.symlink_metadata() else { return false };
        m.is_dir() && ((m.st_uid() != uid && !writable(d)) || std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| inside(&e.path(), uid, writable)))
    }
    exists(p) && (p.parent().is_some_and(|d| !writable(d)) || inside(p, uid, &writable))
}

/// Stops at the first path if it cannot be deleted. That one is the app.
const ADMIN: &str = "first=1; for p in \"$@\"; do \
case \"$p\" in /Library/LaunchDaemons/*.plist) /bin/launchctl bootout system \"$p\" 2>/dev/null;; esac; \
/usr/bin/chflags -hR nouchg \"$p\" 2>/dev/null; /bin/rm -rf -- \"$p\" 2>/dev/null; \
if [ $first = 1 ] && [ -e \"$p\" ]; then exit 1; fi; first=0; done; exit 0";

/// macOS asks for the password in its own window. Titan never sees it.
pub fn as_admin(paths: &[&Path], app: &str) {
    if paths.is_empty() || !paths.iter().all(|p| allowed(p)) {
        return;
    }
    let script = "on run argv\nset c to \"/bin/sh -c \" & quoted form of (item 2 of argv) & \" titan\"\nrepeat with i from 3 to count of argv\nset c to c & \" \" & quoted form of (item i of argv)\nend repeat\ndo shell script c with prompt (item 1 of argv) with administrator privileges\nend run";
    let question = format!("Titan needs an administrator password to delete {app} for good.");
    let _ = Command::new("/usr/bin/osascript").arg("-e").arg(script).arg(question).arg(ADMIN).args(paths).output();
}

/// macOS keeps one small file in an app's private folder that nobody may delete. The data is gone.
pub fn only_a_marker(p: &Path) -> bool {
    let Ok(dir) = std::fs::read_dir(p) else { return false };
    let names: Vec<_> = dir.flatten().map(|e| e.file_name()).collect();
    p.parent().and_then(|d| d.file_name()).is_some_and(|n| n == "Containers" || n == "Group Containers")
        && names.iter().all(|n| n == ".com.apple.containermanagerd.metadata.plist")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temp(tag: &str) -> Temp {
        let d = std::env::temp_dir().join(format!("titan-erase-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Temp(d)
    }

    #[test]
    fn shared_folders_are_never_deleted() {
        let home = std::env::var("HOME").unwrap();
        let no = ["/", "/Applications", "/Library", "/Library/Caches", "/Users/Shared", "/System/Library/x/y", "/Applications/Foo", "/Applications/../Library/a/b", "Library/a/b", "/usr/local/bin/x", "/private/var/folders/a/b"];
        assert!(no.iter().all(|p| !allowed(Path::new(p))));
        for p in ["", "/Library", "/Library/Caches", "/Documents/x/y", "/.ssh/id"] {
            assert!(!allowed(Path::new(&format!("{home}{p}"))), "{p}");
        }
        assert!(allowed(Path::new(&format!("{home}/Library/Caches/com.foo"))));
        assert!(["/Applications/Foo.app", "/Applications/Suite/Foo.app", "/Library/LaunchDaemons/a.plist"].iter().all(|p| allowed(Path::new(p))));
    }

    #[test]
    fn deletes_awkward_files_but_never_follows_links() {
        let t = temp("wipe");
        let (gone, safe) = (t.0.join("gone"), t.0.join("safe"));
        std::fs::create_dir_all(gone.join("locked/deep")).unwrap();
        std::fs::create_dir_all(&safe).unwrap();
        std::fs::write(safe.join("keep.txt"), "x").unwrap();
        std::fs::write(gone.join("locked/deep/a"), "x").unwrap();
        std::fs::write(gone.join("flag"), "x").unwrap();
        std::os::unix::fs::symlink(&safe, gone.join("link")).unwrap();
        assert!(Command::new("/usr/bin/chflags").arg("uchg").arg(gone.join("flag")).status().unwrap().success());
        std::fs::set_permissions(gone.join("locked/deep"), std::fs::Permissions::from_mode(0o500)).unwrap();
        assert!(!needs_admin(&gone) && needs_admin(Path::new("/Library/LaunchDaemons")) && !needs_admin(Path::new("/nowhere/at/all")));
        erase(&gone);
        assert!(!exists(&gone) && safe.join("keep.txt").exists());
    }

    #[test]
    fn the_password_step_deletes_exactly_what_it_is_given() {
        // The same script, run without a password on files of our own.
        let t = temp("admin");
        let odd = ["a b's \"x\" $HOME;.app", "-rf", "line\nbreak"].map(|n| t.0.join(n));
        for p in odd.iter().chain([&t.0.join("keep")]) {
            std::fs::create_dir_all(p.join("in")).unwrap();
        }
        assert!(Command::new("/bin/sh").args(["-c", ADMIN, "titan"]).args(&odd).status().unwrap().success());
        assert!(odd.iter().all(|p| !exists(p)) && t.0.join("keep/in").exists());
    }
}
