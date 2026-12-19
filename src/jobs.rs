//! launchd is the part of macOS that starts helpers and starts them again when they are killed.
//! Closing an app for good means switching its jobs off first.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};

fn domain() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}

/// "PID  Status  Label" lines to (pid, label).
fn parse(list: &str) -> Vec<(Option<i32>, String)> {
    list.lines()
        .skip(1)
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some((p.next()?.parse().ok(), (p.next()?, p.next()?.to_string()).1))
        })
        .collect()
}

/// Jobs that run one of these processes, or are named after the app.
fn matching(list: &str, pids: &HashSet<i32>, bundle_id: Option<&str>) -> Vec<String> {
    parse(list)
        .into_iter()
        .filter(|(pid, label)| {
            // "application.…" is only a record of an app being open, and Apple's jobs are never touched.
            if label.starts_with("application.") || label.starts_with("com.apple.") {
                return false;
            }
            let named = bundle_id.is_some_and(|b| label == b || label.strip_prefix(b).is_some_and(|r| r.starts_with('.')));
            named || pid.is_some_and(|p| pids.contains(&p))
        })
        .map(|(_, label)| label)
        .collect()
}

/// Switches the app's jobs off until the next login.
pub fn stop(pids: &HashSet<i32>, bundle_id: Option<&str>) {
    let Ok(out) = Command::new("/bin/launchctl").arg("list").output() else { return };
    for label in matching(&String::from_utf8_lossy(&out.stdout), pids, bundle_id) {
        quiet(&["bootout", &format!("{}/{label}", domain())]);
    }
}

/// Switches off the job described by a file, before the file is removed.
pub fn stop_file(plist: &Path) {
    quiet(&["bootout", &domain(), &plist.to_string_lossy()]);
}

/// Jobs the user, or an app, has switched on or off for good. A file's own setting counts otherwise.
pub fn switched() -> Vec<(String, bool)> {
    let out = Command::new("/bin/launchctl").args(["print-disabled", &domain()]).output();
    out.map(|o| parse_switched(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

/// `"label" => enabled` lines. macOS 13 and older say `false`, meaning "not disabled".
fn parse_switched(text: &str) -> Vec<(String, bool)> {
    text.lines()
        .filter_map(|l| {
            let (label, state) = l.trim().split_once(" => ")?;
            Some((label.trim_matches('"').to_string(), matches!(state, "enabled" | "false")))
        })
        .collect()
}

/// Lets a job start at login, or stops it from doing so. Does not touch it now.
pub fn switch(label: &str, on: bool) {
    quiet(&[if on { "enable" } else { "disable" }, &format!("{}/{label}", domain())]);
}

fn quiet(args: &[&str]) {
    let _ = Command::new("/bin/launchctl").args(args).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_spellings_of_switched_off() {
        let new = "\tdisabled services = {\n\t\t\"a.b\" => enabled\n\t\t\"c@1\" => disabled\n\t}\n";
        assert_eq!(parse_switched(new), [("a.b".to_string(), true), ("c@1".to_string(), false)]);
        assert_eq!(parse_switched("\"a\" => false\n\"b\" => true"), [("a".to_string(), true), ("b".to_string(), false)]);
    }

    #[test]
    fn finds_only_the_apps_own_jobs() {
        let list = "PID\tStatus\tLabel\n10\t-9\tcom.foo.agent\n11\t0\tapplication.com.foo.1.2\n12\t0\tcom.apple.thing\n-\t0\tcom.foo.app.helper\n-\t0\tcom.foo.apple\n20\t0\torg.other\n";
        let pids = HashSet::from([10, 11, 12]);
        assert_eq!(matching(list, &pids, Some("com.foo.app")), ["com.foo.agent", "com.foo.app.helper"]);
        assert!(matching(list, &HashSet::new(), None).is_empty());
    }
}
