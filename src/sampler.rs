//! One background thread that reads the hardware, keeps a short history and feeds open windows.

use crate::drives::{Drive, Drives};
use crate::procs::{self, Group, Row, Scanner};
use macmon::{Metrics, Sampler};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const ACTIVE: Duration = Duration::from_secs(2);
const IDLE: Duration = Duration::from_secs(5);
const HISTORY_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Default, Serialize)]
pub struct Tier {
    label: String,
    active: f32,
    mhz: u32,
    cores: Vec<f32>,
}

#[derive(Clone, Default, Serialize)]
pub struct Stats {
    pub t: u64,
    pub cpu: f32,
    tiers: Vec<Tier>,
    gpu: f32,
    pub temp: Option<f32>,
    gpu_temp: Option<f32>,
    fans: Vec<u32>,
    watts: f32,
    mem_total: u64,
    pub mem_used: u64,
    mem_app: u64,
    mem_wired: u64,
    mem_compressed: u64,
    swap: u64,
    /// 0 normal, 1 warning, 2 critical
    pressure: Option<u8>,
    disk_total: u64,
    disk_free: u64,
    drives: Vec<Drive>,
    disk_read: Option<u64>,
    disk_write: Option<u64>,
    net_in: Option<u64>,
    net_out: Option<u64>,
    uptime: Option<u64>,
    battery: Option<u8>,
    charging: bool,
}

impl Stats {
    pub fn mem_pct(&self) -> f32 {
        self.mem_used as f32 / self.mem_total.max(1) as f32 * 100.0
    }
}

#[derive(Clone, Serialize)]
pub struct Point {
    t: u64,
    cpu: f32,
    gpu: f32,
    mem: f32,
    temp: Option<f32>,
    disk_read: u64,
    disk_write: u64,
    net_in: u64,
    net_out: u64,
}

#[derive(Clone, Serialize)]
pub struct Tick {
    pub stats: Stats,
    pub rows: Vec<Row>,
    pub hidden: usize,
}

#[derive(Default)]
pub struct Shared {
    pub last: Mutex<Option<Tick>>,
    pub groups: Mutex<Vec<Group>>,
    pub history: Mutex<VecDeque<Point>>,
    /// Labels of windows the user can currently see.
    visible: Mutex<Vec<String>>,
    wake: Condvar,
    /// Set to ask for a fresh reading now, e.g. just after something was quit.
    nudged: AtomicBool,
}

impl Shared {
    pub fn nudge(&self) {
        let _guard = self.visible.lock().unwrap();
        self.nudged.store(true, Ordering::SeqCst);
        self.wake.notify_all();
    }

    pub fn set_visible(&self, label: &str, on: bool) {
        let mut v = self.visible.lock().unwrap();
        let had = v.iter().any(|l| l == label);
        if on && !had {
            v.push(label.into());
            self.wake.notify_all();
        } else if !on && had {
            v.retain(|l| l != label);
        }
    }
}

struct MemParts {
    app: u64,
    wired: u64,
    compressed: u64,
}

/// The same split Activity Monitor shows.
fn mem_parts() -> Option<MemParts> {
    extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
    }
    static HOST: std::sync::OnceLock<libc::mach_port_t> = std::sync::OnceLock::new();
    unsafe {
        let host = *HOST.get_or_init(|| mach_host_self());
        let mut s: libc::vm_statistics64 = std::mem::zeroed();
        let mut n = (std::mem::size_of_val(&s) / 4) as u32;
        if libc::host_statistics64(host, libc::HOST_VM_INFO64, &mut s as *mut _ as *mut _, &mut n) != 0 {
            return None;
        }
        let page = libc::sysconf(libc::_SC_PAGESIZE) as u64;
        Some(MemParts {
            app: (s.internal_page_count as u64).saturating_sub(s.purgeable_count as u64) * page,
            wired: s.wire_count as u64 * page,
            compressed: s.compressor_page_count as u64 * page,
        })
    }
}

/// Total and free bytes on the main drive.
fn disk() -> (u64, u64) {
    for path in [c"/System/Volumes/Data", c"/"] {
        unsafe {
            let mut s: libc::statfs = std::mem::zeroed();
            if libc::statfs(path.as_ptr(), &mut s) == 0 {
                return (s.f_blocks * s.f_bsize as u64, s.f_bavail * s.f_bsize as u64);
            }
        }
    }
    (0, 0)
}

