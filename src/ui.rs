use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table};

use crate::app::{App, InputMode};
use crate::format::{format_bytes, format_rate};
use crate::model::{PermissionNotice, SortColumn};

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let has_limited_banner = matches!(
        app.snapshot.permission_notice,
        PermissionNotice::LimitedAccess { .. }
    );
    let show_filter_bar =
        app.input_mode == InputMode::Filtering || !app.filter_query.is_empty();

    let mut constraints = vec![Constraint::Length(4)];
    if has_limited_banner {
        constraints.push(Constraint::Length(3));
    }
    constraints.push(Constraint::Min(6));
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

    if show_filter_bar {
        render_filter_bar(frame, chunks[idx], app);
        idx += 1;
    }

    render_footer(frame, chunks[idx], app);

    if app.show_help {
        render_help_popup(frame, area);
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let rx_str = format_rate(app.snapshot.total_rx_rate, app.unit_mode);
    let tx_str = format_rate(app.snapshot.total_tx_rate, app.unit_mode);
    let sess_rx = format_bytes(app.snapshot.session_total_rx);
    let sess_tx = format_bytes(app.snapshot.session_total_tx);

    let mut line1 = vec![
        Span::styled(
            format!(" packtra v{} ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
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

    let perm_span = match &app.snapshot.permission_notice {
        PermissionNotice::Full => Span::styled("Rootless", Style::default().fg(Color::Cyan)),
        PermissionNotice::PartialMetadata { restricted_count } => Span::styled(
            format!("Rootless ({restricted_count} restricted)"),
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
        Span::styled("  │  Sort: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!(
                "{} {}",
                app.sort_column.label(),
                app.sort_direction.arrow()
            ),
            Style::default().fg(Color::Cyan),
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

    let visible = app.visible_processes();

    if visible.is_empty() {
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
    let rows: Vec<Row> = visible
        .iter()
        .map(|p| {
            let rx_style = if p.rx_rate > 0.0 {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            let tx_style = if p.tx_rate > 0.0 {
                Style::default().fg(Color::Yellow)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            let name_style = if p.is_system {
                Style::default().fg(Color::Gray)
            } else {
                Style::default().fg(Color::White)
            };

            let type_cell = if p.is_system {
                Cell::from("sys").style(Style::default().fg(Color::DarkGray))
            } else {
                Cell::from("app").style(Style::default().fg(Color::Cyan))
            };

            let total_style = if p.total_bytes() > 0 {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            Row::new(vec![
                Cell::from(Line::from(p.pid.to_string()).alignment(Alignment::Right))
                    .style(Style::default().fg(Color::DarkGray)),
                Cell::from(p.name.clone()).style(name_style),
                type_cell,
                Cell::from(
                    Line::from(format_rate(p.rx_rate, unit_mode)).alignment(Alignment::Right),
                )
                .style(rx_style),
                Cell::from(
                    Line::from(format_rate(p.tx_rate, unit_mode)).alignment(Alignment::Right),
                )
                .style(tx_style),
                Cell::from(Line::from(format_bytes(p.total_rx)).alignment(Alignment::Right))
                    .style(Style::default().fg(Color::DarkGray)),
                Cell::from(Line::from(format_bytes(p.total_tx)).alignment(Alignment::Right))
                    .style(Style::default().fg(Color::DarkGray)),
                Cell::from(Line::from(format_bytes(p.total_bytes())).alignment(Alignment::Right))
                    .style(total_style),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(8),
        Constraint::Min(20),
        Constraint::Length(5),
        Constraint::Length(13),
        Constraint::Length(13),
        Constraint::Length(11),
        Constraint::Length(11),
        Constraint::Length(11),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(" Processes "),
        )
        .row_highlight_style(
            Style::default()
                .bg(Color::Rgb(42, 48, 60))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(table, area, &mut app.table_state);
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
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::BOLD)
    };

    Cell::from(Line::from(text).alignment(align)).style(style)
}

fn render_filter_bar(frame: &mut Frame, area: Rect, app: &App) {
    let line = if app.input_mode == InputMode::Filtering {
        Line::from(vec![
            Span::styled(
                " Filter: ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.filter_query, Style::default().fg(Color::White)),
            Span::styled("█", Style::default().fg(Color::Cyan)),
            Span::styled(
                "   (Enter to apply, Esc to clear)",
                Style::default().fg(Color::DarkGray),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" Filter: ", Style::default().fg(Color::Cyan)),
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
            desc_span("Quit  "),
            key_span("Space"),
            desc_span("Pause  "),
            key_span("s"),
            desc_span("System  "),
            key_span("u"),
            desc_span("Units  "),
            key_span("/"),
            desc_span("Filter  "),
            key_span("1-5/←→"),
            desc_span("Sort  "),
            key_span("r"),
            desc_span("Rev  "),
            key_span("+/-"),
            desc_span("Rate  "),
            key_span("?"),
            desc_span("Help"),
        ]
    };

    let footer = Paragraph::new(Line::from(spans))
        .style(Style::default().bg(Color::Rgb(22, 25, 32)));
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

fn render_help_popup(frame: &mut Frame, area: Rect) {
    let popup_area = centered_rect(64, 18, area);
    frame.render_widget(Clear, popup_area);

    let lines = vec![
        Line::from(Span::styled(
            "Keyboard Shortcuts",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        help_row("↑ / ↓  or  j / k", "Move selection up / down"),
        help_row("g / G", "Jump to top / bottom"),
        help_row("PgUp / PgDn", "Scroll by page"),
        help_row("1..5  or  ← / →", "Sort by RX, TX, Total, PID, Name"),
        help_row("r", "Reverse sort direction"),
        help_row("/", "Filter by process name or PID"),
        help_row("Esc", "Clear filter or close help"),
        help_row("s", "Toggle system/background processes"),
        help_row("u", "Toggle Bytes/s and bits/s units"),
        help_row("Space  or  p", "Pause / resume live updates"),
        help_row("+ / -", "Increase / decrease sampling interval"),
        help_row("?  or  h", "Toggle this help panel"),
        help_row("q  or  Ctrl+C", "Quit packtra"),
        Line::from(""),
        Line::from(Span::styled(
            "Press ? or Esc to close",
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let popup = Paragraph::new(lines).block(
        Block::default()
            .title(" packtra Help ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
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
