use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::mem;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::collector::{CollectorCommand, NetworkCollector};
use crate::model::{PermissionNotice, ProcessTraffic, TrafficSnapshot};

const NETLINK_SOCK_DIAG: libc::c_int = 4;
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const NLM_F_REQUEST: u16 = 0x01;
const NLM_F_DUMP: u16 = 0x300;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const INET_DIAG_INFO: u16 = 2;
const TCPF_ALL: u32 = 0xFFFF;

/// Offsets of `tcpi_bytes_acked` and `tcpi_bytes_received` in Linux UAPI `struct tcp_info`.
const TCPI_BYTES_ACKED_OFFSET: usize = 120;
const TCPI_BYTES_RECEIVED_OFFSET: usize = 128;
const TCPI_MIN_LEN: usize = 136;

#[repr(C)]
#[derive(Clone, Copy)]
struct NlMsgHdr {
    nlmsg_len: u32,
    nlmsg_type: u16,
    nlmsg_flags: u16,
    nlmsg_seq: u32,
    nlmsg_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InetDiagSockId {
    idiag_sport: u16,
    idiag_dport: u16,
    idiag_src: [u32; 4],
    idiag_dst: [u32; 4],
    idiag_if: u32,
    idiag_cookie: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InetDiagReqV2 {
    sdiag_family: u8,
    sdiag_protocol: u8,
    idiag_ext: u8,
    pad: u8,
    idiag_states: u32,
    id: InetDiagSockId,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InetDiagMsg {
    idiag_family: u8,
    idiag_state: u8,
    idiag_timer: u8,
    idiag_retrans: u8,
    id: InetDiagSockId,
    idiag_expires: u32,
    idiag_rqueue: u32,
    idiag_wqueue: u32,
    idiag_uid: u32,
    idiag_inode: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RtAttr {
    rta_len: u16,
    rta_type: u16,
}

#[repr(C)]
struct DiagRequest {
    nlh: NlMsgHdr,
    req: InetDiagReqV2,
}

#[derive(Debug, Clone, Copy)]
struct SocketStats {
    inode: u32,
    bytes_in: u64,
    bytes_out: u64,
}

struct OwnedFd(libc::c_int);

impl Drop for OwnedFd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

/// Rootless-friendly Linux collector using Netlink `SOCK_DIAG` (`tcp_info`) and `/proc/<pid>/fd`.
pub struct LinuxCollector;

impl LinuxCollector {
    pub fn new() -> Self {
        Self
    }
}

impl NetworkCollector for LinuxCollector {
    fn run(
        self: Box<Self>,
        initial_interval_secs: u64,
        tx: Sender<TrafficSnapshot>,
        cmd_rx: Receiver<CollectorCommand>,
    ) {
        let mut interval = initial_interval_secs.max(1);
        let mut sys = System::new();
        let mut socket_totals: HashMap<u32, (u64, u64)> = HashMap::new();
        let mut pid_sessions: HashMap<u32, (u64, u64)> = HashMap::new();
        let mut cumulative_rx = 0u64;
        let mut cumulative_tx = 0u64;
        let mut last_sample_time: Option<Instant> = None;

        let nl_fd = match open_netlink_sock_diag() {
            Ok(fd) => fd,
            Err(err) => {
                let _ = tx.send(TrafficSnapshot::empty(PermissionNotice::LimitedAccess {
                    message: err,
                }));
                while let Ok(cmd) = cmd_rx.recv() {
                    if matches!(cmd, CollectorCommand::Shutdown) {
                        break;
                    }
                }
                return;
            }
        };

        loop {
            let now = Instant::now();
            let is_baseline = last_sample_time.is_none();
            let elapsed_secs = last_sample_time
                .map(|prev| now.duration_since(prev).as_secs_f64().max(0.1))
                .unwrap_or(interval as f64);
            last_sample_time = Some(now);

            let (inode_to_pid, restricted_procs) = scan_proc_socket_inodes();
            let mut sockets = Vec::new();
            let mut query_error = None;

            for family in [libc::AF_INET as u8, libc::AF_INET6 as u8] {
                match query_tcp_sockets(nl_fd.0, family) {
                    Ok(mut list) => sockets.append(&mut list),
                    Err(e) => {
                        if query_error.is_none() {
                            query_error = Some(e);
                        }
                    }
                }
            }

            if sockets.is_empty()
                && let Some(err) = query_error
            {
                let _ = tx.send(TrafficSnapshot::empty(PermissionNotice::LimitedAccess {
                    message: err,
                }));
            } else {
                let snapshot = build_snapshot(
                    &sockets,
                    &inode_to_pid,
                    restricted_procs,
                    &mut socket_totals,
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

fn open_netlink_sock_diag() -> Result<OwnedFd, String> {
    let fd = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM, NETLINK_SOCK_DIAG) };
    if fd < 0 {
        return Err(format!(
            "Failed to open NETLINK_SOCK_DIAG socket: {}",
            std::io::Error::last_os_error()
        ));
    }

    let timeout = libc::timeval {
        tv_sec: 2,
        tv_usec: 0,
    };
    unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&timeout as *const libc::timeval).cast(),
            mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
    }

    Ok(OwnedFd(fd))
}

fn query_tcp_sockets(fd: libc::c_int, family: u8) -> Result<Vec<SocketStats>, String> {
    let req = DiagRequest {
        nlh: NlMsgHdr {
            nlmsg_len: mem::size_of::<DiagRequest>() as u32,
            nlmsg_type: SOCK_DIAG_BY_FAMILY,
            nlmsg_flags: NLM_F_REQUEST | NLM_F_DUMP,
            nlmsg_seq: u32::from(family),
            nlmsg_pid: 0,
        },
        req: InetDiagReqV2 {
            sdiag_family: family,
            sdiag_protocol: libc::IPPROTO_TCP as u8,
            idiag_ext: 1 << (INET_DIAG_INFO - 1),
            pad: 0,
            idiag_states: TCPF_ALL,
            id: InetDiagSockId::default(),
        },
    };

    let mut addr: libc::sockaddr_nl = unsafe { mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;

    let sent = unsafe {
        libc::sendto(
            fd,
            (&req as *const DiagRequest).cast(),
            mem::size_of::<DiagRequest>(),
            0,
            (&addr as *const libc::sockaddr_nl).cast(),
            mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    };
    if sent < 0 {
        return Err(format!(
            "Failed to send NETLINK_SOCK_DIAG request: {}",
            std::io::Error::last_os_error()
        ));
    }

    let mut results = Vec::new();
    let mut buf = vec![0u8; 65_536];

    loop {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), 0) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("Failed to read NETLINK_SOCK_DIAG response: {err}"));
        }
        if n == 0 {
            break;
        }

        let len = n as usize;
        let mut offset = 0usize;
        let mut done = false;

        while offset + mem::size_of::<NlMsgHdr>() <= len {
            let nlh =
                unsafe { std::ptr::read_unaligned(buf.as_ptr().add(offset).cast::<NlMsgHdr>()) };
            let msg_len = nlh.nlmsg_len as usize;
            if msg_len < mem::size_of::<NlMsgHdr>() || offset + msg_len > len {
                break;
            }

            match nlh.nlmsg_type {
                NLMSG_DONE => {
                    done = true;
                    break;
                }
                NLMSG_ERROR => {
                    done = true;
                    break;
                }
                SOCK_DIAG_BY_FAMILY => {
                    let payload = &buf[offset + mem::size_of::<NlMsgHdr>()..offset + msg_len];
                    if let Some(stats) = parse_inet_diag_msg(payload) {
                        results.push(stats);
                    }
                }
                _ => {}
            }

            offset += align4(msg_len);
        }

        if done {
            break;
        }
    }

    Ok(results)
}

fn parse_inet_diag_msg(payload: &[u8]) -> Option<SocketStats> {
    let hdr_size = mem::size_of::<InetDiagMsg>();
    if payload.len() < hdr_size {
        return None;
    }

    let msg = unsafe { std::ptr::read_unaligned(payload.as_ptr().cast::<InetDiagMsg>()) };
    let inode = msg.idiag_inode;
    if inode == 0 {
        return None;
    }

    let mut bytes_in = 0u64;
    let mut bytes_out = 0u64;

    let mut offset = align4(hdr_size);
    while offset + mem::size_of::<RtAttr>() <= payload.len() {
        let rta =
            unsafe { std::ptr::read_unaligned(payload.as_ptr().add(offset).cast::<RtAttr>()) };
        let rta_len = rta.rta_len as usize;
        if rta_len < mem::size_of::<RtAttr>() || offset + rta_len > payload.len() {
            break;
        }

        if rta.rta_type == INET_DIAG_INFO {
            let attr_data = &payload[offset + mem::size_of::<RtAttr>()..offset + rta_len];
            if let Some((rx, tx)) = parse_tcp_info_bytes(attr_data) {
                bytes_in = rx;
                bytes_out = tx;
            }
            break;
        }

        offset += align4(rta_len);
    }

    Some(SocketStats {
        inode,
        bytes_in,
        bytes_out,
    })
}

fn parse_tcp_info_bytes(data: &[u8]) -> Option<(u64, u64)> {
    if data.len() < TCPI_MIN_LEN {
        return None;
    }
    let bytes_out = u64::from_ne_bytes(
        data[TCPI_BYTES_ACKED_OFFSET..TCPI_BYTES_ACKED_OFFSET + 8]
            .try_into()
            .ok()?,
    );
    let bytes_in = u64::from_ne_bytes(
        data[TCPI_BYTES_RECEIVED_OFFSET..TCPI_BYTES_RECEIVED_OFFSET + 8]
            .try_into()
            .ok()?,
    );
    Some((bytes_in, bytes_out))
}

#[inline]
fn align4(len: usize) -> usize {
    (len + 3) & !3
}

fn scan_proc_socket_inodes() -> (HashMap<u32, u32>, usize) {
    let mut map = HashMap::new();
    let mut restricted_procs = 0usize;

    let Ok(entries) = fs::read_dir("/proc") else {
        return (map, restricted_procs);
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };

        let fd_dir = entry.path().join("fd");
        let fds = match fs::read_dir(&fd_dir) {
            Ok(rd) => rd,
            Err(e) => {
                if e.kind() == ErrorKind::PermissionDenied {
                    restricted_procs += 1;
                }
                continue;
            }
        };

        for fd_entry in fds.flatten() {
            if let Ok(target) = fs::read_link(fd_entry.path())
                && let Some(target_str) = target.to_str()
                && let Some(inode) = parse_socket_inode_link(target_str)
            {
                map.insert(inode, pid);
            }
        }
    }

    (map, restricted_procs)
}

fn parse_socket_inode_link(link: &str) -> Option<u32> {
    let inner = link.strip_prefix("socket:[")?.strip_suffix(']')?;
    inner.parse::<u32>().ok()
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    sockets: &[SocketStats],
    inode_to_pid: &HashMap<u32, u32>,
    restricted_procs: usize,
    socket_totals: &mut HashMap<u32, (u64, u64)>,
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
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_user(UpdateKind::OnlyIfNotSet),
    );

    let mut active_inodes = HashSet::with_capacity(sockets.len());
    let mut pid_deltas: HashMap<u32, (u64, u64)> = HashMap::new();
    let mut active_pids: HashSet<u32> = HashSet::new();

    for sock in sockets {
        active_inodes.insert(sock.inode);
        let Some(&pid) = inode_to_pid.get(&sock.inode) else {
            continue;
        };
        active_pids.insert(pid);

        let (delta_rx, delta_tx) = match socket_totals.get(&sock.inode) {
            Some(&(prev_rx, prev_tx)) => (
                sock.bytes_in.saturating_sub(prev_rx),
                sock.bytes_out.saturating_sub(prev_tx),
            ),
            None => {
                if is_baseline {
                    (0, 0)
                } else {
                    (sock.bytes_in, sock.bytes_out)
                }
            }
        };

        socket_totals.insert(sock.inode, (sock.bytes_in, sock.bytes_out));

        let delta_entry = pid_deltas.entry(pid).or_insert((0, 0));
        delta_entry.0 = delta_entry.0.saturating_add(delta_rx);
        delta_entry.1 = delta_entry.1.saturating_add(delta_tx);

        let sess_entry = pid_sessions.entry(pid).or_insert((0, 0));
        sess_entry.0 = sess_entry.0.saturating_add(delta_rx);
        sess_entry.1 = sess_entry.1.saturating_add(delta_tx);
        *cumulative_rx = cumulative_rx.saturating_add(delta_rx);
        *cumulative_tx = cumulative_tx.saturating_add(delta_tx);
    }

    // Prune closed sockets and exited PIDs so maps stay bounded.
    socket_totals.retain(|inode, _| active_inodes.contains(inode));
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

    let permission_notice = if restricted_procs > 0 {
        PermissionNotice::PartialMetadata {
            restricted_count: restricted_procs,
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

    let uid_is_system = proc_info.user_id().map(|uid| **uid < 1000).unwrap_or(false);
    let exe_is_system = exe.map(is_system_path).unwrap_or(false);

    (name, uid_is_system || exe_is_system, exe_path, cmd)
}

fn is_system_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("/usr/lib/systemd/")
        || s.starts_with("/lib/systemd/")
        || s.starts_with("/sbin/")
        || s.starts_with("/usr/sbin/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_socket_inode_links() {
        assert_eq!(parse_socket_inode_link("socket:[123456]"), Some(123_456));
        assert_eq!(parse_socket_inode_link("pipe:[999]"), None);
        assert_eq!(parse_socket_inode_link("/dev/null"), None);
    }

    #[test]
    fn parses_tcp_info_byte_counters() {
        let mut buf = vec![0u8; TCPI_MIN_LEN];
        buf[TCPI_BYTES_ACKED_OFFSET..TCPI_BYTES_ACKED_OFFSET + 8]
            .copy_from_slice(&42_000u64.to_ne_bytes());
        buf[TCPI_BYTES_RECEIVED_OFFSET..TCPI_BYTES_RECEIVED_OFFSET + 8]
            .copy_from_slice(&98_000u64.to_ne_bytes());

        let (rx, tx) = parse_tcp_info_bytes(&buf).expect("should parse tcp_info");
        assert_eq!(rx, 98_000);
        assert_eq!(tx, 42_000);
        assert!(parse_tcp_info_bytes(&buf[..64]).is_none());
    }
}
