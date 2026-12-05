use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};

use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::TableState;

use crate::cli::Cli;
use crate::model::{
    PermissionNotice, ProcessTraffic, SortColumn, SortDirection, TrafficSnapshot, UnitMode,
};

pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filtering,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentTheme {
    Cyan,
    Emerald,
    Amber,
    Rose,
    Mono,
}

impl AccentTheme {
    pub fn next(self) -> Self {
        match self {
            AccentTheme::Cyan => AccentTheme::Emerald,
            AccentTheme::Emerald => AccentTheme::Amber,
            AccentTheme::Amber => AccentTheme::Rose,
            AccentTheme::Rose => AccentTheme::Mono,
            AccentTheme::Mono => AccentTheme::Cyan,
        }
    }

    pub fn color(self) -> Color {
        match self {
            AccentTheme::Cyan => Color::Cyan,
            AccentTheme::Emerald => Color::LightGreen,
            AccentTheme::Amber => Color::Yellow,
            AccentTheme::Rose => Color::LightRed,
            AccentTheme::Mono => Color::White,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AccentTheme::Cyan => "Cyan",
            AccentTheme::Emerald => "Emerald",
            AccentTheme::Amber => "Amber",
            AccentTheme::Rose => "Rose",
            AccentTheme::Mono => "Mono",
        }
    }
}

/// A row rendered in the process table (flat process, aggregated app group, or expanded child PID).
#[derive(Debug, Clone)]
pub enum DisplayRow {
    Process(ProcessTraffic),
    GroupHeader {
        name: String,
        pids: Vec<u32>,
        is_system: bool,
        rx_rate: f64,
        tx_rate: f64,
        total_rx: u64,
        total_tx: u64,
        expanded: bool,
        exe_path: Option<String>,
        cmd: Option<String>,
    },
    GroupChild(ProcessTraffic),
}

pub struct App {
    pub snapshot: TrafficSnapshot,
    pub show_system: bool,
    pub group_by_app: bool,
    pub expanded_groups: HashSet<String>,
    pub show_details: bool,
    pub theme: AccentTheme,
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
    /// Rolling traffic history (bytes/sec) for sparklines.
    pub global_rx_history: VecDeque<u64>,
    pub global_tx_history: VecDeque<u64>,
    pub pid_history: HashMap<u32, (VecDeque<u64>, VecDeque<u64>)>,
    pub group_history: HashMap<String, (VecDeque<u64>, VecDeque<u64>)>,
    /// Last rendered table body area for mouse click-to-select.
    pub table_body_area: Rect,
}

impl App {
    pub fn from_cli(cli: &Cli) -> Self {
        let sort_column: SortColumn = cli.sort.into();
        let sort_direction = sort_column.default_direction();

        Self {
            snapshot: TrafficSnapshot::empty(PermissionNotice::Full),
            show_system: !cli.hide_system,
            group_by_app: cli.group,
            expanded_groups: HashSet::new(),
            show_details: true,
            theme: AccentTheme::Cyan,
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
            global_rx_history: VecDeque::with_capacity(HISTORY_LEN),
            global_tx_history: VecDeque::with_capacity(HISTORY_LEN),
            pid_history: HashMap::new(),
            group_history: HashMap::new(),
            table_body_area: Rect::default(),
        }
    }

    pub fn on_snapshot(&mut self, snapshot: TrafficSnapshot) {
        self.has_received_snapshot = true;
        if self.paused {
            return;
        }

        push_sample(
            &mut self.global_rx_history,
            snapshot.total_rx_rate.round() as u64,
        );
        push_sample(
            &mut self.global_tx_history,
            snapshot.total_tx_rate.round() as u64,
        );

        let mut group_rates: HashMap<String, (f64, f64)> = HashMap::new();
        let mut active_pids = HashSet::with_capacity(snapshot.processes.len());

        for p in &snapshot.processes {
            active_pids.insert(p.pid);
            let entry = self.pid_history.entry(p.pid).or_insert_with(|| {
                (
                    VecDeque::with_capacity(HISTORY_LEN),
                    VecDeque::with_capacity(HISTORY_LEN),
                )
            });
            push_sample(&mut entry.0, p.rx_rate.round() as u64);
            push_sample(&mut entry.1, p.tx_rate.round() as u64);

            let g = group_rates.entry(p.app_group_name()).or_insert((0.0, 0.0));
            g.0 += p.rx_rate;
            g.1 += p.tx_rate;
        }

        for (group_name, (rx, tx)) in &group_rates {
            let entry = self
                .group_history
                .entry(group_name.clone())
                .or_insert_with(|| {
                    (
                        VecDeque::with_capacity(HISTORY_LEN),
                        VecDeque::with_capacity(HISTORY_LEN),
                    )
                });
            push_sample(&mut entry.0, rx.round() as u64);
            push_sample(&mut entry.1, tx.round() as u64);
        }

        self.pid_history.retain(|pid, _| active_pids.contains(pid));
        self.group_history
            .retain(|g, _| group_rates.contains_key(g));

        self.snapshot = snapshot;
        self.clamp_selection();
    }

