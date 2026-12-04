use crate::model::UnitMode;

const KILO: f64 = 1_000.0;
const MEGA: f64 = 1_000_000.0;
const GIGA: f64 = 1_000_000_000.0;

const KIBI: f64 = 1_024.0;
const MEBI: f64 = 1_024.0 * 1_024.0;
const GIBI: f64 = 1_024.0 * 1_024.0 * 1_024.0;
const TEBI: f64 = 1_024.0 * 1_024.0 * 1_024.0 * 1_024.0;

/// Formats a throughput rate (given in bytes/sec) according to the active unit mode.
pub fn format_rate(bytes_per_sec: f64, mode: UnitMode) -> String {
    let val = bytes_per_sec.max(0.0);
    match mode {
        UnitMode::Bytes => {
            if val >= GIBI {
                format!("{:.2} GB/s", val / GIBI)
            } else if val >= MEBI {
                format!("{:.2} MB/s", val / MEBI)
            } else if val >= KIBI {
                format!("{:.1} KB/s", val / KIBI)
            } else {
                format!("{:.0} B/s", val)
            }
        }
        UnitMode::Bits => {
            let bits = val * 8.0;
            if bits >= GIGA {
                format!("{:.2} Gb/s", bits / GIGA)
            } else if bits >= MEGA {
                format!("{:.2} Mb/s", bits / MEGA)
            } else if bits >= KILO {
                format!("{:.1} Kb/s", bits / KILO)
            } else {
                format!("{:.0} b/s", bits)
            }
        }
    }
}

/// Formats a cumulative byte count into a human-readable size string.
pub fn format_bytes(bytes: u64) -> String {
    let val = bytes as f64;
    if val >= TEBI {
        format!("{:.2} TB", val / TEBI)
    } else if val >= GIBI {
        format!("{:.2} GB", val / GIBI)
    } else if val >= MEBI {
        format!("{:.2} MB", val / MEBI)
    } else if val >= KIBI {
        format!("{:.1} KB", val / KIBI)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_rates() {
        assert_eq!(format_rate(0.0, UnitMode::Bytes), "0 B/s");
        assert_eq!(format_rate(512.0, UnitMode::Bytes), "512 B/s");
        assert_eq!(format_rate(1_536.0, UnitMode::Bytes), "1.5 KB/s");
        assert_eq!(format_rate(2.5 * MEBI, UnitMode::Bytes), "2.50 MB/s");
        assert_eq!(format_rate(1.25 * GIBI, UnitMode::Bytes), "1.25 GB/s");
    }

    #[test]
    fn formats_bit_rates() {
        assert_eq!(format_rate(0.0, UnitMode::Bits), "0 b/s");
        assert_eq!(format_rate(100.0, UnitMode::Bits), "800 b/s");
        assert_eq!(format_rate(125_000.0, UnitMode::Bits), "1.00 Mb/s");
        assert_eq!(format_rate(125_000_000.0, UnitMode::Bits), "1.00 Gb/s");
    }

    #[test]
    fn formats_cumulative_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024 * 5), "5.00 MB");
    }
}
