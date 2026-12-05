use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::model::{PermissionNotice, ProcessTraffic, TrafficSnapshot};

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "windows")]
pub mod windows;

/// Control messages sent from the TUI to the background collector thread.
#[derive(Debug, Clone)]
pub enum CollectorCommand {
    SetInterval(u64),
    Shutdown,
}

/// Platform-agnostic interface for per-process network traffic collectors.
pub trait NetworkCollector: Send + 'static {
    fn run(
        self: Box<Self>,
        initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    );
}

/// Handle to a running background collector thread.
pub struct CollectorHandle {
    pub rx: Receiver<TrafficSnapshot>,
    cmd_tx: Sender<CollectorCommand>,
    join_handle: Option<JoinHandle<()>>,
}

impl CollectorHandle {
    pub fn spawn(collector: Box<dyn NetworkCollector>, initial_interval_secs: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = mpsc::channel();

        let join_handle = thread::Builder::new()
            .name("packtra-collector".to_string())
            .spawn(move || {
                collector.run(initial_interval_secs, tx, cmd_rx);
            })
            .expect("failed to spawn collector thread");

        Self {
            rx,
            cmd_tx,
            join_handle: Some(join_handle),
        }
    }

    pub fn set_interval(&self, secs: u64) {
        let _ = self.cmd_tx.send(CollectorCommand::SetInterval(secs));
    }

    pub fn shutdown(&mut self) {
        let _ = self.cmd_tx.send(CollectorCommand::Shutdown);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CollectorHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Creates the appropriate collector for the current platform (or demo mode).
pub fn create_collector(demo: bool) -> Box<dyn NetworkCollector> {
    if demo {
        return Box::new(DemoCollector);
    }

    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacOsCollector::new())
    }

    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxCollector::new())
    }

    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsCollector::new())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Box::new(UnsupportedCollector)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
struct UnsupportedCollector;

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
impl NetworkCollector for UnsupportedCollector {
    fn run(
        self: Box<Self>,
        _initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    ) {
        let _ = tx.send(TrafficSnapshot::empty(PermissionNotice::LimitedAccess {
            message:
                "Live capture is not yet supported on this OS. Run with --demo to preview the TUI."
                    .to_string(),
        }));
        while let Ok(cmd) = cmd_rx.recv() {
            if matches!(cmd, CollectorCommand::Shutdown) {
                break;
            }
        }
    }
}

/// Deterministic simulated collector for previews, screenshots, and CI testing.
struct DemoCollector;

impl NetworkCollector for DemoCollector {
    fn run(
        self: Box<Self>,
        initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    ) {
        let mut interval = initial_interval_secs.max(1);
        let mut tick: u64 = 0;

        let mut procs = vec![
            (
                18277,
                "Google Chrome Helper (Renderer)",
                false,
                480_000.0,
                42_000.0,
                12_400_000u64,
                1_120_000u64,
                "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper",
                "Google Chrome Helper --type=renderer",
            ),
            (
                18291,
                "Google Chrome Helper (GPU)",
                false,
                62_000.0,
                14_000.0,
                1_850_000u64,
                390_000u64,
                "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper (GPU).app/Contents/MacOS/Google Chrome Helper (GPU)",
                "Google Chrome Helper --type=gpu-process",
            ),
            (
                17595,
                "Code Helper (Plugin)",
                false,
                95_000.0,
                18_500.0,
                4_200_000,
                820_000,
                "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)",
                "Code Helper --ms-enable-electron-run-as-node",
            ),
            (
                17612,
                "Code Helper (Renderer)",
                false,
                28_000.0,
                6_200.0,
                1_100_000,
                260_000,
                "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Renderer).app/Contents/MacOS/Code Helper (Renderer)",
                "Code Helper --type=renderer",
            ),
            (
                25159,
                "cargo",
                false,
                1_450_000.0,
                24_000.0,
                38_500_000,
                610_000,
                "/opt/homebrew/bin/cargo",
                "cargo build --release",
            ),
            (
                4120,
                "Spotify",
                false,
                185_000.0,
                4_200.0,
                18_900_000,
                410_000,
                "/Applications/Spotify.app/Contents/MacOS/Spotify",
                "/Applications/Spotify.app/Contents/MacOS/Spotify",
            ),
            (
                3104,
                "Slack Helper",
                false,
                32_000.0,
                12_000.0,
                2_100_000,
                950_000,
                "/Applications/Slack.app/Contents/Frameworks/Slack Helper.app/Contents/MacOS/Slack Helper",
                "Slack Helper --type=utility",
            ),
            (
                487,
                "mDNSResponder",
                true,
                3_400.0,
                1_800.0,
                620_000,
                310_000,
                "/usr/sbin/mDNSResponder",
                "/usr/sbin/mDNSResponder",
            ),
            (
                377,
                "apsd",
                true,
                1_200.0,
                850.0,
                144_000,
                70_000,
                "/System/Library/PrivateFrameworks/ApplePushService.framework/apsd",
                "apsd",
            ),
            (
                812,
                "cloudd",
                true,
                64_000.0,
                145_000.0,
                3_200_000,
                8_400_000,
                "/System/Library/PrivateFrameworks/CloudKitDaemon.framework/Support/cloudd",
                "cloudd",
            ),
            (
                924,
                "mds_stores",
                true,
                0.0,
                0.0,
                12_400,
                4_200,
                "/System/Library/Frameworks/CoreServices.framework/Frameworks/Metadata.framework/Versions/A/Support/mds_stores",
                "mds_stores",
            ),
            (
                370,
                "syslogd",
                true,
                0.0,
                420.0,
                0,
                18_500,
                "/usr/sbin/syslogd",
                "/usr/sbin/syslogd",
            ),
        ];

        loop {
            tick = tick.wrapping_add(1);
            let mut snapshot_procs = Vec::with_capacity(procs.len());
            let mut total_rx_rate = 0.0;
            let mut total_tx_rate = 0.0;
            let mut session_total_rx = 0u64;
            let mut session_total_tx = 0u64;

            for (i, p) in procs.iter_mut().enumerate() {
                let wave = ((tick as f64 * 0.7 + i as f64 * 1.3).sin() + 1.1) * 0.65;
                let rx_rate = p.3 * wave;
                let tx_rate = p.4 * (1.4 - wave * 0.4).max(0.2);

                p.5 = p.5.saturating_add((rx_rate * interval as f64) as u64);
                p.6 = p.6.saturating_add((tx_rate * interval as f64) as u64);

                total_rx_rate += rx_rate;
                total_tx_rate += tx_rate;
                session_total_rx = session_total_rx.saturating_add(p.5);
                session_total_tx = session_total_tx.saturating_add(p.6);

                snapshot_procs.push(ProcessTraffic {
                    pid: p.0,
                    name: p.1.to_string(),
                    is_system: p.2,
                    rx_rate,
                    tx_rate,
                    total_rx: p.5,
                    total_tx: p.6,
                    exe_path: Some(p.7.to_string()),
                    cmd: Some(p.8.to_string()),
                });
            }

            let snapshot = TrafficSnapshot {
                processes: snapshot_procs,
                total_rx_rate,
                total_tx_rate,
                session_total_rx,
                session_total_tx,
                permission_notice: PermissionNotice::Full,
            };

            if tx.send(snapshot).is_err() {
                break;
            }

            match cmd_rx.recv_timeout(Duration::from_secs(interval)) {
                Ok(CollectorCommand::Shutdown) => break,
                Ok(CollectorCommand::SetInterval(secs)) => interval = secs.max(1),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
}
