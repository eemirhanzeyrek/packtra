use std::cmp::Ordering;

use ratatui::widgets::TableState;

use crate::cli::Cli;
use crate::model::{
    PermissionNotice, ProcessTraffic, SortColumn, SortDirection, TrafficSnapshot, UnitMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filtering,
}

pub struct App {
    pub snapshot: TrafficSnapshot,
    pub show_system: bool,
    pub sort_column: SortColumn,
    pub sort_direction: SortDirection,
    pub unit_mode: UnitMode,
    pub interval_secs: u64,
    pub paused: bool,
    pub show_help: bool,
    pub demo_mode: bool,
    pub input_mode: InputMode,
    pub filter_query: String,
    pub table_state: TableState,
    pub should_quit: bool,
    /// Tracks whether the interval changed and needs to be pushed to the collector.
    pub pending_interval_update: Option<u64>,
    pub has_received_snapshot: bool,
}

impl App {
    pub fn from_cli(cli: &Cli) -> Self {
        let sort_column: SortColumn = cli.sort.into();
        let sort_direction = sort_column.default_direction();

        Self {
            snapshot: TrafficSnapshot::empty(PermissionNotice::Full),
            show_system: !cli.hide_system,
            sort_column,
            sort_direction,
            unit_mode: cli.unit_mode(),
            interval_secs: cli.interval,
            paused: false,
            show_help: false,
            demo_mode: cli.demo,
            input_mode: InputMode::Normal,
            filter_query: cli.filter.clone().unwrap_or_default(),
            table_state: TableState::default(),
            should_quit: false,
            pending_interval_update: None,
            has_received_snapshot: false,
        }
    }

    pub fn on_snapshot(&mut self, snapshot: TrafficSnapshot) {
        self.has_received_snapshot = true;
        if self.paused {
            return;
        }
        self.snapshot = snapshot;
        self.clamp_selection();
    }