fn stats(m: Metrics, drives: &mut Drives) -> Stats {
    let parts = mem_parts();
    let (disk_total, disk_free) = disk();
    let (app, wired, compressed) = parts.map_or((0, 0, 0), |p| (p.app, p.wired, p.compressed));
    let sum = app + wired + compressed;
    Stats {
        t: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        cpu: m.cpu_active_ratio * 100.0,
        tiers: m
            .cpu_tiers
            .iter()
            .map(|t| Tier {
                label: t.label.clone(),
                active: t.active_ratio * 100.0,
                mhz: t.freq_mhz,
                cores: t.cores.iter().map(|c| c.active_ratio * 100.0).collect(),
            })
            .collect(),
        gpu: m.gpu_active_ratio * 100.0,
        temp: m.temp.cpu_temp_avg,
        gpu_temp: m.temp.gpu_temp_avg,
        fans: m.fans.iter().map(|f| f.rpm).collect(),
        watts: m.sys_power.max(m.chip_power),
        mem_total: m.memory.ram_total,
        mem_used: if sum > 0 { sum } else { m.memory.ram_usage },
        mem_app: app,
        mem_wired: wired,
        mem_compressed: compressed,
        swap: m.memory.swap_usage,
        pressure: m.memory.pressure_level,
        disk_total,
        disk_free,
        drives: drives.read((disk_total, disk_free)),
        disk_read: m.disk_read,
        disk_write: m.disk_write,
        net_in: m.net_in,
        net_out: m.net_out,
        uptime: m.uptime,
        battery: m.battery_percent,
        charging: m.battery_charging.unwrap_or(false),
    }
}

pub fn run(app: AppHandle) {
    let shared = app.state::<Shared>();
    let me = std::process::id() as i32;
    let uid = unsafe { libc::getuid() };
    let mut hw = match Sampler::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Titan cannot read the hardware sensors: {e}");
            return;
        }
    };
    let mut scanner = Scanner::new();
    let mut drives = Drives::default();
    std::thread::sleep(Duration::from_millis(400));
    loop {
        let began = Instant::now();
        let seen = shared.visible.lock().unwrap().clone();
        let mut warming = false;
        objc2::rc::autoreleasepool(|_| {
            let m = match hw.get_metrics_now() {
                Ok(m) => m,
                Err(e) => return eprintln!("reading failed: {e}"),
            };
            let s = stats(m, &mut drives);
            {
                let mut h = shared.history.lock().unwrap();
                h.push_back(Point {
                    t: s.t,
                    cpu: s.cpu,
                    gpu: s.gpu,
                    mem: s.mem_pct(),
                    temp: s.temp,
                    disk_read: s.disk_read.unwrap_or(0),
                    disk_write: s.disk_write.unwrap_or(0),
                    net_in: s.net_in.unwrap_or(0),
                    net_out: s.net_out.unwrap_or(0),
                });
                while h.front().is_some_and(|p| p.t + HISTORY_MS < s.t) {
                    h.pop_front();
                }
            }
            crate::tray::update(&app, &s);
            if seen.is_empty() {
                scanner.reset();
                return;
            }
            let (procs, hidden) = scanner.scan();
            let groups = procs::group(procs, me, uid);
            let mut rows: Vec<Row> = groups.iter().map(Group::row).collect();
            rows.sort_by(|a, b| b.mem.cmp(&a.mem));
            warming = rows.iter().all(|r| r.cpu.is_none());
            let tick = Tick { stats: s, rows, hidden };
            *shared.groups.lock().unwrap() = groups;
            for label in &seen {
                let _ = app.emit_to(label.as_str(), "tick", &tick);
            }
            *shared.last.lock().unwrap() = Some(tick);
        });
        let every = if warming {
            Duration::from_millis(700)
        } else if seen.is_empty() {
            IDLE
        } else {
            ACTIVE
        };
        let guard = shared.visible.lock().unwrap();
        // Wake early only when a window has just appeared.
        let wait = every.saturating_sub(began.elapsed());
        let (_guard, res) = shared.wake.wait_timeout_while(guard, wait, |v| {
                v.iter().all(|l| seen.contains(l)) && !shared.nudged.load(Ordering::SeqCst)
            }).unwrap();
        if !res.timed_out() {
            drop(_guard);
            shared.nudged.store(false, Ordering::SeqCst);
            // Rates need a little time between two readings.
            std::thread::sleep(Duration::from_millis(250).saturating_sub(began.elapsed()));
        }
    }
}
