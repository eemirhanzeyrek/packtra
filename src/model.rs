/// Network traffic metrics for a single process.
#[derive(Debug, Clone)]
pub struct ProcessTraffic {
    pub pid: u32,
    pub name: String,
    pub is_system: bool,
    /// Current receive speed in bytes per second.
    pub rx_rate: f64,
    /// Current transmit speed in bytes per second.
    pub tx_rate: f64,
    /// Cumulative bytes received since monitoring started.
    pub total_rx: u64,
    /// Cumulative bytes transmitted since monitoring started.
    pub total_tx: u64,
}

impl ProcessTraffic {
    pub fn total_bytes(&self) -> u64 {
        self.total_rx.saturating_add(self.total_tx)
    }

    pub fn total_rate(&self) -> f64 {
        self.rx_rate + self.tx_rate
    }
}

/// Communicates collector permission state to the UI without crashing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionNotice {
    /// All accessible counters and metadata are being read normally.
    Full,
    /// Traffic counters are live, but some processes restricted full metadata.
    #[allow(dead_code)]
    PartialMetadata { restricted_count: usize },
    /// Collector encountered a permission or platform access limitation.
    LimitedAccess { message: String },
}

/// A point-in-time snapshot emitted by a network collector.
#[derive(Debug, Clone)]
pub struct TrafficSnapshot {
    pub processes: Vec<ProcessTraffic>,
    pub total_rx_rate: f64,
    pub total_tx_rate: f64,
    pub session_total_rx: u64,
    pub session_total_tx: u64,
    pub permission_notice: PermissionNotice,
}

impl TrafficSnapshot {
    pub fn empty(permission_notice: PermissionNotice) -> Self {
        Self {
            processes: Vec::new(),
            total_rx_rate: 0.0,
            total_tx_rate: 0.0,
            session_total_rx: 0,
            session_total_tx: 0,
            permission_notice,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    RxRate,
    TxRate,
    Total,
    Pid,
    Name,
}

impl SortColumn {
    pub const ALL: [SortColumn; 5] = [
        SortColumn::RxRate,
        SortColumn::TxRate,
        SortColumn::Total,
        SortColumn::Pid,
        SortColumn::Name,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn default_direction(self) -> SortDirection {
        match self {
            SortColumn::RxRate | SortColumn::TxRate | SortColumn::Total => {
                SortDirection::Descending
            }
            SortColumn::Pid | SortColumn::Name => SortDirection::Ascending,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortColumn::RxRate => "RX/s",
            SortColumn::TxRate => "TX/s",
            SortColumn::Total => "TOTAL",
            SortColumn::Pid => "PID",
            SortColumn::Name => "PROCESS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    pub fn toggle(self) -> Self {
        match self {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        }
    }

    pub fn arrow(self) -> &'static str {
        match self {
            SortDirection::Ascending => "▲",
            SortDirection::Descending => "▼",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitMode {
    Bytes,
    Bits,
}

impl UnitMode {
    pub fn toggle(self) -> Self {
        match self {
            UnitMode::Bytes => UnitMode::Bits,
            UnitMode::Bits => UnitMode::Bytes,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitMode::Bytes => "Bytes/s",
            UnitMode::Bits => "bits/s",
        }
    }
}