    /// Returns the filtered and sorted list of visible processes.
    pub fn visible_processes(&self) -> Vec<&ProcessTraffic> {
        let query = self.filter_query.trim().to_lowercase();

        let mut list: Vec<&ProcessTraffic> = self
            .snapshot
            .processes
            .iter()
            .filter(|p| self.show_system || !p.is_system)
            .filter(|p| {
                if query.is_empty() {
                    true
                } else {
                    p.name.to_lowercase().contains(&query) || p.pid.to_string().contains(&query)
                }
            })
            .collect();

        list.sort_by(|a, b| {
            let ord = match self.sort_column {
                SortColumn::RxRate => a
                    .rx_rate
                    .partial_cmp(&b.rx_rate)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| a.total_bytes().cmp(&b.total_bytes())),
                SortColumn::TxRate => a
                    .tx_rate
                    .partial_cmp(&b.tx_rate)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| a.total_bytes().cmp(&b.total_bytes())),
                SortColumn::Total => a
                    .total_bytes()
                    .cmp(&b.total_bytes())
                    .then_with(|| {
                        a.total_rate()
                            .partial_cmp(&b.total_rate())
                            .unwrap_or(Ordering::Equal)
                    }),
                SortColumn::Pid => a.pid.cmp(&b.pid),
                SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };

            let directed = match self.sort_direction {
                SortDirection::Ascending => ord,
                SortDirection::Descending => ord.reverse(),
            };

            // Stable tie-breaker by PID so rows don't jitter unnecessarily.
            directed.then_with(|| a.pid.cmp(&b.pid))
        });

        list
    }

    pub fn hidden_system_count(&self) -> usize {
        if self.show_system {
            0
        } else {
            self.snapshot.processes.iter().filter(|p| p.is_system).count()
        }
    }

    pub fn set_sort_column(&mut self, col: SortColumn) {
        if self.sort_column == col {
            self.sort_direction = self.sort_direction.toggle();
        } else {
            self.sort_column = col;
            self.sort_direction = col.default_direction();
        }
        self.clamp_selection();
    }

    pub fn next_sort_column(&mut self) {
        let next = self.sort_column.next();
        self.sort_column = next;
        self.sort_direction = next.default_direction();
    }

    pub fn prev_sort_column(&mut self) {
        let prev = self.sort_column.prev();
        self.sort_column = prev;
        self.sort_direction = prev.default_direction();
    }

    pub fn toggle_sort_direction(&mut self) {
        self.sort_direction = self.sort_direction.toggle();
    }

    pub fn toggle_system(&mut self) {
        self.show_system = !self.show_system;
        self.clamp_selection();
    }

    pub fn toggle_unit_mode(&mut self) {
        self.unit_mode = self.unit_mode.toggle();
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    pub fn increase_interval(&mut self) {
        let next = (self.interval_secs + 1).min(60);
        if next != self.interval_secs {
            self.interval_secs = next;
            self.pending_interval_update = Some(next);
        }
    }

    pub fn decrease_interval(&mut self) {
        let next = self.interval_secs.saturating_sub(1).max(1);
        if next != self.interval_secs {
            self.interval_secs = next;
            self.pending_interval_update = Some(next);
        }
    }

    pub fn select_next(&mut self) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let next = match self.table_state.selected() {
            Some(i) => (i + 1).min(len - 1),
            None => 0,
        };
        self.table_state.select(Some(next));
    }

    pub fn select_prev(&mut self) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let prev = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(prev));
    }

    pub fn select_first(&mut self) {
        if self.visible_processes().is_empty() {
            self.table_state.select(None);
        } else {
            self.table_state.select(Some(0));
        }
    }

    pub fn select_last(&mut self) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
        } else {
            self.table_state.select(Some(len - 1));
        }
    }

    pub fn page_down(&mut self, step: usize) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let next = match self.table_state.selected() {
            Some(i) => (i + step).min(len - 1),
            None => 0,
        };
        self.table_state.select(Some(next));
    }

    pub fn page_up(&mut self, step: usize) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let prev = match self.table_state.selected() {
            Some(i) => i.saturating_sub(step),
            None => 0,
        };
        self.table_state.select(Some(prev));
    }

    pub fn enter_filter_mode(&mut self) {
        self.input_mode = InputMode::Filtering;
    }

    pub fn exit_filter_mode(&mut self) {
        self.input_mode = InputMode::Normal;
    }

    pub fn clear_filter(&mut self) {
        self.filter_query.clear();
        self.clamp_selection();
    }

    pub fn push_filter_char(&mut self, c: char) {
        self.filter_query.push(c);
        self.clamp_selection();
    }

    pub fn pop_filter_char(&mut self) {
        self.filter_query.pop();
        self.clamp_selection();
    }

    fn clamp_selection(&mut self) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.table_state.select(None);
        } else if let Some(sel) = self.table_state.selected() {
            if sel >= len {
                self.table_state.select(Some(len - 1));
            }
        } else {
            self.table_state.select(Some(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::CliSort;

    fn sample_cli() -> Cli {
        Cli {
            interval: 1,
            bits: false,
            hide_system: false,
            sort: CliSort::Rx,
            filter: None,
            demo: true,
        }
    }

    fn sample_snapshot() -> TrafficSnapshot {
        TrafficSnapshot {
            processes: vec![
                ProcessTraffic {
                    pid: 100,
                    name: "Chrome".to_string(),
                    is_system: false,
                    rx_rate: 500.0,
                    tx_rate: 100.0,
                    total_rx: 5_000,
                    total_tx: 1_000,
                },
                ProcessTraffic {
                    pid: 200,
                    name: "mDNSResponder".to_string(),
                    is_system: true,
                    rx_rate: 1_500.0,
                    tx_rate: 50.0,
                    total_rx: 15_000,
                    total_tx: 500,
                },
                ProcessTraffic {
                    pid: 300,
                    name: "cargo".to_string(),
                    is_system: false,
                    rx_rate: 200.0,
                    tx_rate: 900.0,
                    total_rx: 2_000,
                    total_tx: 9_000,
                },
            ],
            total_rx_rate: 2_200.0,
            total_tx_rate: 1_050.0,
            session_total_rx: 22_000,
            session_total_tx: 10_500,
            permission_notice: PermissionNotice::PartialMetadata {
                restricted_count: 1,
            },
        }
    }

    #[test]
    fn filters_system_processes_and_query() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());

        assert_eq!(app.visible_processes().len(), 3);
        assert_eq!(app.visible_processes()[0].name, "mDNSResponder");

        app.toggle_system();
        assert_eq!(app.visible_processes().len(), 2);
        assert_eq!(app.hidden_system_count(), 1);
        assert_eq!(app.visible_processes()[0].name, "Chrome");

        app.filter_query = "300".to_string();
        assert_eq!(app.visible_processes().len(), 1);
        assert_eq!(app.visible_processes()[0].name, "cargo");
    }

    #[test]
    fn sorts_by_tx_and_reverses() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());

        app.set_sort_column(SortColumn::TxRate);
        assert_eq!(app.visible_processes()[0].name, "cargo");

        app.set_sort_column(SortColumn::TxRate);
        assert_eq!(app.visible_processes()[0].name, "mDNSResponder");
    }
}
