use clap::{Parser, ValueEnum};

use crate::model::{SortColumn, UnitMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSort {
    Rx,
    Tx,
    Total,
    Pid,
    Name,
}

impl From<CliSort> for SortColumn {
    fn from(value: CliSort) -> Self {
        match value {
            CliSort::Rx => SortColumn::RxRate,
            CliSort::Tx => SortColumn::TxRate,
            CliSort::Total => SortColumn::Total,
            CliSort::Pid => SortColumn::Pid,
            CliSort::Name => SortColumn::Name,
        }
    }
}

/// Real-time, rootless per-process network traffic monitor for your terminal.
#[derive(Debug, Parser)]
#[command(name = "packtra", version, about, long_about = None)]
pub struct Cli {
    /// Sampling interval in seconds (1-60)
    #[arg(short, long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..=60))]
    pub interval: u64,

    /// Display throughput in bits per second (b/s, Kb/s, Mb/s) instead of bytes
    #[arg(short, long)]
    pub bits: bool,

    /// Hide system and background processes on startup
    #[arg(long)]
    pub hide_system: bool,

    /// Initial sort column
    #[arg(short, long, value_enum, default_value_t = CliSort::Rx)]
    pub sort: CliSort,

    /// Initial filter query (matches process name or PID)
    #[arg(short, long)]
    pub filter: Option<String>,

    /// Run with simulated traffic data (useful for previews and testing)
    #[arg(long)]
    pub demo: bool,
}

impl Cli {
    pub fn unit_mode(&self) -> UnitMode {
        if self.bits {
            UnitMode::Bits
        } else {
            UnitMode::Bytes
        }
    }
}
