use serde::Serialize;

/// Network traffic metrics for a single process.
#[derive(Debug, Clone, Serialize)]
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
    /// Executable path if accessible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
    /// Full command line if accessible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd: Option<String>,
}

impl ProcessTraffic {
    pub fn total_bytes(&self) -> u64 {
        self.total_rx.saturating_add(self.total_tx)
    }

    pub fn total_rate(&self) -> f64 {
        self.rx_rate + self.tx_rate
    }

    /// Derives a clean application group name for collapsing multi-process apps
    /// (e.g. Chrome/Electron helpers, macOS `.app` bundles, Windows `.exe` helpers).
    pub fn app_group_name(&self) -> String {
        if let Some(ref exe) = self.exe_path
            && let Some(bundle) = extract_macos_app_bundle(exe)
        {
            return bundle.to_string();
        }
        normalize_helper_name(&self.name)
    }
}

fn extract_macos_app_bundle(exe_path: &str) -> Option<&str> {
    let before_app = exe_path.split(".app/Contents/").next()?;
    if before_app.len() == exe_path.len() {
        return None;
    }
    let name = before_app.rsplit('/').next()?;
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn normalize_helper_name(name: &str) -> String {
    let trimmed = name.trim();
    let without_exe = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);

    // Strip common multi-process helper suffixes (e.g. "Google Chrome Helper (Renderer)").
    let base = if let Some((prefix, _)) = without_exe.split_once(" Helper") {
        prefix.trim()
    } else if let Some(prefix) = without_exe.strip_suffix(" H") {
        // macOS nettop 15-char truncation of "... Helper"
        prefix.trim()
    } else if let Some(prefix) = without_exe.strip_suffix("-helper") {
        prefix.trim()
    } else {
        without_exe
    };

    if base.is_empty() {
        trimmed.to_string()
    } else {
        base.to_string()
    }
}

/// Communicates collector permission state to the UI without crashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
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
#[derive(Debug, Clone, Serialize)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_macos_app_bundles_and_helpers() {
        let p1 = ProcessTraffic {
            pid: 1,
            name: "Google Chrome Helper (Renderer)".to_string(),
            is_system: false,
            rx_rate: 0.0,
            tx_rate: 0.0,
            total_rx: 0,
            total_tx: 0,
            exe_path: Some(
                "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper"
                    .to_string(),
            ),
            cmd: None,
        };
        assert_eq!(p1.app_group_name(), "Google Chrome");

        let p2 = ProcessTraffic {
            pid: 2,
            name: "Code Helper (Plugin)".to_string(),
            is_system: false,
            rx_rate: 0.0,
            tx_rate: 0.0,
            total_rx: 0,
            total_tx: 0,
            exe_path: None,
            cmd: None,
        };
        assert_eq!(p2.app_group_name(), "Code");

        let p3 = ProcessTraffic {
            pid: 3,
            name: "chrome.exe".to_string(),
            is_system: false,
            rx_rate: 0.0,
            tx_rate: 0.0,
            total_rx: 0,
            total_tx: 0,
            exe_path: None,
            cmd: None,
        };
        assert_eq!(p3.app_group_name(), "chrome");
    }
}
