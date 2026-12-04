# Contributing to packtra

Thank you for considering contributing to `packtra`! All contributions, from bug reports and documentation improvements to new platform collectors and TUI enhancements, are welcome.

## Development Setup

Requirements:
- Rust stable toolchain (1.85+, Edition 2024)

```bash
git clone https://github.com/eemirhanzeyrek/packtra.git
cd packtra
cargo test
cargo run

# Or run with simulated traffic data (works on any OS)
cargo run -- --demo
```

## Before Opening a Pull Request

Please run the exact checks that GitHub Actions CI enforces:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Commit Messages

We follow [Conventional Commits](https://www.conventionalcommits.org/):
- `feat:` for new user-facing features
- `fix:` for bug fixes
- `docs:` for documentation updates
- `refactor:` for internal code improvements
- `test:` for adding or updating tests
- `chore:` for build/CI/maintenance tasks

## Where to Contribute

- **Platform Collectors:** Improve the macOS collector (`src/collector/macos.rs`) or implement new `NetworkCollector` backends for Linux (Netlink / eBPF) and Windows (IP Helper / ETW) under `src/collector/`.
- **Process Grouping & Enrichment:** Group multi-process desktop apps (browsers, Electron apps) and add detailed socket/command inspection.
- **TUI & UX:** Enhance layout, sparklines, accessibility, or keyboard ergonomics in `src/ui.rs` and `src/app.rs`.
- **CLI & Scripting:** Add non-interactive `--once` / `--json` snapshot output modes.
