# packtra

[![CI](https://github.com/eemirhanzeyrek/packtra/actions/workflows/ci.yml/badge.svg)](https://github.com/eemirhanzeyrek/packtra/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/eemirhanzeyrek/packtra)](https://github.com/eemirhanzeyrek/packtra/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

![packtra cover](assets/cover.png)

**Monitor Live Per-Process Network Traffic Without Leaving Your Terminal.**

`packtra` is a fast, lightweight, cross-platform terminal UI (TUI) written in Rust that shows which applications and background system services are consuming your bandwidth in real time. Track download (`RX/s`), upload (`TX/s`), and cumulative session transfer totals in one clean screen — without heavy GUI monitors.

---

## What It Does

`packtra` combines native OS network statistics, process metadata enrichment, and a responsive Ratatui interface so you can spot bandwidth hogs in seconds:

1. **Cross-Platform Per-Process Traffic Collection (`src/collector/`)**
   - **macOS (`macos.rs`):** Streams live `bytes_in` / `bytes_out` counters per process via `nettop` without requiring `sudo`, enriched with `sysinfo` metadata.
   - **Linux (`linux.rs`):** Queries kernel TCP counters (`tcp_info` `tcpi_bytes_received` / `tcpi_bytes_acked`) over `NETLINK_SOCK_DIAG` and maps socket inodes via `/proc/<pid>/fd` — works without root for your own processes.
   - **Windows (`windows.rs`):** Uses Win32 IP Helper (`GetExtendedTcpTable` + `TCP EStats`) to list active networked processes and stream per-socket `DataBytesIn` / `DataBytesOut` counters.
   - Computes real-time `RX/s` and `TX/s` rates alongside cumulative session totals (`TOTAL RX`, `TOTAL TX`, `TOTAL`).
2. **System & Background Process Visibility**
   - Automatically classifies background OS daemons and system services across macOS (`mDNSResponder`, `cloudd`, `apsd`, `mds_stores`, `ControlCenter`), Linux (`systemd-resolved`, `NetworkManager`, system UIDs), and Windows (`System`, `svchost.exe`, `lsass.exe`).
   - Press `s` anytime to toggle between the full system view and a focused user-apps view.
3. **Application Grouping, Detail Panel & Live Sparklines (`src/app.rs`, `src/ui.rs`)**
   - Collapse multi-process apps (Chrome, VS Code, Electron helpers, macOS `.app` bundles) into single aggregated rows (`a` / `Tab` or `--group`) and press `Enter` to expand child PIDs.
   - Inspect the selected process or app group's binary path, command line, and rolling 60-sample RX/TX sparkline trends (`d`).
   - Navigate with arrow keys, Vim bindings (`j` / `k`, `g` / `G`), or mouse click/scroll; sort by `RX/s`, `TX/s`, `TOTAL`, `PID`, or `PROCESS` (`1`–`5` or `←` / `→`); filter live (`/`), switch `Bytes/s` and `bits/s` (`u`), cycle accent themes (`t`), pause (`Space` / `p`), and adjust sampling rate (`+` / `-`).
4. **One-Shot CLI Table & JSON Output (`src/output.rs`)**
   - Use `packtra --once` or `packtra --json` (combinable with `--group`, `--hide-system`, `--sort`, and `--filter`) for scripts, `jq`, and automation without entering the TUI.
5. **Permission-Aware Safe Fallback (`src/model.rs`, `src/collector/mod.rs`)**
   - Never crashes when OS permissions or SIP restrict metadata for root-owned processes — displays all accessible traffic data and surfaces a clear status notice in the header.
   - Includes a built-in `--demo` mode with simulated traffic for previews, screenshots, and testing on any OS.

---

## Installation

### Homebrew (macOS & Linux)

```bash
brew install eemirhanzeyrek/tap/packtra
```

### Quick Install Script (macOS & Linux)

Downloads the latest verified release binary and installs it to `/usr/local/bin` (or `~/.local/bin`):

```bash
curl -fsSL https://raw.githubusercontent.com/eemirhanzeyrek/packtra/main/install.sh | sh
```

### Pre-Built Binaries (macOS, Linux & Windows)

Download the latest release archive for your platform from [GitHub Releases](https://github.com/eemirhanzeyrek/packtra/releases):

- **macOS (Apple Silicon):** `packtra-<tag>-aarch64-apple-darwin.tar.gz`
- **macOS (Intel):** `packtra-<tag>-x86_64-apple-darwin.tar.gz`
- **Linux (x86_64):** `packtra-<tag>-x86_64-unknown-linux-gnu.tar.gz`
- **Linux (ARM64):** `packtra-<tag>-aarch64-unknown-linux-gnu.tar.gz`
- **Windows (x86_64):** `packtra-<tag>-x86_64-pc-windows-msvc.zip`

### Build from Source (Rust / Cargo)

Requires Rust 1.85+ (Edition 2024):

```bash
git clone https://github.com/eemirhanzeyrek/packtra.git
cd packtra
cargo install --path .
```

### Platform Support

| Platform | Status | Privileges | Backend |
| :--- | :--- | :--- | :--- |
| **macOS** (Apple Silicon & Intel) | Supported | Rootless | `nettop` CSV stream + `sysinfo` metadata enrichment |
| **Linux** (x86_64 & ARM64) | Supported | Rootless (own processes) / `sudo` for all | Native `NETLINK_SOCK_DIAG` (`tcp_info`) + `/proc/<pid>/fd` |
| **Windows** (x86_64) | Supported | Standard (list) / Admin (EStats bytes) | Native Win32 `GetExtendedTcpTable` + `TCP EStats` |

---

## Usage

Launch the interactive TUI:

```bash
packtra
```

![packtra interactive demo](assets/demo.gif)

### CLI Options & Examples

```bash
# Start live monitoring with defaults (1s interval, Bytes/s, sorted by RX/s)
packtra

# Group multi-process apps (Chrome, VS Code, Electron) on startup
packtra --group

# Custom sampling interval (2 seconds) and bits/s display
packtra --interval 2 --bits

# Hide system and background processes on startup
packtra --hide-system

# One-shot table or JSON output for scripts & jq
packtra --once --group
packtra --json --hide-system | jq '.processes[:5]'

# Preview the TUI anywhere with simulated traffic
packtra --demo
```

| Flag | Description | Default |
| :--- | :--- | :--- |
| `-i, --interval <SECS>` | Sampling interval in seconds (`1..=60`) | `1` |
| `-b, --bits` | Display throughput in `bits/s` (`b/s`, `Kb/s`, `Mb/s`) instead of bytes | `false` |
| `--hide-system` | Hide system and background processes on startup | `false` |
| `-g, --group` | Group multi-process applications into single expandable rows | `false` |
| `-s, --sort <COL>` | Initial sort column (`rx`, `tx`, `total`, `pid`, `name`) | `rx` |
| `-f, --filter <QUERY>` | Initial filter query (matches process name, app group, or PID) | none |
| `--once` | Capture one active sample and print a formatted table, then exit | `false` |
| `--json` | Capture one active sample and print JSON, then exit (implies `--once`) | `false` |
| `--demo` | Run with simulated traffic data | `false` |

### Keyboard Shortcuts

| Key | Action |
| :--- | :--- |
| `↑` / `↓` or `j` / `k` | Navigate process list |
| `Mouse` | Click row to select / scroll wheel to navigate |
| `g` / `G` | Jump to top / bottom |
| `PgUp` / `PgDn` | Scroll by page |
| `a` / `Tab` | Toggle application / multi-process grouping |
| `Enter` | Expand / collapse selected app group |
| `d` | Toggle process detail & sparkline panel |
| `1`–`5` or `←` / `→` | Sort by `RX/s`, `TX/s`, `TOTAL`, `PID`, or `PROCESS` |
| `r` | Reverse sort direction |
| `/` | Live filter by process name, app group, or PID |
| `Esc` | Clear active filter or close help dialog |
| `s` | Toggle system and background processes |
| `u` | Toggle `Bytes/s` and `bits/s` units |
| `t` | Cycle accent theme (`Cyan` / `Emerald` / `Amber` / `Rose` / `Mono`) |
| `Space` / `p` | Pause / resume live updates |
| `+` / `-` | Increase / decrease sampling interval |
| `?` / `h` | Toggle help dialog |
| `q` / `Ctrl+C` | Quit |

---

## Roadmap

- **v0.4:** Active remote socket / endpoint inspection inside the process detail panel
- **v0.4:** Optional UDP / eBPF backend on Linux and persistent user config file (`~/.config/packtra/config.toml`)
- **v0.4:** `crates.io` release (`cargo install packtra`)

---

## Repository Structure

```text
packtra/
├── Cargo.toml                  # Crate manifest, dependencies & optimized release profile
├── Cargo.lock                  # Reproducible dependency lockfile
├── README.md                   # Documentation
├── CHANGELOG.md                # Release history (Keep a Changelog)
├── CONTRIBUTING.md             # Contributor guide & development workflow
├── LICENSE                     # MIT License
├── .gitignore                  # Build, OS, IDE & secret exclusions
├── install.sh                  # One-line macOS & Linux installer with SHA-256 verification
├── assets/
│   ├── cover.png               # Project hero banner & social preview
│   ├── demo.gif                # Live terminal recording
│   └── demo.tape               # Charmbracelet VHS script for recording README demo GIF
├── .github/
│   ├── ISSUE_TEMPLATE/         # Bug report & feature request forms
│   ├── PULL_REQUEST_TEMPLATE.md
│   └── workflows/
│       ├── ci.yml              # Automated test & clippy CI (macOS, Linux, Windows)
│       └── release.yml         # Automated multi-platform GitHub Releases & Homebrew tap updates on v* tags
└── src/
    ├── main.rs                 # Entrypoint, terminal lifecycle, mouse & key event loop
    ├── cli.rs                  # CLI argument definitions (clap)
    ├── app.rs                  # TUI state machine, app grouping, sparkline history & themes
    ├── ui.rs                   # Ratatui layout, process table, detail/sparkline panel & modals
    ├── output.rs               # Non-interactive --once table & --json snapshot formatter
    ├── model.rs                # Domain types (ProcessTraffic, TrafficSnapshot, SortColumn, UnitMode)
    ├── format.rs               # Human-readable throughput & byte size formatters
    └── collector/
        ├── mod.rs              # Platform-agnostic NetworkCollector trait, handle & demo collector
        ├── macos.rs            # Rootless macOS collector (`nettop` CSV stream + `sysinfo`)
        ├── linux.rs            # Native Linux collector (`NETLINK_SOCK_DIAG` + `/proc/<pid>/fd`)
        └── windows.rs          # Native Windows collector (Win32 IP Helper + `TCP EStats`)
```

---

## License

packtra is available under the MIT license. See the [LICENSE](LICENSE) file for more info.

## Author

[@eemirhanzeyrek](https://github.com/eemirhanzeyrek)
