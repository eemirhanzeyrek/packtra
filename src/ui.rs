use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Sparkline, Table, Wrap};

use crate::app::{App, DisplayRow, InputMode};
use crate::format::{format_bytes, format_rate};
use crate::model::{PermissionNotice, SortColumn};

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let has_limited_banner = matches!(
        app.snapshot.permission_notice,
        PermissionNotice::LimitedAccess { .. }
    );
    let show_filter_bar = app.input_mode == InputMode::Filtering || !app.filter_query.is_empty();
    let show_details = app.show_details && area.height >= 18;

    let mut constraints = vec![Constraint::Length(4)];
    if has_limited_banner {
        constraints.push(Constraint::Length(3));
    }
    constraints.push(Constraint::Min(6));
    if show_details {
        constraints.push(Constraint::Length(7));
    }
    if show_filter_bar {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Length(1));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let mut idx = 0;
    render_header(frame, chunks[idx], app);
    idx += 1;

    if has_limited_banner {
        render_permission_banner(frame, chunks[idx], app);
        idx += 1;
    }

    render_table(frame, chunks[idx], app);
    idx += 1;

    if show_details {
        render_detail_panel(frame, chunks[idx], app);
        idx += 1;
    }

    if show_filter_bar {
        render_filter_bar(frame, chunks[idx], app);
        idx += 1;
    }

    render_footer(frame, chunks[idx], app);

    if app.show_help {
        render_help_popup(frame, area, app);
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let accent = app.theme.color();
    let rx_str = format_rate(app.snapshot.total_rx_rate, app.unit_mode);
    let tx_str = format_rate(app.snapshot.total_tx_rate, app.unit_mode);
    let sess_rx = format_bytes(app.snapshot.session_total_rx);
    let sess_tx = format_bytes(app.snapshot.session_total_tx);

    let mut line1 = vec![
        Span::styled(
            format!(" packtra v{} ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(Color::Black)
                .bg(accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled("↓ RX ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            rx_str,
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        Span::styled("↑ TX ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            tx_str,
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        Span::styled("Session ", Style::default().fg(Color::DarkGray)),
        Span::styled(format!("↓ {sess_rx}"), Style::default().fg(Color::Green)),
        Span::raw(" "),
        Span::styled(format!("↑ {sess_tx}"), Style::default().fg(Color::Yellow)),
    ];

    if app.demo_mode {
        line1.push(Span::raw("  "));
        line1.push(Span::styled(
            " DEMO ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Magenta)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if app.paused {
        line1.push(Span::raw("  "));
        line1.push(Span::styled(
            " PAUSED ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let visible_count = app.visible_processes().len();
    let hidden_sys = app.hidden_system_count();
    let view_label = if app.show_system {
        format!("All ({visible_count})")
    } else {
        format!("User Apps ({visible_count}, {hidden_sys} sys hidden)")
    };

    let mode_label = if app.group_by_app { "Grouped" } else { "Flat" };

    let perm_span = match &app.snapshot.permission_notice {
        PermissionNotice::Full => Span::styled("OK", Style::default().fg(accent)),
        PermissionNotice::PartialMetadata { restricted_count } => Span::styled(
            format!("{restricted_count} restricted"),
            Style::default().fg(Color::Yellow),
        ),
        PermissionNotice::LimitedAccess { .. } => Span::styled(
            "Limited access",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ),
    };

    let line2 = vec![
        Span::styled(" View: ", Style::default().fg(Color::DarkGray)),
        Span::styled(view_label, Style::default().fg(Color::White)),
        Span::styled("  │  Mode: ", Style::default().fg(Color::DarkGray)),
        Span::styled(mode_label, Style::default().fg(accent)),
        Span::styled("  │  Sort: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!("{} {}", app.sort_column.label(), app.sort_direction.arrow()),
            Style::default().fg(accent),
        ),
        Span::styled("  │  Unit: ", Style::default().fg(Color::DarkGray)),
        Span::styled(app.unit_mode.label(), Style::default().fg(Color::White)),
        Span::styled("  │  Rate: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!("{}s", app.interval_secs),
            Style::default().fg(Color::White),
        ),
        Span::styled("  │  ", Style::default().fg(Color::DarkGray)),
        perm_span,
    ];

    let header = Paragraph::new(vec![Line::from(line1), Line::from(line2)]).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray)),
    );

    frame.render_widget(header, area);
}

fn render_permission_banner(frame: &mut Frame, area: Rect, app: &App) {
    if let PermissionNotice::LimitedAccess { message } = &app.snapshot.permission_notice {
        let banner = Paragraph::new(Line::from(vec![
            Span::styled(
                " Notice: ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(message.as_str(), Style::default().fg(Color::White)),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Yellow)),
        );
        frame.render_widget(banner, area);
    }
}

fn render_table(frame: &mut Frame, area: Rect, app: &mut App) {
    let accent = app.theme.color();
    // Record inner body area (excluding top border + header row and bottom border) for mouse hits.
    app.table_body_area = Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(2),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(3),
    };

    let header_cells = [
        column_header(app, SortColumn::Pid, "PID", Alignment::Right),
        column_header(app, SortColumn::Name, "PROCESS", Alignment::Left),
        Cell::from("TYPE").style(
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        ),
        column_header(app, SortColumn::RxRate, "RX/s", Alignment::Right),
        column_header(app, SortColumn::TxRate, "TX/s", Alignment::Right),
        Cell::from(Line::from("TOTAL RX").alignment(Alignment::Right)).style(
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        ),
        Cell::from(Line::from("TOTAL TX").alignment(Alignment::Right)).style(
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        ),
        column_header(app, SortColumn::Total, "TOTAL", Alignment::Right),
    ];

    let header = Row::new(header_cells)
        .height(1)
        .style(Style::default().bg(Color::Rgb(28, 32, 40)));

    let display_rows = app.display_rows();

    if display_rows.is_empty() {
        let empty_msg = if !app.has_received_snapshot {
            "Collecting initial network traffic sample..."
        } else if !app.filter_query.is_empty() {
            "No processes match the current filter."
        } else if !app.show_system {
            "No user-app network traffic detected. Press 's' to show system processes."
        } else {
            "No active network processes detected."
        };

        let paragraph = Paragraph::new(empty_msg)
            .alignment(Alignment::Center)
            .style(Style::default().fg(Color::DarkGray))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .title(" Processes "),
            );
        frame.render_widget(paragraph, area);
        return;
    }

    let unit_mode = app.unit_mode;
    let rows: Vec<Row> = display_rows
        .iter()
        .map(|row| match row {
            DisplayRow::Process(p) => build_process_row(
                p.pid.to_string(),
                p.name.clone(),
                p.is_system,
                p.rx_rate,
                p.tx_rate,
                p.total_rx,
                p.total_tx,
                unit_mode,
                accent,
                false,
            ),
            DisplayRow::GroupHeader {
                name,
                pids,
                is_system,
                rx_rate,
                tx_rate,
                total_rx,
                total_tx,
                expanded,
                ..
            } => {
                let arrow = if *expanded { "▾" } else { "▸" };
                let label = format!("{arrow} {name} ({} PIDs)", pids.len());
                build_process_row(
                    format!("×{}", pids.len()),
                    label,
                    *is_system,
                    *rx_rate,
                    *tx_rate,
                    *total_rx,
                    *total_tx,
                    unit_mode,
                    accent,
                    true,
                )
            }
            DisplayRow::GroupChild(p) => build_process_row(
                p.pid.to_string(),
                format!("  └─ {}", p.name),
                p.is_system,
                p.rx_rate,
                p.tx_rate,
                p.total_rx,
                p.total_tx,
                unit_mode,
                accent,
                false,
            ),
        })
        .collect();

    let widths = [
        Constraint::Length(8),
        Constraint::Min(22),
        Constraint::Length(5),
        Constraint::Length(13),
        Constraint::Length(13),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
    ];

    let title = if app.group_by_app {
        " Processes (Grouped — Enter to expand) "
    } else {
        " Processes "
    };

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(title),
        )
        .row_highlight_style(
            Style::default()
                .bg(Color::Rgb(42, 48, 60))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(table, area, &mut app.table_state);
}

#[allow(clippy::too_many_arguments)]
fn build_process_row(
    pid_col: String,
    name_col: String,
    is_system: bool,
    rx_rate: f64,
    tx_rate: f64,
    total_rx: u64,
    total_tx: u64,
    unit_mode: crate::model::UnitMode,
    accent: Color,
    is_group_header: bool,
) -> Row<'static> {
    let rx_style = if rx_rate > 0.0 {
        Style::default().fg(Color::Green)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let tx_style = if tx_rate > 0.0 {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let name_style = if is_group_header {
        Style::default().fg(accent).add_modifier(Modifier::BOLD)
    } else if is_system {
        Style::default().fg(Color::Gray)
    } else {
        Style::default().fg(Color::White)
    };

    let type_cell = if is_system {
        Cell::from("sys").style(Style::default().fg(Color::DarkGray))
    } else {
        Cell::from("app").style(Style::default().fg(accent))
    };

    let total_bytes = total_rx.saturating_add(total_tx);
    let total_style = if total_bytes > 0 {
        Style::default().fg(Color::White)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    Row::new(vec![
        Cell::from(Line::from(pid_col).alignment(Alignment::Right))
            .style(Style::default().fg(Color::DarkGray)),
        Cell::from(name_col).style(name_style),
        type_cell,
        Cell::from(Line::from(format_rate(rx_rate, unit_mode)).alignment(Alignment::Right))
            .style(rx_style),
        Cell::from(Line::from(format_rate(tx_rate, unit_mode)).alignment(Alignment::Right))
            .style(tx_style),
        Cell::from(Line::from(format_bytes(total_rx)).alignment(Alignment::Right))
            .style(Style::default().fg(Color::DarkGray)),
        Cell::from(Line::from(format_bytes(total_tx)).alignment(Alignment::Right))
            .style(Style::default().fg(Color::DarkGray)),
        Cell::from(Line::from(format_bytes(total_bytes)).alignment(Alignment::Right))
            .style(total_style),
    ])
}

fn render_detail_panel(frame: &mut Frame, area: Rect, app: &App) {
    let accent = app.theme.color();
    let selected = app.selected_row();

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(" Details & Traffic History ");
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(56), Constraint::Percentage(44)])
        .split(inner);

    let info_lines = match &selected {
        Some(DisplayRow::Process(p)) | Some(DisplayRow::GroupChild(p)) => {
            let exe = p
                .exe_path
                .as_deref()
                .unwrap_or("(restricted / unavailable)");
            let cmd = p.cmd.as_deref().unwrap_or("(unavailable)");
            let kind = if p.is_system { "System" } else { "User App" };
            vec![
                Line::from(vec![
                    Span::styled("Process: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        p.name.as_str(),
                        Style::default().fg(accent).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  (PID {}, {kind})", p.pid),
                        Style::default().fg(Color::Gray),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Binary:  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(exe, Style::default().fg(Color::White)),
                ]),
                Line::from(vec![
                    Span::styled("Command: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(cmd, Style::default().fg(Color::Gray)),
                ]),
                Line::from(vec![
                    Span::styled("Traffic: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        format!("↓ {}", format_rate(p.rx_rate, app.unit_mode)),
                        Style::default().fg(Color::Green),
                    ),
                    Span::raw("  "),
                    Span::styled(
                        format!("↑ {}", format_rate(p.tx_rate, app.unit_mode)),
                        Style::default().fg(Color::Yellow),
                    ),
                    Span::styled(
                        format!("   │  Session {}", format_bytes(p.total_bytes())),
                        Style::default().fg(Color::Gray),
                    ),
                ]),
            ]
        }
        Some(DisplayRow::GroupHeader {
            name,
            pids,
            is_system,
            rx_rate,
            tx_rate,
            total_rx,
            total_tx,
            exe_path,
            cmd,
            ..
        }) => {
            let kind = if *is_system {
                "System Group"
            } else {
                "App Group"
            };
            let pid_preview: String = pids
                .iter()
                .take(6)
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let pid_suffix = if pids.len() > 6 { ", ..." } else { "" };
            let exe = exe_path.as_deref().unwrap_or("(multiple / unavailable)");
            let cmd_str = cmd
                .as_deref()
                .unwrap_or("(press Enter to inspect child PIDs)");
            vec![
                Line::from(vec![
                    Span::styled("Group:   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        name.as_str(),
                        Style::default().fg(accent).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  ({} PIDs, {kind})", pids.len()),
                        Style::default().fg(Color::Gray),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("PIDs:    ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        format!("{pid_preview}{pid_suffix}"),
                        Style::default().fg(Color::White),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Binary:  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(exe, Style::default().fg(Color::Gray)),
                ]),
                Line::from(vec![
                    Span::styled("Traffic: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        format!("↓ {}", format_rate(*rx_rate, app.unit_mode)),
                        Style::default().fg(Color::Green),
                    ),
                    Span::raw("  "),
                    Span::styled(
                        format!("↑ {}", format_rate(*tx_rate, app.unit_mode)),
                        Style::default().fg(Color::Yellow),
                    ),
                    Span::styled(
                        format!(
                            "   │  Session {}  ({})",
                            format_bytes(total_rx.saturating_add(*total_tx)),
                            cmd_str
                        ),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]),
            ]
        }
        None => vec![Line::from(Span::styled(
            "Select a process to inspect its path, command, and traffic sparkline.",
            Style::default().fg(Color::DarkGray),
        ))],
    };

    let info_widget = Paragraph::new(info_lines).wrap(Wrap { trim: true });
    frame.render_widget(info_widget, cols[0]);

    // Sparklines (RX on top, TX on bottom)
    let (rx_hist, tx_hist) = app.history_for_row(selected.as_ref());
    let spark_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(cols[1]);

    let rx_peak = rx_hist.iter().copied().max().unwrap_or(0) as f64;
    let tx_peak = tx_hist.iter().copied().max().unwrap_or(0) as f64;

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ↓ RX Trend ", Style::default().fg(Color::Green)),
            Span::styled(
                format!("(peak {})", format_rate(rx_peak, app.unit_mode)),
                Style::default().fg(Color::DarkGray),
            ),
        ])),
        spark_chunks[0],
    );
    frame.render_widget(
        Sparkline::default()
            .data(&rx_hist)
            .style(Style::default().fg(Color::Green)),
        spark_chunks[1],
    );

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ↑ TX Trend ", Style::default().fg(Color::Yellow)),
            Span::styled(
                format!("(peak {})", format_rate(tx_peak, app.unit_mode)),
                Style::default().fg(Color::DarkGray),
            ),
        ])),
        spark_chunks[2],
    );
    frame.render_widget(
        Sparkline::default()
            .data(&tx_hist)
            .style(Style::default().fg(Color::Yellow)),
        spark_chunks[3],
    );
}

fn column_header(app: &App, col: SortColumn, label: &str, align: Alignment) -> Cell<'static> {
    let is_active = app.sort_column == col;
    let text = if is_active {
        format!("{label} {}", app.sort_direction.arrow())
    } else {
        label.to_string()
    };

    let style = if is_active {
        Style::default()
            .fg(app.theme.color())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::BOLD)
    };

    Cell::from(Line::from(text).alignment(align)).style(style)
}

fn render_filter_bar(frame: &mut Frame, area: Rect, app: &App) {
    let accent = app.theme.color();
    let line = if app.input_mode == InputMode::Filtering {
        Line::from(vec![
            Span::styled(
                " Filter: ",
                Style::default().fg(accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.filter_query, Style::default().fg(Color::White)),
            Span::styled("█", Style::default().fg(accent)),
            Span::styled(
                "   (Enter to apply, Esc to clear)",
                Style::default().fg(Color::DarkGray),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" Filter: ", Style::default().fg(accent)),
            Span::styled(
                format!("\"{}\"", app.filter_query),
                Style::default().fg(Color::White),
            ),
            Span::styled(
                "   (/ to edit, Esc to clear)",
                Style::default().fg(Color::DarkGray),
            ),
        ])
    };

    frame.render_widget(Paragraph::new(line), area);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App) {
    let spans = if app.input_mode == InputMode::Filtering {
        vec![
            key_span("Enter"),
            desc_span("Apply  "),
            key_span("Esc"),
            desc_span("Clear & Exit  "),
            key_span("Backspace"),
            desc_span("Delete"),
        ]
    } else {
        vec![
            key_span("q"),
            desc_span("Quit "),
            key_span("Space"),
            desc_span("Pause "),
            key_span("a"),
            desc_span("Group "),
            key_span("d"),
            desc_span("Details "),
            key_span("s"),
            desc_span("Sys "),
            key_span("u"),
            desc_span("Unit "),
            key_span("/"),
            desc_span("Filter "),
            key_span("1-5"),
            desc_span("Sort "),
            key_span("t"),
            desc_span("Theme "),
            key_span("?"),
            desc_span("Help"),
        ]
    };

    let footer =
        Paragraph::new(Line::from(spans)).style(Style::default().bg(Color::Rgb(22, 25, 32)));
    frame.render_widget(footer, area);
}

fn key_span(k: &'static str) -> Span<'static> {
    Span::styled(
        format!(" {k} "),
        Style::default()
            .fg(Color::Black)
            .bg(Color::Gray)
            .add_modifier(Modifier::BOLD),
    )
}

fn desc_span(d: &'static str) -> Span<'static> {
    Span::styled(format!(" {d}"), Style::default().fg(Color::Gray))
}

fn render_help_popup(frame: &mut Frame, area: Rect, app: &App) {
    let accent = app.theme.color();
    let popup_area = centered_rect(66, 22, area);
    frame.render_widget(Clear, popup_area);

    let lines = vec![
        Line::from(Span::styled(
            format!("Keyboard & Mouse Controls  (Theme: {})", app.theme.label()),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        help_row("↑ / ↓  or  j / k", "Move selection up / down"),
        help_row("Mouse", "Click row to select / scroll wheel to move"),
        help_row("g / G", "Jump to top / bottom"),
        help_row("PgUp / PgDn", "Scroll by page"),
        help_row("a  or  Tab", "Toggle application / multi-process grouping"),
        help_row("Enter", "Expand / collapse selected app group"),
        help_row("d", "Toggle process detail & sparkline panel"),
        help_row("1..5  or  ← / →", "Sort by RX, TX, Total, PID, Name"),
        help_row("r", "Reverse sort direction"),
        help_row("/", "Filter by process name, app group, or PID"),
        help_row("Esc", "Clear filter or close help"),
        help_row("s", "Toggle system/background processes"),
        help_row("u", "Toggle Bytes/s and bits/s units"),
        help_row("t", "Cycle accent theme (Cyan/Emerald/Amber/Rose/Mono)"),
        help_row("Space  or  p", "Pause / resume live updates"),
        help_row("+ / -", "Increase / decrease sampling interval"),
        help_row("?  or  h", "Toggle this help panel"),
        help_row("q  or  Ctrl+C", "Quit packtra"),
    ];

    let popup = Paragraph::new(lines).block(
        Block::default()
            .title(" packtra Help ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(accent))
            .style(Style::default().bg(Color::Rgb(20, 24, 30))),
    );

    frame.render_widget(popup, popup_area);
}

fn help_row(key: &'static str, desc: &'static str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("  {key:<18}"),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(desc, Style::default().fg(Color::White)),
    ])
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}
