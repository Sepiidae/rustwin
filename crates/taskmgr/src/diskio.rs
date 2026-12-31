//! How hard the disks are working, and how long I/O waits, from what each
//! OS actually records:
//!
//! - macOS: IOKit's per-disk statistics (operations and the time they took).
//! - Windows: `IOCTL_DISK_PERFORMANCE` (busy/idle time, queue depth).
//! - Linux: `/proc/diskstats`, CPU iowait from `/proc/stat`, and each
//!   process's block-I/O delay from `/proc/<pid>/stat`.
//!
//! Readers return running totals; [`Rates::between`] turns two of them into
//! per-second figures.

use std::time::Duration;

/// Running totals over all physical disks. `None` where the OS has no such
/// counter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counters {
    /// Reads plus writes completed.
    pub ops: u64,
    /// Time those operations took, summed (overlapping ones count twice).
    pub op_time: Duration,
    /// Per disk, time with at least one operation in flight (a running
    /// total from some fixed point: only differences mean anything).
    pub busy: Option<Vec<Duration>>,
    /// Operations in flight right now.
    pub queue: Option<u64>,
    /// CPU time spent waiting for I/O, and all CPU time (Linux).
    pub cpu_iowait: Option<(u64, u64)>,
}

/// What the Performance tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    /// Share of the time a disk was busy, 0–100.
    pub active: Option<f32>,
    /// Average time per operation, in milliseconds.
    pub response_ms: Option<f32>,
    pub queue: Option<f32>,
    /// Share of CPU time spent waiting for I/O, 0–100 (Linux).
    pub iowait: Option<f32>,
}

impl Rates {
    pub fn between(a: &Counters, b: &Counters, elapsed: Duration) -> Self {
        let secs = elapsed.as_secs_f64();
        if secs <= 0.0 {
            return Self::default();
        }
        let ops = b.ops.saturating_sub(a.ops);
        let op_time = b.op_time.saturating_sub(a.op_time).as_secs_f64();
        // Without a busy counter, time spent in operations stands in for it
        // (as iostat does); it overstates when operations overlap, so cap it.
        // The busiest disk stands for all, as a single "active time" figure.
        let busy = match (&a.busy, &b.busy) {
            (Some(x), Some(y)) if x.len() == y.len() && !y.is_empty() => x
                .iter()
                .zip(y)
                .map(|(x, y)| y.saturating_sub(*x).as_secs_f64())
                .fold(0.0, f64::max),
            _ => op_time,
        };
        let iowait = match (a.cpu_iowait, b.cpu_iowait) {
            (Some((w0, t0)), Some((w1, t1))) if t1 > t0 => {
                Some(w1.saturating_sub(w0) as f32 / (t1 - t0) as f32 * 100.0)
            }
            _ => None,
        };
        Self {
            active: Some((busy / secs * 100.0).clamp(0.0, 100.0) as f32),
            response_ms: (ops > 0).then_some((op_time / ops as f64 * 1000.0) as f32),
            queue: b.queue.map(|q| q as f32),
            iowait,
        }
    }
}

pub use imp::read;

/// Per-process I/O wait: share of the time since the last call that each
/// process spent waiting for block I/O, 0–100. Linux only.
#[derive(Default)]
pub struct ProcWait {
    #[cfg(target_os = "linux")]
    last: std::collections::HashMap<u32, u64>,
}

impl ProcWait {
    #[cfg(target_os = "linux")]
    pub fn sample(&mut self, pid: u32, elapsed: Duration) -> Option<f32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let ticks = linux::blkio_ticks(&stat)?;
        let prev = self.last.insert(pid, ticks);
        let hz = 100.0; // USER_HZ: what /proc reports in, on every Linux.
        let waited = ticks.saturating_sub(prev?) as f64 / hz;
        Some((waited / elapsed.as_secs_f64().max(0.001) * 100.0).clamp(0.0, 100.0) as f32)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn sample(&mut self, _pid: u32, _elapsed: Duration) -> Option<f32> {
        None
    }

    /// Forgets processes that have exited.
    pub fn retain(&mut self, _alive: impl Fn(u32) -> bool) {
        #[cfg(target_os = "linux")]
        self.last.retain(|pid, _| _alive(*pid));
    }
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
mod imp {
    use super::Counters;
    use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_io_kit::{
        IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
        IOServiceGetMatchingServices, IOServiceMatching, kIOMainPortDefault,
    };
    use std::time::Duration;

