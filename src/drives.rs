//! The drives a person would see in Finder: the Mac's own, then anything attached.

use core_foundation::{base::{CFRelease, CFType, TCFType}, boolean::CFBoolean, dictionary::{CFDictionary, CFDictionaryRef}, string::CFString};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};

#[derive(Clone, Debug, Serialize)]
pub struct Drive {
    /// Where it is mounted.
    pub id: String,
    pub name: String,
    /// "built-in", "usb", "card", "image", "network" or "external"
    pub kind: &'static str,
    pub total: u64,
    pub free: u64,
    pub read_only: bool,
}

#[link(name = "DiskArbitration", kind = "framework")]
extern "C" {
    fn DASessionCreate(alloc: *const c_void) -> *const c_void;
    fn DADiskCreateFromBSDName(alloc: *const c_void, session: *const c_void, name: *const c_char) -> *const c_void;
    fn DADiskCopyDescription(disk: *const c_void) -> CFDictionaryRef;
}

/// What macOS knows about a device such as "disk4s1": its volume name, how it is connected, and
/// whether it is inside the Mac.
fn describe(device: &str) -> (Option<String>, String, bool) {
    let none = (None, String::new(), false);
    let Ok(bsd) = CString::new(device.trim_start_matches("/dev/")) else { return none };
    unsafe {
        let session = DASessionCreate(std::ptr::null());
        if session.is_null() {
            return none;
        }
        let disk = DADiskCreateFromBSDName(std::ptr::null(), session, bsd.as_ptr());
        let raw = if disk.is_null() { std::ptr::null() } else { DADiskCopyDescription(disk) };
        if !disk.is_null() {
            CFRelease(disk);
        }
        CFRelease(session);
        if raw.is_null() {
            return none;
        }
        let d: CFDictionary<CFString, CFType> = CFDictionary::wrap_under_create_rule(raw);
        let text = |k: &str| d.find(CFString::new(k)).and_then(|v| v.downcast::<CFString>()).map(|s| s.to_string());
        let inside = d.find(CFString::new("DADeviceInternal")).and_then(|v| v.downcast::<CFBoolean>()).is_some_and(bool::from);
        (text("DAVolumeName"), text("DADeviceProtocol").unwrap_or_default(), inside)
    }
}

fn kind(protocol: &str, inside: bool) -> &'static str {
    match protocol {
        "Virtual Interface" | "Disk Image" => "image",
        "Secure Digital" => "card",
        "USB" => "usb",
        _ if inside => "built-in",
        _ => "external",
    }
}

fn text(c: &[c_char]) -> String {
    unsafe { CStr::from_ptr(c.as_ptr()) }.to_string_lossy().into_owned()
}

/// Every mounted file system, from the kernel's own list, so a network drive that has stopped
/// answering cannot hold Titan up.
fn mounts() -> Vec<libc::statfs> {
    unsafe {
        let n = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if n <= 0 {
            return vec![];
        }
        // Room for a few that appear in between.
        let mut v: Vec<libc::statfs> = Vec::with_capacity(n as usize + 8);
        let bytes = v.capacity() * std::mem::size_of::<libc::statfs>();
        let n = libc::getfsstat(v.as_mut_ptr(), bytes as i32, libc::MNT_NOWAIT);
        v.set_len((n.max(0) as usize).min(v.capacity()));
        v
    }
}

/// Finder hides these too: macOS's own helper volumes and the folders it mounts on demand.
fn shown(flags: u32, mounted_on: &str, total: u64) -> bool {
    mounted_on == "/" || (flags & libc::MNT_DONTBROWSE as u32 == 0 && !mounted_on.starts_with("/System/") && total > 0)
}

/// Remembers what each device is, which never changes while it stays mounted.
#[derive(Default)]
pub struct Drives(HashMap<(String, String), (String, &'static str)>);

impl Drives {
    /// `main` is the size and free space of the Mac's own drive.
    pub fn read(&mut self, main: (u64, u64)) -> Vec<Drive> {
        let mut seen = HashMap::new();
        let mut out = vec![];
        for m in mounts() {
            let (device, id) = (text(&m.f_mntfromname), text(&m.f_mntonname));
            let root = id == "/";
            let block = m.f_bsize as u64;
            if !shown(m.f_flags, &id, m.f_blocks) {
                continue;
            }
            let local = m.f_flags & libc::MNT_LOCAL as u32 != 0;
            let key = (device, id.clone());
            let (name, kind) = self.0.remove(&key).unwrap_or_else(|| {
                let (label, protocol, inside) = if local { describe(&key.0) } else { Default::default() };
                let folder = id.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("Macintosh HD").to_string();
                (label.unwrap_or(folder), if !local { "network" } else if root { "built-in" } else { kind(&protocol, inside) })
            });
            seen.insert(key, (name.clone(), kind));
            let (total, free) = if root { main } else { (m.f_blocks * block, m.f_bavail * block) };
            // The system half of the main drive is always read-only, which says nothing about the drive.
            out.push(Drive { id, name, kind, total, free, read_only: !root && m.f_flags & libc::MNT_RDONLY as u32 != 0 });
        }
        self.0 = seen;
        out.sort_by_key(|d| (d.id != "/", d.kind == "image", d.name.to_lowercase()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_comes_first_and_helper_volumes_stay_hidden() {
        let mut d = Drives::default();
        let all = d.read((1000, 250));
        assert_eq!((all[0].id.as_str(), all[0].kind, all[0].total, all[0].free, all[0].read_only), ("/", "built-in", 1000, 250, false));
        assert!(!all[0].name.is_empty() && !all[0].name.contains('/'));
        assert!(all.iter().skip(1).all(|d| !d.id.starts_with("/System") && d.id != "/dev" && d.total >= d.free));
        assert_eq!(d.0.len(), all.len(), "only what is mounted is remembered");
    }

    #[test]
    fn hidden_and_empty_mounts_are_skipped() {
        let hide = libc::MNT_DONTBROWSE as u32;
        assert!(shown(hide, "/", 10));
        assert!(shown(0, "/Volumes/Stick", 10));
        assert!(!shown(hide, "/Volumes/Stick", 10));
        assert!(!shown(0, "/System/Volumes/VM", 10));
        assert!(!shown(0, "/net", 0));
    }

    #[test]
    fn kinds() {
        assert_eq!(kind("USB", false), "usb");
        assert_eq!(kind("Secure Digital", true), "card");
        assert_eq!(kind("Virtual Interface", false), "image");
        assert_eq!(kind("PCI-Express", false), "external");
        assert_eq!(kind("Apple Fabric", true), "built-in");
    }
}
