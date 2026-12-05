use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::collector::{CollectorCommand, NetworkCollector};
use crate::model::{PermissionNotice, ProcessTraffic, TrafficSnapshot};

/// Rootless macOS collector powered by `nettop -L 1` snapshots and `sysinfo` metadata enrichment.
///
/// Running `nettop -L 1` per sampling interval (~10ms) avoids macOS libc stdio block-buffering
/// delays when piped, ensures instant `--once` / `--json` output, and allows immediate interval
/// updates and clean shutdown with zero background reader threads.
pub struct MacOsCollector;

impl MacOsCollector {
    pub fn new() -> Self {
        Self
    }
}

#[derive(Debug, Clone, Copy)]
struct RawSample {
    bytes_in: u64,
    bytes_out: u64,
}

#[derive(Debug, Default)]
struct ProcessState {
    last_raw: Option<RawSample>,
    session_rx: u64,
    session_tx: u64,
}

#[derive(Debug, Clone)]
struct ColumnIndices {
    bytes_in: usize,
    bytes_out: usize,
}

#[derive(Debug)]
struct ParsedRow {
    pid: u32,
    raw_name: String,
    bytes_in: u64,
    bytes_out: u64,
}

impl NetworkCollector for MacOsCollector {
    fn run(
        self: Box<Self>,
        initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    ) {
        let mut interval = initial_interval_secs.max(1);
        let mut sys = System::new();
        let mut states: HashMap<u32, ProcessState> = HashMap::new();
        let mut cumulative_rx = 0u64;
        let mut cumulative_tx = 0u64;
        let mut last_sample_time: Option<Instant> = None;

        loop {
            match sample_nettop_once() {
                Ok(rows) => {
                    let now = Instant::now();
                    let is_baseline = last_sample_time.is_none();
                    let elapsed_secs = last_sample_time
                        .map(|prev| now.duration_since(prev).as_secs_f64().max(0.1))
                        .unwrap_or(interval as f64);
                    last_sample_time = Some(now);

                    let snapshot = build_snapshot(
                        &rows,
                        &mut states,
                        &mut cumulative_rx,
                        &mut cumulative_tx,
                        &mut sys,
                        elapsed_secs,
                        is_baseline,
                    );

                    if tx.send(snapshot).is_err() {
                        break;
                    }
                }
                Err(msg) => {
                    let _ = tx.send(TrafficSnapshot::empty(PermissionNotice::LimitedAccess {
                        message: msg,
                    }));
                    // Wait for shutdown or interval change before retrying.
                    match cmd_rx.recv() {
                        Ok(CollectorCommand::Shutdown) | Err(_) => break,
                        Ok(CollectorCommand::SetInterval(secs)) => {
                            interval = secs.max(1);
                            continue;
                        }
                    }
                }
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

fn sample_nettop_once() -> Result<Vec<ParsedRow>, String> {
    let output = Command::new("nettop")
        .args(["-P", "-L", "1", "-J", "bytes_in,bytes_out", "-x", "-n"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to start `nettop`: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if stderr.is_empty() {
            "Unable to read network statistics from `nettop`. Try running outside a restricted sandbox."
                .to_string()
        } else {
            stderr
        };
        return Err(msg);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut cols: Option<ColumnIndices> = None;
    let mut rows = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(parsed_cols) = parse_header(trimmed) {
            cols = Some(parsed_cols);
            continue;
        }
        if let Some(ref c) = cols
            && let Some(row) = parse_row(trimmed, c)
        {
            rows.push(row);
        }
    }

    if cols.is_none() {
        return Err(
            "Unable to parse `nettop` CSV output. Try running outside a restricted sandbox."
                .to_string(),
        );
    }

    Ok(rows)
}

fn parse_header(line: &str) -> Option<ColumnIndices> {
    if !line.starts_with(',') {
        return None;
    }
    let parts: Vec<&str> = line.split(',').collect();
    let bytes_in = parts.iter().position(|&col| col.trim() == "bytes_in")?;
    let bytes_out = parts.iter().position(|&col| col.trim() == "bytes_out")?;
    Some(ColumnIndices {
        bytes_in,
        bytes_out,
    })
}

fn parse_row(line: &str, cols: &ColumnIndices) -> Option<ParsedRow> {
    let parts: Vec<&str> = line.split(',').collect();
    let max_idx = cols.bytes_in.max(cols.bytes_out);
    if parts.len() <= max_idx {
        return None;
    }

    let proc_field = parts[0].trim();
    let (raw_name, pid_str) = proc_field.rsplit_once('.')?;
    let pid = pid_str.parse::<u32>().ok()?;
    let bytes_in = parts[cols.bytes_in].trim().parse::<u64>().ok()?;
    let bytes_out = parts[cols.bytes_out].trim().parse::<u64>().ok()?;

    Some(ParsedRow {
        pid,
        raw_name: raw_name.to_string(),
        bytes_in,
        bytes_out,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    rows: &[ParsedRow],
    states: &mut HashMap<u32, ProcessState>,
    cumulative_rx: &mut u64,
    cumulative_tx: &mut u64,
    sys: &mut System,
    elapsed_secs: f64,
    is_baseline: bool,
) -> TrafficSnapshot {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_user(UpdateKind::OnlyIfNotSet),
    );

    let mut active_pids = HashSet::with_capacity(rows.len());
    let mut processes = Vec::with_capacity(rows.len());
    let mut total_rx_rate = 0.0;
    let mut total_tx_rate = 0.0;
    let mut restricted_count = 0usize;

    for row in rows {
        active_pids.insert(row.pid);
        let entry = states.entry(row.pid).or_default();

        let (delta_rx, delta_tx) = match entry.last_raw {
            Some(prev) => (
                row.bytes_in.saturating_sub(prev.bytes_in),
                row.bytes_out.saturating_sub(prev.bytes_out),
            ),
            None => {
                if is_baseline {
                    (0, 0)
                } else {
                    // Process appeared mid-session; count its initial bytes as session traffic.
                    (row.bytes_in, row.bytes_out)
                }
            }
        };

        entry.last_raw = Some(RawSample {
            bytes_in: row.bytes_in,
            bytes_out: row.bytes_out,
        });
        entry.session_rx = entry.session_rx.saturating_add(delta_rx);
        entry.session_tx = entry.session_tx.saturating_add(delta_tx);
        *cumulative_rx = cumulative_rx.saturating_add(delta_rx);
        *cumulative_tx = cumulative_tx.saturating_add(delta_tx);

        let rx_rate = delta_rx as f64 / elapsed_secs;
        let tx_rate = delta_tx as f64 / elapsed_secs;

        let (name, is_system, metadata_restricted, exe_path, cmd) =
            resolve_process_metadata(sys, row.pid, &row.raw_name);
        if metadata_restricted {
            restricted_count += 1;
        }

        total_rx_rate += rx_rate;
        total_tx_rate += tx_rate;

        processes.push(ProcessTraffic {
            pid: row.pid,
            name,
            is_system,
            rx_rate,
            tx_rate,
            total_rx: entry.session_rx,
            total_tx: entry.session_tx,
            exe_path,
            cmd,
        });
    }

    // Prune exited PIDs so memory stays bounded and reused PIDs start fresh.
    states.retain(|pid, _| active_pids.contains(pid));

    let permission_notice = if restricted_count > 0 {
        PermissionNotice::PartialMetadata { restricted_count }
    } else {
        PermissionNotice::Full
    };

    TrafficSnapshot {
        processes,
        total_rx_rate,
        total_tx_rate,
        session_total_rx: *cumulative_rx,
        session_total_tx: *cumulative_tx,
        permission_notice,
    }
}

fn resolve_process_metadata(
    sys: &System,
    pid: u32,
    raw_name: &str,
) -> (String, bool, bool, Option<String>, Option<String>) {
    let Some(proc_info) = sys.process(Pid::from_u32(pid)) else {
        let is_sys = looks_like_macos_system_daemon(raw_name);
        return (raw_name.to_string(), is_sys, true, None, None);
    };

    let full_name = proc_info
        .name()
        .to_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_name)
        .to_string();

    let exe = proc_info.exe();
    let exe_path = exe.map(|p| p.to_string_lossy().into_owned());
    let cmd_parts: Vec<String> = proc_info
        .cmd()
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    let cmd = if cmd_parts.is_empty() {
        None
    } else {
        Some(cmd_parts.join(" "))
    };

    let uid_is_system = proc_info
        .user_id()
        .map(|uid| {
            // On macOS, standard user accounts start at UID 501; system accounts are < 500.
            **uid < 500
        })
        .unwrap_or(false);

    let exe_is_system = exe.map(is_system_path).unwrap_or(false);
    let metadata_restricted = exe.is_none();

    let is_system = uid_is_system
        || exe_is_system
        || (metadata_restricted && looks_like_macos_system_daemon(&full_name));

    (full_name, is_system, metadata_restricted, exe_path, cmd)
}

fn is_system_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("/System/")
        || s.starts_with("/usr/libexec/")
        || s.starts_with("/sbin/")
        || s.starts_with("/usr/sbin/")
        || s.starts_with("/Library/Apple/")
}

fn looks_like_macos_system_daemon(name: &str) -> bool {
    name.starts_with("com.apple.")
        || matches!(
            name,
            "mDNSResponder"
                | "ControlCenter"
                | "WindowServer"
                | "mds_stores"
                | "mds"
                | "launchd"
                | "kernel_task"
        )
        || (name.ends_with('d')
            && name.len() >= 4
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nettop_header() {
        let cols = parse_header(",bytes_in,bytes_out,").expect("header should parse");
        assert_eq!(cols.bytes_in, 1);
        assert_eq!(cols.bytes_out, 2);
    }

    #[test]
    fn parses_nettop_rows_with_spaces_and_dots() {
        let cols = ColumnIndices {
            bytes_in: 1,
            bytes_out: 2,
        };

        let row1 = parse_row("Google Chrome H.18277,44213,37194,", &cols).unwrap();
        assert_eq!(row1.raw_name, "Google Chrome H");
        assert_eq!(row1.pid, 18277);
        assert_eq!(row1.bytes_in, 44213);
        assert_eq!(row1.bytes_out, 37194);

        let row2 = parse_row("com.apple.WebKi.18252,22363710,24261671,", &cols).unwrap();
        assert_eq!(row2.raw_name, "com.apple.WebKi");
        assert_eq!(row2.pid, 18252);
        assert_eq!(row2.bytes_in, 22_363_710);
        assert_eq!(row2.bytes_out, 24_261_671);
    }

    #[test]
    fn classifies_system_paths_and_daemons() {
        assert!(is_system_path(Path::new(
            "/System/Library/CoreServices/ControlCenter.app"
        )));
        assert!(is_system_path(Path::new("/usr/libexec/symptomsd")));
        assert!(!is_system_path(Path::new(
            "/Applications/Firefox.app/Contents/MacOS/firefox"
        )));
        assert!(looks_like_macos_system_daemon("mDNSResponder"));
        assert!(looks_like_macos_system_daemon("cloudd"));
        assert!(looks_like_macos_system_daemon(
            "com.apple.WebKit.Networking"
        ));
        assert!(!looks_like_macos_system_daemon("Google Chrome"));
    }
}
