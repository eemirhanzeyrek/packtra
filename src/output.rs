use std::time::Duration;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::app::{App, DisplayRow};
use crate::cli::Cli;
use crate::collector::{CollectorHandle, create_collector};
use crate::format::{format_bytes, format_rate};
use crate::model::{PermissionNotice, ProcessTraffic};

#[derive(Debug, Serialize)]
struct JsonGroupEntry {
    name: String,
    pids: Vec<u32>,
    is_system: bool,
    rx_rate: f64,
    tx_rate: f64,
    total_rx: u64,
    total_tx: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    exe_path: Option<String>,
}

#[derive(Debug, Serialize)]
struct JsonOutput {
    version: &'static str,
    interval_secs: u64,
    grouped: bool,
    total_rx_rate: f64,
    total_tx_rate: f64,
    session_total_rx: u64,
    session_total_tx: u64,
    permission_notice: PermissionNotice,
    #[serde(skip_serializing_if = "Option::is_none")]
    processes: Option<Vec<ProcessTraffic>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    groups: Option<Vec<JsonGroupEntry>>,
}

/// Captures one active sample (baseline + one interval for real rates) and prints
/// either JSON (`--json`) or a clean formatted table (`--once`) to stdout.
pub fn run_once(cli: &Cli) -> Result<()> {
    let collector = create_collector(cli.demo);
    let mut handle = CollectorHandle::spawn(collector, cli.interval);
    let mut app = App::from_cli(cli);

    // Demo mode emits non-zero rates on the first snapshot; live collectors need
    // 2 samples (baseline + delta) to compute accurate RX/s and TX/s.
    let target_samples = if cli.demo { 1 } else { 2 };
    let timeout = Duration::from_secs(cli.interval.saturating_mul(2) + 5);

    let mut received = 0usize;
    while received < target_samples {
        match handle.rx.recv_timeout(timeout) {
            Ok(snapshot) => {
                let is_limited = matches!(
                    snapshot.permission_notice,
                    PermissionNotice::LimitedAccess { .. }
                );
                app.on_snapshot(snapshot);
                received += 1;
                if is_limited {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    handle.shutdown();

    if cli.json {
        print_json(&app, cli)
    } else {
        print_table(&app);
        Ok(())
    }
}

fn print_json(app: &App, cli: &Cli) -> Result<()> {
    let rows = app.display_rows();

    let (processes, groups) = if cli.group {
        let grouped: Vec<JsonGroupEntry> = rows
            .into_iter()
            .filter_map(|row| match row {
                DisplayRow::GroupHeader {
                    name,
                    pids,
                    is_system,
                    rx_rate,
                    tx_rate,
                    total_rx,
                    total_tx,
                    exe_path,
                    ..
                } => Some(JsonGroupEntry {
                    name,
                    pids,
                    is_system,
                    rx_rate,
                    tx_rate,
                    total_rx,
                    total_tx,
                    exe_path,
                }),
                DisplayRow::Process(p) => Some(JsonGroupEntry {
                    name: p.app_group_name(),
                    pids: vec![p.pid],
                    is_system: p.is_system,
                    rx_rate: p.rx_rate,
                    tx_rate: p.tx_rate,
                    total_rx: p.total_rx,
                    total_tx: p.total_tx,
                    exe_path: p.exe_path,
                }),
                DisplayRow::GroupChild(_) => None,
            })
            .collect();
        (None, Some(grouped))
    } else {
        let procs: Vec<ProcessTraffic> = app.visible_processes().into_iter().cloned().collect();
        (Some(procs), None)
    };

    let payload = JsonOutput {
        version: env!("CARGO_PKG_VERSION"),
        interval_secs: cli.interval,
        grouped: cli.group,
        total_rx_rate: app.snapshot.total_rx_rate,
        total_tx_rate: app.snapshot.total_tx_rate,
        session_total_rx: app.snapshot.session_total_rx,
        session_total_tx: app.snapshot.session_total_tx,
        permission_notice: app.snapshot.permission_notice.clone(),
        processes,
        groups,
    };

    let json = serde_json::to_string_pretty(&payload).context("failed to serialize JSON output")?;
    println!("{json}");
    Ok(())
}

fn print_table(app: &App) {
    let rows = app.display_rows();
    let unit = app.unit_mode;

    println!(
        "{:>8}  {:<30}  {:<4}  {:>12}  {:>12}  {:>10}",
        "PID", "PROCESS", "TYPE", "RX/s", "TX/s", "TOTAL"
    );
    println!("{}", "-".repeat(86));

    for row in rows {
        match row {
            DisplayRow::Process(p) => {
                println!(
                    "{:>8}  {:<30}  {:<4}  {:>12}  {:>12}  {:>10}",
                    p.pid,
                    truncate(&p.name, 30),
                    if p.is_system { "sys" } else { "app" },
                    format_rate(p.rx_rate, unit),
                    format_rate(p.tx_rate, unit),
                    format_bytes(p.total_bytes()),
                );
            }
            DisplayRow::GroupHeader {
                name,
                pids,
                is_system,
                rx_rate,
                tx_rate,
                total_rx,
                total_tx,
                ..
            } => {
                let label = format!("{name} ({} PIDs)", pids.len());
                println!(
                    "{:>8}  {:<30}  {:<4}  {:>12}  {:>12}  {:>10}",
                    format!("x{}", pids.len()),
                    truncate(&label, 30),
                    if is_system { "sys" } else { "app" },
                    format_rate(rx_rate, unit),
                    format_rate(tx_rate, unit),
                    format_bytes(total_rx.saturating_add(total_tx)),
                );
            }
            DisplayRow::GroupChild(_) => {}
        }
    }

    println!("{}", "-".repeat(86));
    println!(
        "Total: RX {}  |  TX {}  |  Session RX {}  |  Session TX {}",
        format_rate(app.snapshot.total_rx_rate, unit),
        format_rate(app.snapshot.total_tx_rate, unit),
        format_bytes(app.snapshot.session_total_rx),
        format_bytes(app.snapshot.session_total_tx),
    );
    if let PermissionNotice::LimitedAccess { message } = &app.snapshot.permission_notice {
        eprintln!("Notice: {message}");
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars >= 3 {
        let mut short: String = s.chars().take(max_chars - 1).collect();
        short.push('…');
        short
    } else {
        taken
    }
}
