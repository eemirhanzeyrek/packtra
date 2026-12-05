use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem;
use std::path::Path;
use std::ptr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetPerTcp6ConnectionEStats, GetPerTcpConnectionEStats, MIB_TCP6ROW,
    MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_LH, MIB_TCPROW_LH_0,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, SetPerTcp6ConnectionEStats,
    SetPerTcpConnectionEStats, TCP_ESTATS_DATA_ROD_v0, TCP_ESTATS_DATA_RW_v0,
    TCP_TABLE_OWNER_PID_CONNECTIONS, TcpConnectionEstatsData,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, IN6_ADDR, IN6_ADDR_0};

use crate::collector::{CollectorCommand, NetworkCollector};
use crate::model::{PermissionNotice, ProcessTraffic, TrafficSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ConnKey {
    pid: u32,
    is_v6: bool,
    local_addr: [u8; 16],
    local_port: u32,
    remote_addr: [u8; 16],
    remote_port: u32,
}

#[derive(Debug, Clone, Copy)]
struct ConnSample {
    key: ConnKey,
    bytes_in: u64,
    bytes_out: u64,
}

/// Native Windows collector using Win32 IP Helper (`GetExtendedTcpTable` + `EStats`).
///
/// Works without Administrator privileges to list active networked processes, and reads
/// live per-socket byte counters (`DataBytesIn` / `DataBytesOut`) when EStats collection
/// is permitted (Administrator).
pub struct WindowsCollector;

impl WindowsCollector {
    pub fn new() -> Self {
        Self
    }
}

impl NetworkCollector for WindowsCollector {
    fn run(
        self: Box<Self>,
        initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    ) {
        let mut interval = initial_interval_secs.max(1);
        let mut sys = System::new();
        let mut conn_totals: HashMap<ConnKey, (u64, u64)> = HashMap::new();
        let mut pid_sessions: HashMap<u32, (u64, u64)> = HashMap::new();
        let mut cumulative_rx = 0u64;
        let mut cumulative_tx = 0u64;
        let mut last_sample_time: Option<Instant> = None;

        loop {
            let now = Instant::now();
            let is_baseline = last_sample_time.is_none();
            let elapsed_secs = last_sample_time
                .map(|prev| now.duration_since(prev).as_secs_f64().max(0.1))
                .unwrap_or(interval as f64);
            last_sample_time = Some(now);

            let mut samples = Vec::new();
            let mut access_denied = false;

            collect_ipv4_connections(&mut samples, &mut access_denied);
            collect_ipv6_connections(&mut samples, &mut access_denied);

            let snapshot = build_snapshot(
                &samples,
                access_denied,
                &mut conn_totals,
                &mut pid_sessions,
                &mut cumulative_rx,
                &mut cumulative_tx,
                &mut sys,
                elapsed_secs,
                is_baseline,
            );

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

fn collect_ipv4_connections(out: &mut Vec<ConnSample>, access_denied: &mut bool) {
    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            ptr::null_mut(),
            &mut size,
            0,
            u32::from(AF_INET),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER && first != NO_ERROR {
        return;
    }
    if size == 0 {
        return;
    }

    let mut buf = vec![0u64; (size as usize).div_ceil(mem::size_of::<u64>())];
    let ret = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr().cast::<c_void>(),
            &mut size,
            0,
            u32::from(AF_INET),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if ret != NO_ERROR {
        return;
    }

    let buf_bytes = buf.len() * mem::size_of::<u64>();
    let header_bytes = mem::size_of::<u32>();
    if buf_bytes < header_bytes {
        return;
    }

    let table_ptr = buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
    let raw_count = unsafe { (*table_ptr).dwNumEntries } as usize;
    let max_rows = (buf_bytes - header_bytes) / mem::size_of::<MIB_TCPROW_OWNER_PID>();
    let count = raw_count.min(max_rows);
    let rows_ptr = unsafe { &raw const (*table_ptr).table }.cast::<MIB_TCPROW_OWNER_PID>();

    for i in 0..count {
        let row = unsafe { ptr::read_unaligned(rows_ptr.add(i)) };
        let (bytes_in, bytes_out, denied) = query_ipv4_estats(&row);
        if denied {
            *access_denied = true;
        }

        let mut local_addr = [0u8; 16];
        local_addr[..4].copy_from_slice(&row.dwLocalAddr.to_ne_bytes());
        let mut remote_addr = [0u8; 16];
        remote_addr[..4].copy_from_slice(&row.dwRemoteAddr.to_ne_bytes());

        out.push(ConnSample {
            key: ConnKey {
                pid: row.dwOwningPid,
                is_v6: false,
                local_addr,
                local_port: row.dwLocalPort,
                remote_addr,
                remote_port: row.dwRemotePort,
            },
            bytes_in,
            bytes_out,
        });
    }
}

fn query_ipv4_estats(row: &MIB_TCPROW_OWNER_PID) -> (u64, u64, bool) {
    let lh_row = MIB_TCPROW_LH {
        Anonymous: MIB_TCPROW_LH_0 {
            dwState: row.dwState,
        },
        dwLocalAddr: row.dwLocalAddr,
        dwLocalPort: row.dwLocalPort,
        dwRemoteAddr: row.dwRemoteAddr,
        dwRemotePort: row.dwRemotePort,
    };

    let rw = TCP_ESTATS_DATA_RW_v0 {
        EnableCollection: 1,
    };

    let set_res = unsafe {
        SetPerTcpConnectionEStats(
            &lh_row,
            TcpConnectionEstatsData,
            ptr::from_ref(&rw).cast::<u8>(),
            0,
            mem::size_of::<TCP_ESTATS_DATA_RW_v0>() as u32,
            0,
        )
    };
    if set_res == ERROR_ACCESS_DENIED {
        return (0, 0, true);
    }

    let mut rod: TCP_ESTATS_DATA_ROD_v0 = unsafe { mem::zeroed() };
    let get_res = unsafe {
        GetPerTcpConnectionEStats(
            &lh_row,
            TcpConnectionEstatsData,
            ptr::null_mut(),
            0,
            0,
            ptr::null_mut(),
            0,
            0,
            ptr::from_mut(&mut rod).cast::<u8>(),
            0,
            mem::size_of::<TCP_ESTATS_DATA_ROD_v0>() as u32,
        )
    };

    if get_res == NO_ERROR {
        (rod.DataBytesIn, rod.DataBytesOut, false)
    } else {
        (0, 0, get_res == ERROR_ACCESS_DENIED)
    }
}

fn collect_ipv6_connections(out: &mut Vec<ConnSample>, access_denied: &mut bool) {
    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            ptr::null_mut(),
            &mut size,
            0,
            u32::from(AF_INET6),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER && first != NO_ERROR {
        return;
    }
    if size == 0 {
        return;
    }

    let mut buf = vec![0u64; (size as usize).div_ceil(mem::size_of::<u64>())];
    let ret = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr().cast::<c_void>(),
            &mut size,
            0,
            u32::from(AF_INET6),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if ret != NO_ERROR {
        return;
    }

    let buf_bytes = buf.len() * mem::size_of::<u64>();
    let header_bytes = mem::size_of::<u32>();
    if buf_bytes < header_bytes {
        return;
    }

    let table_ptr = buf.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
    let raw_count = unsafe { (*table_ptr).dwNumEntries } as usize;
    let max_rows = (buf_bytes - header_bytes) / mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
    let count = raw_count.min(max_rows);
    let rows_ptr = unsafe { &raw const (*table_ptr).table }.cast::<MIB_TCP6ROW_OWNER_PID>();

    for i in 0..count {
        let row = unsafe { ptr::read_unaligned(rows_ptr.add(i)) };
        let (bytes_in, bytes_out, denied) = query_ipv6_estats(&row);
        if denied {
            *access_denied = true;
        }

        out.push(ConnSample {
            key: ConnKey {
                pid: row.dwOwningPid,
                is_v6: true,
                local_addr: row.ucLocalAddr,
                local_port: row.dwLocalPort,
                remote_addr: row.ucRemoteAddr,
                remote_port: row.dwRemotePort,
            },
            bytes_in,
            bytes_out,
        });
    }
}

fn query_ipv6_estats(row: &MIB_TCP6ROW_OWNER_PID) -> (u64, u64, bool) {
    let tcp6_row = MIB_TCP6ROW {
        State: row.dwState as i32,
        LocalAddr: IN6_ADDR {
            u: IN6_ADDR_0 {
                Byte: row.ucLocalAddr,
            },
        },
        dwLocalScopeId: row.dwLocalScopeId,
        dwLocalPort: row.dwLocalPort,
        RemoteAddr: IN6_ADDR {
            u: IN6_ADDR_0 {
                Byte: row.ucRemoteAddr,
            },
        },
        dwRemoteScopeId: row.dwRemoteScopeId,
        dwRemotePort: row.dwRemotePort,
    };

    let rw = TCP_ESTATS_DATA_RW_v0 {
        EnableCollection: 1,
    };

    let set_res = unsafe {
        SetPerTcp6ConnectionEStats(
            &tcp6_row,
            TcpConnectionEstatsData,
            ptr::from_ref(&rw).cast::<u8>(),
            0,
            mem::size_of::<TCP_ESTATS_DATA_RW_v0>() as u32,
            0,
        )
    };
    if set_res == ERROR_ACCESS_DENIED {
        return (0, 0, true);
    }

    let mut rod: TCP_ESTATS_DATA_ROD_v0 = unsafe { mem::zeroed() };
    let get_res = unsafe {
        GetPerTcp6ConnectionEStats(
            &tcp6_row,
            TcpConnectionEstatsData,
            ptr::null_mut(),
            0,
            0,
            ptr::null_mut(),
            0,
            0,
            ptr::from_mut(&mut rod).cast::<u8>(),
            0,
            mem::size_of::<TCP_ESTATS_DATA_ROD_v0>() as u32,
        )
    };

    if get_res == NO_ERROR {
        (rod.DataBytesIn, rod.DataBytesOut, false)
    } else {
        (0, 0, get_res == ERROR_ACCESS_DENIED)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    samples: &[ConnSample],
    access_denied: bool,
    conn_totals: &mut HashMap<ConnKey, (u64, u64)>,
    pid_sessions: &mut HashMap<u32, (u64, u64)>,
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
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );

    let mut active_keys = HashSet::with_capacity(samples.len());
    let mut pid_deltas: HashMap<u32, (u64, u64)> = HashMap::new();
    let mut active_pids: HashSet<u32> = HashSet::new();

    for sample in samples {
        active_keys.insert(sample.key);
        active_pids.insert(sample.key.pid);

        let (delta_rx, delta_tx) = match conn_totals.get(&sample.key) {
            Some(&(prev_rx, prev_tx)) => (
                sample.bytes_in.saturating_sub(prev_rx),
                sample.bytes_out.saturating_sub(prev_tx),
            ),
            None => {
                if is_baseline {
                    (0, 0)
                } else {
                    (sample.bytes_in, sample.bytes_out)
                }
            }
        };

        conn_totals.insert(sample.key, (sample.bytes_in, sample.bytes_out));

        let delta_entry = pid_deltas.entry(sample.key.pid).or_insert((0, 0));
        delta_entry.0 = delta_entry.0.saturating_add(delta_rx);
        delta_entry.1 = delta_entry.1.saturating_add(delta_tx);

        let sess_entry = pid_sessions.entry(sample.key.pid).or_insert((0, 0));
        sess_entry.0 = sess_entry.0.saturating_add(delta_rx);
        sess_entry.1 = sess_entry.1.saturating_add(delta_tx);
        *cumulative_rx = cumulative_rx.saturating_add(delta_rx);
        *cumulative_tx = cumulative_tx.saturating_add(delta_tx);
    }

    conn_totals.retain(|k, _| active_keys.contains(k));
    pid_sessions.retain(|pid, _| active_pids.contains(pid));

    let mut processes = Vec::with_capacity(active_pids.len());
    let mut total_rx_rate = 0.0;
    let mut total_tx_rate = 0.0;

    for pid in active_pids {
        let (delta_rx, delta_tx) = pid_deltas.get(&pid).copied().unwrap_or((0, 0));
        let (sess_rx, sess_tx) = pid_sessions.get(&pid).copied().unwrap_or((0, 0));

        let rx_rate = delta_rx as f64 / elapsed_secs;
        let tx_rate = delta_tx as f64 / elapsed_secs;
        let (name, is_system, exe_path, cmd) = resolve_process_metadata(sys, pid);

        total_rx_rate += rx_rate;
        total_tx_rate += tx_rate;

        processes.push(ProcessTraffic {
            pid,
            name,
            is_system,
            rx_rate,
            tx_rate,
            total_rx: sess_rx,
            total_tx: sess_tx,
            exe_path,
            cmd,
        });
    }

    let permission_notice = if access_denied {
        PermissionNotice::LimitedAccess {
            message:
                "Run as Administrator on Windows to enable per-socket byte counters (TCP EStats)."
                    .to_string(),
        }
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
) -> (String, bool, Option<String>, Option<String>) {
    if pid == 0 {
        return ("System Idle Process".to_string(), true, None, None);
    }
    if pid == 4 {
        return ("System".to_string(), true, None, None);
    }

    let Some(proc_info) = sys.process(Pid::from_u32(pid)) else {
        return (format!("pid:{pid}"), false, None, None);
    };

    let name = proc_info
        .name()
        .to_str()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("pid:{pid}"));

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

    let exe_is_system = exe.map(is_system_path).unwrap_or(false);
    let name_is_system = is_system_process_name(&name);

    (name, exe_is_system || name_is_system, exe_path, cmd)
}

fn is_system_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    lower.contains("\\windows\\system32\\") || lower.contains("\\windows\\syswow64\\")
}

fn is_system_process_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "system"
            | "svchost.exe"
            | "lsass.exe"
            | "services.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "msmpeng.exe"
            | "spoolsv.exe"
    )
}
