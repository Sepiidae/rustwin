//! Background sampler: once per interval, on its own thread, reads every
//! process plus CPU, memory, disk and network totals, and ends processes on
//! request. The UI only ever sees finished [`Snapshot`]s.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub user: String,
    /// Share of the whole machine, 0–100 (not per core).
    pub cpu: f32,
    /// Resident memory in bytes.
    pub mem: u64,
    /// Disk reads plus writes, bytes per second.
    pub disk: u64,
    pub read: u64,
    pub write: u64,
    /// Share of the time spent waiting for disk I/O, 0–100. Only Linux
    /// records this per process; elsewhere it is `None`.
    pub io_wait: Option<f32>,
    pub exe: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Increases with every sample; 0 means nothing sampled yet.
    pub seq: u64,
    pub procs: Vec<Proc>,
    /// Whole-machine CPU use, 0–100.
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    /// Disk reads plus writes by all processes, bytes per second.
    pub disk: u64,
    pub disk_read: u64,
    pub disk_write: u64,
    /// Disk active time, response time, queue and CPU iowait.
    pub io: crate::diskio::Rates,
    /// Network bytes per second, all interfaces but loopback.
    pub net_rx: u64,
    pub net_tx: u64,
    /// Seconds since boot.
    pub uptime: u64,
    /// The user running Task Manager, for "Show processes from all users".
    pub me: String,
}

pub enum Cmd {
    /// End a process; with `tree`, its descendants too (children first).
    End { pid: u32, tree: bool },
    /// Sample every so often; `None` pauses.
    Interval(Option<Duration>),
    /// Sample right away, even when paused.
    Now,
}

#[derive(Default)]
struct Shared {
    snap: Snapshot,
    notice: Option<String>,
}

pub struct Sampler {
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
}

impl Sampler {
    /// Starts sampling; `wake` is called after each new snapshot.
    pub fn start(wake: impl Fn() + Send + 'static, demo: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let s = shared.clone();
        std::thread::Builder::new()
            .name("sampler".into())
            .spawn(move || run(rx, s, wake, demo))
            .expect("starting the sampler thread");
        Self { tx, shared }
    }

    /// The latest snapshot, if it is newer than `seen`.
    pub fn newer_than(&self, seen: u64) -> Option<Snapshot> {
        let s = self.shared.lock().ok()?;
        (s.snap.seq > seen).then(|| s.snap.clone())
    }

