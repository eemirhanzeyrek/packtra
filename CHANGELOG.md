# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-04

### Added
- Native Linux collector (`NETLINK_SOCK_DIAG` `tcp_info` counters + `/proc/<pid>/fd` inode mapping) with rootless support for user processes and permission-aware fallback.
- Native Windows collector (Win32 `GetExtendedTcpTable` + `TCP EStats`) with graceful fallback when running without Administrator privileges.
- Multi-platform CI and release matrix for macOS (Apple Silicon & Intel), Linux (x86_64 & ARM64), and Windows (x86_64).

## [0.1.0] - 2026-12-04

### Added
- Rootless macOS per-process network traffic collector powered by `nettop` CSV streaming and `sysinfo` metadata enrichment.
- Interactive Ratatui TUI showing live `RX/s`, `TX/s`, and session transfer totals (`TOTAL RX`, `TOTAL TX`, `TOTAL`).
- Sorting by `RX/s`, `TX/s`, `TOTAL`, `PID`, or `PROCESS` with ascending/descending toggle.
- Live filtering by process name or PID (`/`).
- Toggle to show/hide system and background processes (`s`).
- Unit switching between `Bytes/s` and `bits/s` (`u`), pause/resume (`Space`/`p`), dynamic sampling interval (`+`/`-`), and help overlay (`?`).
- Permission-aware status notices and safe fallback when process metadata or counters are restricted.
- `--demo` mode with simulated traffic for previews and testing.
