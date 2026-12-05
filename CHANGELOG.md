# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1] - 2026-12-05

### Fixed
- **macOS `nettop` stdout buffering:** Switched macOS collector to unbuffered `nettop -L 1` snapshots per tick (~10ms), fixing delayed live TUI updates and empty `--once` / `--json` output caused by macOS libc pipe block-buffering.
- **Memory & PID reuse safety:** Prune exited PIDs from collector state maps across macOS, Linux, and Windows while keeping session totals monotonic.
- **Windows Win32 table bounds check:** Clamp `GetExtendedTcpTable` row iteration to the allocated buffer size in `src/collector/windows.rs`.
- **CLI notices & formatting:** Surface `LimitedAccess` permission notices in `--once` table mode, formatted the entire codebase with `rustfmt`, and enforced `cargo fmt --all -- --check` in CI.

## [0.3.0] - 2026-12-04

### Added
- **Application / Multi-Process Grouping (`a` / `Tab` or `--group`):** Collapse multi-process apps (Chrome, VS Code, Electron helpers, macOS `.app` bundles) into single aggregated rows and press `Enter` to expand/inspect child PIDs.
- **Selected Process Detail Panel & Live Sparklines (`d`):** Inspect executable path, command line, PID list, and live 60-sample RX/TX sparkline trends directly below the process table.
- **Non-Interactive Output Modes (`--once`, `--json`):** Capture a single active traffic sample as a formatted CLI table or structured JSON for scripts, `jq`, and automation (supports `--group`, `--hide-system`, `--sort`, and `--filter`).
- **TUI Ergonomics:** Added accent theme cycling (`t`: Cyan / Emerald / Amber / Rose / Mono) and mouse click-to-select / scroll-wheel navigation.
- **Distribution & Community:** Added `install.sh` one-line installer with SHA-256 verification and GitHub issue/PR templates.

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