    /// Returns the filtered and sorted list of visible flat processes.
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
                    p.name.to_lowercase().contains(&query)
                        || p.app_group_name().to_lowercase().contains(&query)
                        || p.pid.to_string().contains(&query)
                }
            })
            .collect();

        sort_process_refs(&mut list, self.sort_column, self.sort_direction);
        list
    }

    /// Returns display rows (either flat processes or collapsible app groups with expanded children).
    pub fn display_rows(&self) -> Vec<DisplayRow> {
        let filtered = self.visible_processes();
        if !self.group_by_app {
            return filtered
                .into_iter()
                .cloned()
                .map(DisplayRow::Process)
                .collect();
        }

        let mut groups: HashMap<String, Vec<&ProcessTraffic>> = HashMap::new();
        for p in filtered {
            groups.entry(p.app_group_name()).or_default().push(p);
        }

        struct GroupBucket<'a> {
            name: String,
            children: Vec<&'a ProcessTraffic>,
            is_system: bool,
            rx_rate: f64,
            tx_rate: f64,
            total_rx: u64,
            total_tx: u64,
            min_pid: u32,
        }

        let mut buckets: Vec<GroupBucket<'_>> = groups
            .into_iter()
            .map(|(name, mut children)| {
                sort_process_refs(&mut children, self.sort_column, self.sort_direction);
                let is_system = children.iter().all(|c| c.is_system);
                let rx_rate = children.iter().map(|c| c.rx_rate).sum();
                let tx_rate = children.iter().map(|c| c.tx_rate).sum();
                let total_rx = children
                    .iter()
                    .fold(0u64, |acc, c| acc.saturating_add(c.total_rx));
                let total_tx = children
                    .iter()
                    .fold(0u64, |acc, c| acc.saturating_add(c.total_tx));
                let min_pid = children.iter().map(|c| c.pid).min().unwrap_or(0);
                GroupBucket {
                    name,
                    children,
                    is_system,
                    rx_rate,
                    tx_rate,
                    total_rx,
                    total_tx,
                    min_pid,
                }
            })
            .collect();

        buckets.sort_by(|a, b| {
            let ord = match self.sort_column {
                SortColumn::RxRate => a
                    .rx_rate
                    .partial_cmp(&b.rx_rate)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| (a.total_rx + a.total_tx).cmp(&(b.total_rx + b.total_tx))),
                SortColumn::TxRate => a
                    .tx_rate
                    .partial_cmp(&b.tx_rate)
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| (a.total_rx + a.total_tx).cmp(&(b.total_rx + b.total_tx))),
                SortColumn::Total => a
                    .total_rx
                    .saturating_add(a.total_tx)
                    .cmp(&b.total_rx.saturating_add(b.total_tx)),
                SortColumn::Pid => a.min_pid.cmp(&b.min_pid),
                SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };

            let directed = match self.sort_direction {
                SortDirection::Ascending => ord,
                SortDirection::Descending => ord.reverse(),
            };

            directed.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let mut rows = Vec::new();
        for bucket in buckets {
            if bucket.children.len() == 1 {
                rows.push(DisplayRow::Process(bucket.children[0].clone()));
            } else {
                let expanded = self.expanded_groups.contains(&bucket.name);
                let pids: Vec<u32> = bucket.children.iter().map(|c| c.pid).collect();
                let exe_path = bucket.children.iter().find_map(|c| c.exe_path.clone());
                let cmd = bucket.children.iter().find_map(|c| c.cmd.clone());

                rows.push(DisplayRow::GroupHeader {
                    name: bucket.name,
                    pids,
                    is_system: bucket.is_system,
                    rx_rate: bucket.rx_rate,
                    tx_rate: bucket.tx_rate,
                    total_rx: bucket.total_rx,
                    total_tx: bucket.total_tx,
                    expanded,
                    exe_path,
                    cmd,
                });

                if expanded {
                    for child in bucket.children {
                        rows.push(DisplayRow::GroupChild(child.clone()));
                    }
                }
            }
        }

        rows
    }

    pub fn selected_row(&self) -> Option<DisplayRow> {
        let rows = self.display_rows();
        let idx = self.table_state.selected()?;
        rows.get(idx).cloned()
    }

    pub fn history_for_row(&self, row: Option<&DisplayRow>) -> (Vec<u64>, Vec<u64>) {
        match row {
            Some(DisplayRow::Process(p)) | Some(DisplayRow::GroupChild(p)) => self
                .pid_history
                .get(&p.pid)
                .map(|(rx, tx)| (rx.iter().copied().collect(), tx.iter().copied().collect()))
                .unwrap_or_default(),
            Some(DisplayRow::GroupHeader { name, .. }) => self
                .group_history
                .get(name)
                .map(|(rx, tx)| (rx.iter().copied().collect(), tx.iter().copied().collect()))
                .unwrap_or_default(),
            None => (
                self.global_rx_history.iter().copied().collect(),
                self.global_tx_history.iter().copied().collect(),
            ),
        }
    }

    pub fn toggle_expand_selected(&mut self) {
        if !self.group_by_app {
            return;
        }
        if let Some(DisplayRow::GroupHeader { name, .. }) = self.selected_row() {
            if !self.expanded_groups.remove(&name) {
                self.expanded_groups.insert(name);
            }
            self.clamp_selection();
        }
    }

    pub fn toggle_group_by_app(&mut self) {
        self.group_by_app = !self.group_by_app;
        self.clamp_selection();
    }

    pub fn toggle_details(&mut self) {
        self.show_details = !self.show_details;
    }

    pub fn cycle_theme(&mut self) {
        self.theme = self.theme.next();
    }

    pub fn hidden_system_count(&self) -> usize {
        if self.show_system {
            0
        } else {
            self.snapshot
                .processes
                .iter()
                .filter(|p| p.is_system)
                .count()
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
        let len = self.display_rows().len();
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
        let len = self.display_rows().len();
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
        if self.display_rows().is_empty() {
            self.table_state.select(None);
        } else {
            self.table_state.select(Some(0));
        }
    }

    pub fn select_last(&mut self) {
        let len = self.display_rows().len();
        if len == 0 {
            self.table_state.select(None);
        } else {
            self.table_state.select(Some(len - 1));
        }
    }

    pub fn page_down(&mut self, step: usize) {
        let len = self.display_rows().len();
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
        let len = self.display_rows().len();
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

    pub fn select_at_mouse_row(&mut self, mouse_y: u16) {
        let area = self.table_body_area;
        if area.height == 0 || mouse_y < area.y || mouse_y >= area.y + area.height {
            return;
        }
        let visual_idx = (mouse_y - area.y) as usize;
        let offset = self.table_state.offset();
        let target = offset + visual_idx;
        let len = self.display_rows().len();
        if target < len {
            self.table_state.select(Some(target));
        }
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
        let len = self.display_rows().len();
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

fn push_sample(buf: &mut VecDeque<u64>, val: u64) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn sort_process_refs(list: &mut [&ProcessTraffic], col: SortColumn, dir: SortDirection) {
    list.sort_by(|a, b| {
        let ord = match col {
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
            SortColumn::Total => a.total_bytes().cmp(&b.total_bytes()).then_with(|| {
                a.total_rate()
                    .partial_cmp(&b.total_rate())
                    .unwrap_or(Ordering::Equal)
            }),
            SortColumn::Pid => a.pid.cmp(&b.pid),
            SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };

        let directed = match dir {
            SortDirection::Ascending => ord,
            SortDirection::Descending => ord.reverse(),
        };

        directed.then_with(|| a.pid.cmp(&b.pid))
    });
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
            group: false,
            sort: CliSort::Rx,
            filter: None,
            once: false,
            json: false,
            demo: true,
        }
    }

    fn sample_snapshot() -> TrafficSnapshot {
        TrafficSnapshot {
            processes: vec![
                ProcessTraffic {
                    pid: 100,
                    name: "Google Chrome Helper (Renderer)".to_string(),
                    is_system: false,
                    rx_rate: 500.0,
                    tx_rate: 100.0,
                    total_rx: 5_000,
                    total_tx: 1_000,
                    exe_path: Some(
                        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".to_string(),
                    ),
                    cmd: Some("chrome --type=renderer".to_string()),
                },
                ProcessTraffic {
                    pid: 101,
                    name: "Google Chrome Helper (GPU)".to_string(),
                    is_system: false,
                    rx_rate: 300.0,
                    tx_rate: 50.0,
                    total_rx: 3_000,
                    total_tx: 500,
                    exe_path: Some(
                        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".to_string(),
                    ),
                    cmd: Some("chrome --type=gpu".to_string()),
                },
                ProcessTraffic {
                    pid: 200,
                    name: "mDNSResponder".to_string(),
                    is_system: true,
                    rx_rate: 1_500.0,
                    tx_rate: 50.0,
                    total_rx: 15_000,
                    total_tx: 500,
                    exe_path: None,
                    cmd: None,
                },
                ProcessTraffic {
                    pid: 300,
                    name: "cargo".to_string(),
                    is_system: false,
                    rx_rate: 200.0,
                    tx_rate: 900.0,
                    total_rx: 2_000,
                    total_tx: 9_000,
                    exe_path: Some("/opt/homebrew/bin/cargo".to_string()),
                    cmd: Some("cargo build".to_string()),
                },
            ],
            total_rx_rate: 2_500.0,
            total_tx_rate: 1_100.0,
            session_total_rx: 25_000,
            session_total_tx: 11_000,
            permission_notice: PermissionNotice::PartialMetadata {
                restricted_count: 1,
            },
        }
    }

    #[test]
    fn filters_system_processes_and_query() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());

        assert_eq!(app.visible_processes().len(), 4);
        assert_eq!(app.visible_processes()[0].name, "mDNSResponder");

        app.toggle_system();
        assert_eq!(app.visible_processes().len(), 3);
        assert_eq!(app.hidden_system_count(), 1);

        app.filter_query = "300".to_string();
        assert_eq!(app.visible_processes().len(), 1);
        assert_eq!(app.visible_processes()[0].name, "cargo");
    }

    #[test]
    fn groups_multi_process_apps_and_expands() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());
        app.toggle_system(); // Hide mDNSResponder
        app.toggle_group_by_app();

        // Chrome (2 PIDs) + cargo (1 PID) => 2 rows collapsed
        let rows = app.display_rows();
        assert_eq!(rows.len(), 2);
        match &rows[0] {
            DisplayRow::GroupHeader {
                name,
                pids,
                rx_rate,
                expanded,
                ..
            } => {
                assert_eq!(name, "Google Chrome");
                assert_eq!(pids.len(), 2);
                assert!((rx_rate - 800.0).abs() < f64::EPSILON);
                assert!(!expanded);
            }
            _ => panic!("expected Google Chrome group header"),
        }

        // Expand selected group (row 0 = Google Chrome)
        app.table_state.select(Some(0));
        app.toggle_expand_selected();
        let expanded_rows = app.display_rows();
        assert_eq!(expanded_rows.len(), 4);
        assert!(matches!(expanded_rows[1], DisplayRow::GroupChild(_)));
        assert!(matches!(expanded_rows[2], DisplayRow::GroupChild(_)));
    }

    #[test]
    fn records_sparkline_history() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());
        app.on_snapshot(sample_snapshot());

        assert_eq!(app.global_rx_history.len(), 2);
        let (rx, tx) = app.history_for_row(app.selected_row().as_ref());
        assert_eq!(rx.len(), 2);
        assert_eq!(tx.len(), 2);
    }

    #[test]
    fn sorts_by_tx_and_reverses() {
        let mut app = App::from_cli(&sample_cli());
        app.on_snapshot(sample_snapshot());

        app.set_sort_column(SortColumn::TxRate);
        assert_eq!(app.visible_processes()[0].name, "cargo");

        app.set_sort_column(SortColumn::TxRate);
        assert_eq!(
            app.visible_processes()[0].name,
            "Google Chrome Helper (GPU)"
        );
    }
}