    pub fn read() -> Option<Counters> {
        let mut iter = 0;
        // SAFETY: plain IOKit calls; the matching dictionary is consumed,
        // and every object we get back is released.
        unsafe {
            let matching = IOServiceMatching(c"IOBlockStorageDriver".as_ptr())?;
            let matching = CFRetained::cast_unchecked::<CFDictionary>(matching);
            if IOServiceGetMatchingServices(kIOMainPortDefault, Some(matching), &mut iter) != 0 {
                return None;
            }
        }
        let key = CFString::from_static_str("Statistics");
        let mut c = Counters::default();
        let mut any = false;
        loop {
            let entry = IOIteratorNext(iter);
            if entry == 0 {
                break;
            }
            // SAFETY: `entry` is a live registry entry until released below.
            let stats = unsafe { IORegistryEntryCreateCFProperty(entry, Some(&key), None, 0) };
            IOObjectRelease(entry);
            let Some(stats) = stats.and_then(|s| s.downcast::<CFDictionary>().ok()) else {
                continue;
            };
            // SAFETY: IOKit's statistics are a string-keyed dictionary.
            let stats =
                unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(stats) };
            let num = |k: &'static str| -> u64 {
                stats
                    .get(&CFString::from_static_str(k))
                    .and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64()))
                    .map_or(0, |v| v.max(0) as u64)
            };
            c.ops += num("Operations (Read)") + num("Operations (Write)");
            c.op_time += Duration::from_nanos(num("Total Time (Read)") + num("Total Time (Write)"));
            any = true;
        }
        IOObjectRelease(iter);
        any.then_some(c)
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod imp {
    use super::Counters;
    use std::time::Duration;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
    use windows::core::PCWSTR;

    pub fn read() -> Option<Counters> {
        let mut c = Counters {
            busy: Some(Vec::new()),
            queue: Some(0),
            ..Default::default()
        };
        let mut any = false;
        for n in 0..16 {
            let Some(p) = disk(n) else { continue };
            // Times are in 100 ns units.
            let t = |v: i64| Duration::from_nanos(v.max(0) as u64 * 100);
            c.ops += p.ReadCount as u64 + p.WriteCount as u64;
            c.op_time += t(p.ReadTime) + t(p.WriteTime);
            // QueryTime is a clock and IdleTime a running total: their
            // difference grows by exactly the busy time.
            let busy = t(p.QueryTime).saturating_sub(t(p.IdleTime));
            if let Some(b) = c.busy.as_mut() {
                b.push(busy);
            }
            c.queue = c.queue.map(|q| q + p.QueueDepth as u64);
            any = true;
        }
        any.then_some(c)
    }

    /// Counters for `\\.\PhysicalDriveN`. Opening with no access rights is
    /// enough to ask, so this works without administrator rights.
    fn disk(n: u32) -> Option<DISK_PERFORMANCE> {
        let path: Vec<u16> = format!(r"\\.\PhysicalDrive{n}")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: `path` is NUL-terminated and outlives the call; the handle
        // is closed before returning.
        unsafe {
            let h = CreateFileW(
                PCWSTR(path.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .ok()?;
            let mut perf = DISK_PERFORMANCE::default();
            let mut got = 0u32;
            let ok = DeviceIoControl(
                h,
                IOCTL_DISK_PERFORMANCE,
                None,
                0,
                Some(&mut perf as *mut _ as *mut _),
                std::mem::size_of::<DISK_PERFORMANCE>() as u32,
                Some(&mut got),
                None,
            )
            .is_ok();
            let _ = CloseHandle(h);
            ok.then_some(perf)
        }
    }
}

// ---------------------------------------------------------------- Linux

#[cfg(any(target_os = "linux", test))]
mod linux {
    use super::Counters;
    use std::time::Duration;

    /// Sums whole disks from /proc/diskstats (partitions would count twice).
    pub fn diskstats(text: &str, is_disk: impl Fn(&str) -> bool) -> Counters {
        let mut c = Counters {
            busy: Some(Vec::new()),
            queue: Some(0),
            ..Default::default()
        };
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 14 || !is_disk(f[2]) {
                continue;
            }
            let n = |i: usize| f[i].parse::<u64>().unwrap_or(0);
            c.ops += n(3) + n(7);
            c.op_time += Duration::from_millis(n(6) + n(10));
            // io_ticks: the disk's busy time.
            if let Some(b) = c.busy.as_mut() {
                b.push(Duration::from_millis(n(12)));
            }
            c.queue = c.queue.map(|q| q + n(11));
        }
        c
    }

    /// (iowait, total) jiffies from /proc/stat's first line.
    pub fn cpu_iowait(text: &str) -> Option<(u64, u64)> {
        let line = text.lines().find(|l| l.starts_with("cpu "))?;
        let v: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|x| x.parse().ok())
            .collect();
        // user nice system idle iowait irq softirq steal (guest time is
        // already inside user and nice).
        let total = v.iter().take(8).sum();
        Some((*v.get(4)?, total))
    }

    /// Field 42 of /proc/<pid>/stat: block-I/O delay in clock ticks.
    pub fn blkio_ticks(stat: &str) -> Option<u64> {
        // The name (field 2) may hold spaces; count from after its ')'.
        let rest = &stat[stat.rfind(')')? + 1..];
        rest.split_whitespace().nth(42 - 3)?.parse().ok()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{Counters, linux};

    pub fn read() -> Option<Counters> {
        let text = std::fs::read_to_string("/proc/diskstats").ok()?;
        // Whole disks are listed in /sys/block; skip RAM and loop devices.
        let is_disk = |name: &str| {
            !name.starts_with("loop")
                && !name.starts_with("ram")
                && std::path::Path::new("/sys/block").join(name).exists()
        };
        let mut c = linux::diskstats(&text, is_disk);
        c.cpu_iowait = std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| linux::cpu_iowait(&s));
        Some(c)
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod imp {
    pub fn read() -> Option<super::Counters> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_from_two_readings() {
        let a = Counters {
            ops: 100,
            op_time: Duration::from_millis(500),
            busy: Some(vec![Duration::from_millis(1000), Duration::from_millis(50)]),
            queue: Some(0),
            cpu_iowait: Some((10, 1000)),
        };
        let b = Counters {
            ops: 300,
            op_time: Duration::from_millis(1500),
            busy: Some(vec![
                Duration::from_millis(1250),
                Duration::from_millis(100),
            ]),
            queue: Some(3),
            cpu_iowait: Some((30, 1400)),
        };
        let r = Rates::between(&a, &b, Duration::from_secs(1));
        assert_eq!(r.active, Some(25.0));
        assert_eq!(r.response_ms, Some(5.0));
        assert_eq!(r.queue, Some(3.0));
        assert_eq!(r.iowait, Some(5.0));
    }

    #[test]
    fn without_a_busy_counter_operation_time_stands_in_capped() {
        let a = Counters::default();
        let b = Counters {
            ops: 10,
            op_time: Duration::from_secs(3),
            ..Default::default()
        };
        let r = Rates::between(&a, &b, Duration::from_secs(1));
        assert_eq!(r.active, Some(100.0));
        assert_eq!(r.response_ms, Some(300.0));
        assert_eq!(r.iowait, None);
        // No operations: no response time rather than 0 ms.
        assert_eq!(
            Rates::between(&b, &b, Duration::from_secs(1)).response_ms,
            None
        );
    }

    #[test]
    fn parses_linux_counters() {
        let diskstats = "\
   8       0 sda 1000 0 0 4000 500 0 0 6000 2 9000 0
   8       1 sda1 900 0 0 3000 400 0 0 5000 0 8000 0
 259       0 nvme0n1 10 0 0 20 30 0 0 40 1 50 0
   7       0 loop0 99 0 0 99 99 0 0 99 0 99 0";
        let c = linux::diskstats(diskstats, |n| n == "sda" || n == "nvme0n1");
        assert_eq!(c.ops, 1000 + 500 + 10 + 30);
        assert_eq!(c.op_time, Duration::from_millis(4000 + 6000 + 20 + 40));
        assert_eq!(
            c.busy,
            Some(vec![Duration::from_millis(9000), Duration::from_millis(50)])
        );
        assert_eq!(c.queue, Some(3));

        let stat = "cpu  100 5 50 800 40 1 2 0 0 0\ncpu0 1 1 1 1 1 1 1 1 0 0\n";
        assert_eq!(linux::cpu_iowait(stat), Some((40, 998)));

        // 52 fields; the name has a space and a ')' in it.
        let mut fields: Vec<String> = (3..=52).map(|i| i.to_string()).collect();
        fields[42 - 3] = "77".into();
        let line = format!("1234 (my (odd) app) {}", fields.join(" "));
        assert_eq!(linux::blkio_ticks(&line), Some(77));
    }

    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    #[test]
    fn this_machine_reports_disk_counters() {
        let c = read().expect("disk counters");
        assert!(c.ops > 0, "{c:?}");
    }
}