    /// A message for the status bar (e.g. a process that couldn't be ended).
    pub fn take_notice(&self) -> Option<String> {
        self.shared.lock().ok()?.notice.take()
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

trait Source {
    fn sample(&mut self) -> Snapshot;
    fn end(&mut self, pid: u32, tree: bool) -> Result<(), String>;
}

fn run(rx: Receiver<Cmd>, shared: Arc<Mutex<Shared>>, wake: impl Fn(), demo: bool) {
    let mut src: Box<dyn Source> = if demo {
        Box::new(Demo::new())
    } else {
        match Live::new() {
            Some(l) => Box::new(l),
            None => {
                if let Ok(mut s) = shared.lock() {
                    s.notice = Some("Couldn't read system information.".into());
                }
                wake();
                return;
            }
        }
    };
    let mut interval = Some(Duration::from_secs(1));
    let mut next = Instant::now();
    let mut seq = 0;
    loop {
        let mut now_please = false;
        let cmd = match interval {
            Some(_) => rx.recv_timeout(next.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match cmd {
            Ok(Cmd::End { pid, tree }) => {
                if let Err(msg) = src.end(pid, tree)
                    && let Ok(mut s) = shared.lock()
                {
                    s.notice = Some(msg);
                }
                now_please = true;
            }
            Ok(Cmd::Interval(i)) => {
                interval = i;
                next = Instant::now();
            }
            Ok(Cmd::Now) => now_please = true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let due = interval.is_some() && Instant::now() >= next;
        if now_please || due {
            seq += 1;
            let mut snap = src.sample();
            snap.seq = seq;
            if let Ok(mut s) = shared.lock() {
                s.snap = snap;
            }
            wake();
            next = Instant::now() + interval.unwrap_or_default();
        }
    }
}

/// The order to end `root` and everything under it: deepest first, so no
/// child is orphaned and re-parented before its turn.
pub fn tree_order(root: u32, parents: &[(u32, Option<u32>)]) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(pid, parent) in parents {
        if let Some(pp) = parent
            && pp != pid
        {
            children.entry(pp).or_default().push(pid);
        }
    }
    let mut order = vec![root];
    let mut i = 0;
    while i < order.len() {
        if let Some(kids) = children.get(&order[i]) {
            for &k in kids {
                if !order.contains(&k) {
                    order.push(k);
                }
            }
        }
        i += 1;
    }
    order.reverse();
    order
}

// ---------------------------------------------------------------- live data

struct Live {
    sys: sysinfo::System,
    nets: sysinfo::Networks,
    users: sysinfo::Users,
    last: Instant,
    me: String,
    disks: Option<crate::diskio::Counters>,
    waits: crate::diskio::ProcWait,
}

impl Live {
    fn new() -> Option<Self> {
        let mut l = Self {
            sys: sysinfo::System::new().ok()?,
            nets: sysinfo::Networks::new_with_refreshed_list().ok()?,
            users: sysinfo::Users::new_with_refreshed_list().ok()?,
            last: Instant::now(),
            me: String::new(),
            disks: crate::diskio::read(),
            waits: Default::default(),
        };
        // CPU use is a difference between two readings: take the first now.
        l.refresh();
        l.me = sysinfo::get_current_pid()
            .ok()
            .and_then(|p| l.sys.process(p))
            .map(|p| l.user_name(p))
            .unwrap_or_default();
        Some(l)
    }

    fn refresh(&mut self) {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        self.nets.refresh(true);
    }

    fn user_name(&self, p: &sysinfo::Process) -> String {
        p.user_id()
            .and_then(|u| self.users.get_user_by_id(u))
            .map(|u| u.name().to_string())
            .unwrap_or_default()
    }
}

impl Source for Live {
    fn sample(&mut self) -> Snapshot {
        self.refresh();
        let elapsed = self.last.elapsed();
        let secs = elapsed.as_secs_f64().max(0.001);
        self.last = Instant::now();
        let disks = crate::diskio::read();
        let io = match (&self.disks, &disks) {
            (Some(a), Some(b)) => crate::diskio::Rates::between(a, b, elapsed),
            _ => Default::default(),
        };
        self.disks = disks;
        let mut waits = std::mem::take(&mut self.waits);
        let per_sec = |b: u64| (b as f64 / secs) as u64;
        let n = self.sys.cpus().len().max(1) as f32;
        let procs: Vec<Proc> = self
            .sys
            .processes()
            .values()
            .filter(|p| p.thread_kind().is_none())
            .map(|p| {
                let d = p.disk_usage();
                let pid = p.pid().as_u32();
                Proc {
                    pid,
                    parent: p.parent().map(|pp| pp.as_u32()),
                    name: p.name().to_string_lossy().into_owned(),
                    user: self.user_name(p),
                    cpu: (p.cpu_usage() / n).clamp(0.0, 100.0),
                    mem: p.memory(),
                    disk: per_sec(d.read_bytes + d.written_bytes),
                    read: per_sec(d.read_bytes),
                    write: per_sec(d.written_bytes),
                    io_wait: waits.sample(pid, elapsed),
                    exe: p.exe().map(PathBuf::from),
                }
            })
            .collect();
        let sys = &self.sys;
        waits.retain(|pid| sys.process(sysinfo::Pid::from_u32(pid)).is_some());
        self.waits = waits;
        let (rx, tx) = self
            .nets
            .iter()
            .filter(|(name, _)| !name.to_string_lossy().starts_with("lo"))
            .fold((0, 0), |(r, t), (_, d)| {
                (r + d.received(), t + d.transmitted())
            });
        Snapshot {
            seq: 0,
            disk: procs.iter().map(|p| p.disk).sum(),
            disk_read: procs.iter().map(|p| p.read).sum(),
            disk_write: procs.iter().map(|p| p.write).sum(),
            io,
            procs,
            cpu: self.sys.global_cpu_usage().clamp(0.0, 100.0),
            cores: self.sys.cpus().iter().map(|c| c.usage()).collect(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            net_rx: per_sec(rx),
            net_tx: per_sec(tx),
            uptime: sysinfo::System::uptime().unwrap_or(0),
            me: self.me.clone(),
        }
    }

    fn end(&mut self, pid: u32, tree: bool) -> Result<(), String> {
        let targets = if tree {
            let parents: Vec<_> = self
                .sys
                .processes()
                .values()
                .map(|p| (p.pid().as_u32(), p.parent().map(|pp| pp.as_u32())))
                .collect();
            tree_order(pid, &parents)
        } else {
            vec![pid]
        };
        let mut failed = Vec::new();
        for t in targets {
            if let Some(p) = self.sys.process(sysinfo::Pid::from_u32(t))
                && !p.kill()
            {
                failed.push(p.name().to_string_lossy().into_owned());
            }
        }
        match failed.as_slice() {
            [] => Ok(()),
            [one] => Err(format!("Couldn't end {one}: access is denied.")),
            [one, rest @ ..] => Err(format!(
                "Couldn't end {one} and {} more: access is denied.",
                rest.len()
            )),
        }
    }
}

// ---------------------------------------------------------------- demo data

/// Made-up processes for screenshots: no real names, users or paths.
struct Demo {
    procs: Vec<Proc>,
    tick: u64,
    rng: u64,
    started: Instant,
}

impl Demo {
    fn new() -> Self {
        let table: &[(&str, &str, u32, f32, u64)] = &[
            ("kernel_task", "root", 0, 3.1, 1_900_000),
            ("launchd", "root", 1, 0.1, 22_000),
            ("WindowServer", "_windowserver", 1, 4.2, 410_000),
            ("Rustwin Start Menu", "alex", 1, 0.3, 48_000),
            ("Rustwin Explorer", "alex", 1, 0.8, 96_000),
            ("Rustwin Task Manager", "alex", 1, 1.2, 52_000),
            ("Photos", "alex", 1, 2.4, 380_000),
            ("Mail", "alex", 1, 0.6, 210_000),
            ("Music", "alex", 1, 1.4, 260_000),
            ("Calendar", "alex", 1, 0.1, 120_000),
            ("Text Editor", "alex", 1, 0.2, 64_000),
            ("Terminal", "alex", 1, 0.4, 88_000),
            ("zsh", "alex", 0, 0.0, 6_000),
            ("cargo", "alex", 0, 5.8, 140_000),
            ("indexer", "root", 1, 0.9, 74_000),
            ("backupd", "root", 1, 0.3, 39_000),
            ("audiod", "_audio", 1, 0.5, 31_000),
            ("bluetoothd", "root", 1, 0.1, 18_000),
            ("cloudsync", "alex", 1, 0.2, 57_000),
            ("syslogd", "root", 1, 0.0, 9_000),
            ("powerd", "root", 1, 0.0, 7_000),
            ("netd", "root", 1, 0.1, 12_000),
        ];
        let mut procs = Vec::new();
        let mut terminal = 0;
        let mut zsh = 0;
        for (i, &(name, user, parent, cpu, kb)) in table.iter().enumerate() {
            let pid = if i == 0 { 0 } else { 80 + i as u32 * 37 };
            let parent = match name {
                "zsh" => terminal,
                "cargo" => zsh,
                _ => parent,
            };
            if name == "Terminal" {
                terminal = pid;
            }
            if name == "zsh" {
                zsh = pid;
            }
            procs.push(Proc {
                pid,
                parent: (i > 0).then_some(parent),
                name: name.into(),
                user: user.into(),
                cpu,
                mem: kb * 1024,
                disk: 0,
                read: 0,
                write: 0,
                io_wait: None,
                exe: None,
            });
        }
        Self {
            procs,
            tick: 0,
            rng: 0x2545_f491_4f6c_dd1d,
            started: Instant::now(),
        }
    }

    /// A number in 0..1 (xorshift: repeatable from run to run).
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl Source for Demo {
    fn sample(&mut self) -> Snapshot {
        self.tick += 1;
        let wave = (self.tick as f32 / 6.0).sin() * 0.5 + 0.5;
        for i in 0..self.procs.len() {
            let r = self.rand();
            let p = &mut self.procs[i];
            p.cpu = (p.cpu * 0.7 + p.cpu * r * 0.6 + wave * 0.3 * p.cpu).min(40.0);
            p.read = if r > 0.8 { (r * 700_000.0) as u64 } else { 0 };
            p.write = if r > 0.85 { (r * 300_000.0) as u64 } else { 0 };
            p.disk = p.read + p.write;
        }
        let cores: Vec<f32> = (0..8)
            .map(|c| {
                let r = self.rand();
                (12.0 + wave * 25.0 + r * 20.0 - c as f32 * 1.5).clamp(1.0, 100.0)
            })
            .collect();
        let cpu = cores.iter().sum::<f32>() / cores.len() as f32;
        let r = self.rand();
        let r2 = self.rand();
        Snapshot {
            seq: 0,
            disk: self.procs.iter().map(|p| p.disk).sum(),
            disk_read: self.procs.iter().map(|p| p.read).sum(),
            disk_write: self.procs.iter().map(|p| p.write).sum(),
            io: crate::diskio::Rates {
                active: Some(3.0 + wave * 9.0 + r2 * 6.0),
                response_ms: Some(0.4 + r2 * 1.2),
                queue: None,
                iowait: None,
            },
            procs: self.procs.clone(),
            cpu,
            cores,
            mem_used: ((9.6 + wave as f64 * 0.8) * GIB) as u64,
            mem_total: (16.0 * GIB) as u64,
            swap_used: (0.5 * GIB) as u64,
            swap_total: (2.0 * GIB) as u64,
            net_rx: (40_000.0 + r * 220_000.0 * wave) as u64,
            net_tx: (8_000.0 + r * 30_000.0) as u64,
            uptime: 3 * 86_400 + 4 * 3600 + 25 * 60 + self.started.elapsed().as_secs(),
            me: "alex".into(),
        }
    }

    fn end(&mut self, pid: u32, tree: bool) -> Result<(), String> {
        let parents: Vec<_> = self.procs.iter().map(|p| (p.pid, p.parent)).collect();
        let gone = if tree {
            tree_order(pid, &parents)
        } else {
            vec![pid]
        };
        self.procs.retain(|p| !gone.contains(&p.pid));
        Ok(())
    }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_order_ends_children_before_parents() {
        // 1 ─┬─ 2 ── 4
        //    └─ 3
        // 5 (unrelated)
        let parents = [
            (1, None),
            (2, Some(1)),
            (3, Some(1)),
            (4, Some(2)),
            (5, None),
        ];
        let order = tree_order(1, &parents);
        assert_eq!(order.len(), 4);
        assert_eq!(*order.last().unwrap(), 1);
        let at = |p| order.iter().position(|&x| x == p).unwrap();
        assert!(at(4) < at(2));
        assert!(!order.contains(&5));
    }

    #[test]
    fn tree_order_survives_cycles() {
        let parents = [(1, Some(2)), (2, Some(1)), (3, Some(3))];
        assert_eq!(tree_order(1, &parents).len(), 2);
        assert_eq!(tree_order(3, &parents), vec![3]);
    }

    #[test]
    fn demo_ending_a_tree_takes_its_children() {
        let mut d = Demo::new();
        let term = d.procs.iter().find(|p| p.name == "Terminal").unwrap().pid;
        d.end(term, true).unwrap();
        let names: Vec<_> = d.procs.iter().map(|p| p.name.as_str()).collect();
        assert!(!names.contains(&"Terminal"));
        assert!(!names.contains(&"zsh"));
        assert!(!names.contains(&"cargo"));
        assert!(names.contains(&"Mail"));
    }

    #[test]
    fn live_sampling_sees_this_process() {
        let mut l = Live::new().expect("sysinfo works here");
        let s = l.sample();
        let me = std::process::id();
        assert!(s.procs.iter().any(|p| p.pid == me));
        assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
        assert!(!s.cores.is_empty());
    }
}
