# packtra

A lightweight, rootless terminal UI (TUI) for monitoring live per-process network traffic — written in Rust.

See which applications and background system services are consuming your bandwidth in real time without leaving your terminal or running heavy GUI monitors.

## Features (v0.1)

- **Live Per-Process Speed & Totals**: Track real-time download (`RX/s`), upload (`TX/s`), and session transfer totals (`TOTAL RX`, `TOTAL TX`, `TOTAL`) per process.
- **Rootless on macOS**: Runs without `sudo` by reading macOS network statistics safely and enriching process names/metadata via OS process APIs.
- **Sorting & Live Filtering**: Sort by `RX/s`, `TX/s`, `TOTAL`, `PID`, or `PROCESS` (ascending/descending), and filter instantaneously by process name or PID.
- **System Process Toggle**: Switch between a full system view (including background daemons like `mDNSResponder`, `cloudd`, `apsd`, `mds_stores`) and a focused user-apps view.
- **Flexible Controls**: Switch between `Bytes/s` and `bits/s`, pause/resume updates, and adjust the sampling interval on the fly.
- **Permission-Aware Fallback**: Never crashes when process metadata or counters are restricted — displays all accessible data along with a clear status notice.
- **Demo Mode**: Preview the TUI anywhere using `--demo` with simulated traffic.

## Platform Support

| Platform | Status | Root / Admin Required |
| --- | --- | --- |
| **macOS** | Supported (v0.1) | No (rootless) |
| **Linux** | Planned (v0.2+) | — |
| **Windows** | Planned (v0.2+) | — |

The collector layer is abstracted behind a platform-agnostic `NetworkCollector` trait so Linux and Windows backends can be added cleanly.

## Installation

### From Source (Cargo)

```bash
cargo install --path .
```

Or build a release binary directly:

```bash
cargo build --release
./target/release/packtra
```

### Homebrew (macOS)

Once published to your tap:

```bash
brew install eemirhanzeyrek/tap/packtra
```

## Usage

```bash
# Start live monitoring (1s interval, Bytes/s)
packtra

# Custom refresh interval (2 seconds) and bits/s display
packtra --interval 2 --bits

# Hide system/background processes on startup
packtra --hide-system

# Start sorted by upload speed with a filter
packtra --sort tx --filter chrome

# Preview the UI with simulated data
packtra --demo
```

### CLI Options

| Flag | Description | Default |
| --- | --- | --- |
| `-i, --interval <SECS>` | Sampling interval in seconds (`1..=60`) | `1` |
| `-b, --bits` | Display speeds in `bits/s` (`b/s`, `Kb/s`, `Mb/s`) | `false` |
| `--hide-system` | Hide system and background processes on startup | `false` |
| `-s, --sort <COL>` | Initial sort column (`rx`, `tx`, `total`, `pid`, `name`) | `rx` |
| `-f, --filter <QUERY>` | Initial process name or PID filter | none |
| `--demo` | Run with simulated traffic data | `false` |

## Keybindings

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Navigate process list |
| `g` / `G` | Jump to top / bottom |
| `PgUp` / `PgDn` | Scroll by page |
| `1`..`5` or `←` / `→` | Sort by `RX/s`, `TX/s`, `TOTAL`, `PID`, `PROCESS` |
| `r` | Reverse sort direction |
| `/` | Filter by process name or PID |
| `Esc` | Clear filter / close help |
| `s` | Toggle system/background processes |
| `u` | Toggle `Bytes/s` and `bits/s` |
| `Space` or `p` | Pause / resume live updates |
| `+` / `-` | Increase / decrease sampling interval |
| `?` or `h` | Toggle help overlay |
| `q` or `Ctrl+C` | Quit |

## Roadmap

- **v0.2**: Application / multi-process grouping (collapse browser and Electron helper PIDs into a single expandable row)
- **v0.2**: Selected process detail panel (command/executable path, active sockets, and traffic history sparkline)
- **v0.2**: Non-interactive `--once` / `--json` snapshot output for scripting and automation
- **v0.3+**: Linux and Windows native collectors

## Contributing

Contributions, bug reports, and platform collector PRs are welcome! Please open an issue to discuss major changes before submitting a pull request.

## License

Licensed under the [MIT License](LICENSE).
