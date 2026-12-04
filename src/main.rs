mod app;
mod cli;
mod collector;
mod format;
mod model;
mod output;
mod ui;

use std::io;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::app::{App, InputMode};
use crate::cli::Cli;
use crate::collector::{CollectorHandle, create_collector};
use crate::model::SortColumn;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if cli.is_non_interactive() {
        return output::run_once(&cli);
    }

    // Ensure terminal state is restored even if a panic occurs.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = restore_terminal();
        original_hook(panic_info);
    }));

    let mut terminal = init_terminal()?;
    let collector = create_collector(cli.demo);
    let mut handle = CollectorHandle::spawn(collector, cli.interval);
    let mut app = App::from_cli(&cli);

    let run_result = run_event_loop(&mut terminal, &mut app, &handle);

    handle.shutdown();
    restore_terminal()?;

    run_result
}

fn init_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(terminal)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
    Ok(())
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    collector: &CollectorHandle,
) -> Result<()> {
    loop {
        // Drain any new snapshots from the collector, keeping the most recent.
        while let Ok(snapshot) = collector.rx.try_recv() {
            app.on_snapshot(snapshot);
        }

        if let Some(new_interval) = app.pending_interval_update.take() {
            collector.set_interval(new_interval);
        }

        terminal.draw(|frame| ui::render(frame, app))?;

        if app.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    handle_key_event(app, key);
                }
                Event::Mouse(mouse) => {
                    handle_mouse_event(app, mouse);
                }
                _ => {}
            }
        }
    }

    Ok(())
}

fn handle_mouse_event(app: &mut App, mouse: MouseEvent) {
    if app.show_help || app.input_mode == InputMode::Filtering {
        return;
    }

    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            app.select_at_mouse_row(mouse.row);
        }
        MouseEventKind::ScrollDown => app.select_next(),
        MouseEventKind::ScrollUp => app.select_prev(),
        _ => {}
    }
}

fn handle_key_event(app: &mut App, key: KeyEvent) {
    // Ctrl+C always quits immediately.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    if app.show_help {
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('h') | KeyCode::Char('q') => {
                app.show_help = false;
            }
            _ => {}
        }
        return;
    }

    match app.input_mode {
        InputMode::Filtering => match key.code {
            KeyCode::Enter => app.exit_filter_mode(),
            KeyCode::Esc => {
                app.clear_filter();
                app.exit_filter_mode();
            }
            KeyCode::Backspace => app.pop_filter_char(),
            KeyCode::Char(c) => app.push_filter_char(c),
            _ => {}
        },
        InputMode::Normal => match key.code {
            KeyCode::Char('q') => app.should_quit = true,
            KeyCode::Char('?') | KeyCode::Char('h') => app.toggle_help(),
            KeyCode::Char(' ') | KeyCode::Char('p') => app.toggle_pause(),
            KeyCode::Char('s') => app.toggle_system(),
            KeyCode::Char('a') | KeyCode::Tab => app.toggle_group_by_app(),
            KeyCode::Enter => app.toggle_expand_selected(),
            KeyCode::Char('d') => app.toggle_details(),
            KeyCode::Char('t') => app.cycle_theme(),
            KeyCode::Char('u') => app.toggle_unit_mode(),
            KeyCode::Char('/') => app.enter_filter_mode(),
            KeyCode::Esc => app.clear_filter(),
            KeyCode::Char('r') => app.toggle_sort_direction(),
            KeyCode::Char('1') => app.set_sort_column(SortColumn::RxRate),
            KeyCode::Char('2') => app.set_sort_column(SortColumn::TxRate),
            KeyCode::Char('3') => app.set_sort_column(SortColumn::Total),
            KeyCode::Char('4') => app.set_sort_column(SortColumn::Pid),
            KeyCode::Char('5') => app.set_sort_column(SortColumn::Name),
            KeyCode::Right | KeyCode::Char('l') => app.next_sort_column(),
            KeyCode::Left => app.prev_sort_column(),
            KeyCode::Down | KeyCode::Char('j') => app.select_next(),
            KeyCode::Up | KeyCode::Char('k') => app.select_prev(),
            KeyCode::Char('g') | KeyCode::Home => app.select_first(),
            KeyCode::Char('G') | KeyCode::End => app.select_last(),
            KeyCode::PageDown => app.page_down(10),
            KeyCode::PageUp => app.page_up(10),
            KeyCode::Char('+') | KeyCode::Char('=') => app.increase_interval(),
            KeyCode::Char('-') | KeyCode::Char('_') => app.decrease_interval(),
            _ => {}
        },
    }
}
