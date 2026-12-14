pub mod app;
pub mod ui;

use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use crate::model::VaultIndex;
use crate::ops::resolve_editor;
use crate::tui::app::{App, InputMode, ViewMode};
use crate::watcher::VaultWatcher;

/// Runs the interactive MarkDeck TUI for the given vault directory.
pub fn run(vault_dir: &Path) -> Result<()> {
    let index = VaultIndex::build(vault_dir)?;
    let watcher = VaultWatcher::start(&index.root);
    let mut app = App::new(index);

    install_panic_hook();
    let mut terminal = setup_terminal()?;

    let run_result = event_loop(&mut terminal, &mut app, watcher.as_ref());

    let restore_result = restore_terminal(&mut terminal);
    run_result?;
    restore_result?;
    Ok(())
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(())
}

fn install_panic_hook() {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
        original_hook(info);
    }));
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    watcher: Option<&VaultWatcher>,
) -> Result<()> {
    let mut last_fs_event: Option<Instant> = None;

    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if let Some(w) = watcher {
            if w.drain_changed() {
                last_fs_event = Some(Instant::now());
            }
        }
        if let Some(ts) = last_fs_event {
            if ts.elapsed() >= Duration::from_millis(200) {
                last_fs_event = None;
                app.reload_index(Some("Vault reloaded from disk"));
            }
        }

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                // Ignore key release/repeat on Windows to prevent duplicate actions.
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    return Ok(());
                }

                if let Some(note_path) = handle_key_event(app, key.code)? {
                    launch_external_editor(terminal, app, &note_path)?;
                }

                if app.should_quit {
                    return Ok(());
                }
            }
        }
    }
}

fn handle_key_event(app: &mut App, code: KeyCode) -> Result<Option<std::path::PathBuf>> {
    match app.input_mode {
        InputMode::Help => {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')) {
                app.input_mode = InputMode::Normal;
            }
            return Ok(None);
        }
        InputMode::Search => {
            match code {
                KeyCode::Esc => {
                    app.search_query.clear();
                    app.input_mode = InputMode::Normal;
                    app.clamp_selections();
                }
                KeyCode::Enter => {
                    app.input_mode = InputMode::Normal;
                    app.clamp_selections();
                }
                KeyCode::Backspace => {
                    app.search_query.pop();
                    app.clamp_selections();
                }
                KeyCode::Char(c) => {
                    app.search_query.push(c);
                    app.clamp_selections();
                }
                _ => {}
            }
            return Ok(None);
        }
        InputMode::NewNote => {
            match code {
                KeyCode::Esc => {
                    app.modal_input.clear();
                    app.input_mode = InputMode::Normal;
                }
                KeyCode::Enter => {
                    app.submit_new_note();
                }
                KeyCode::Backspace => {
                    app.modal_input.pop();
                }
                KeyCode::Char(c) => {
                    app.modal_input.push(c);
                }
                _ => {}
            }
            return Ok(None);
        }
        InputMode::AddTask => {
            match code {
                KeyCode::Esc => {
                    app.modal_input.clear();
                    app.input_mode = InputMode::Normal;
                }
                KeyCode::Enter => {
                    app.submit_add_task();
                }
                KeyCode::Backspace => {
                    app.modal_input.pop();
                }
                KeyCode::Char(c) => {
                    app.modal_input.push(c);
                }
                _ => {}
            }
            return Ok(None);
        }
        InputMode::Normal => {}
    }

    match code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.input_mode = InputMode::Help,
        KeyCode::Char('1') => app.set_view(ViewMode::Notes),
        KeyCode::Char('2') => app.set_view(ViewMode::Tasks),
        KeyCode::Char('3') => app.set_view(ViewMode::Tags),
        KeyCode::Tab => app.toggle_focus(),
        KeyCode::Char('/') => {
            app.input_mode = InputMode::Search;
        }
        KeyCode::Char('j') | KeyCode::Down => app.move_down(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_up(1),
        KeyCode::PageDown => app.move_down(10),
        KeyCode::PageUp => app.move_up(10),
        KeyCode::Char('g') | KeyCode::Home => app.move_top(),
        KeyCode::Char('G') | KeyCode::End => app.move_bottom(),
        KeyCode::Char(' ') => app.toggle_selected_task(),
        KeyCode::Enter => {
            if let Some(path) = app.activate_selected() {
                return Ok(Some(path));
            }
        }
        KeyCode::Char('e') => {
            if let Some(path) = app.active_note_path() {
                return Ok(Some(path));
            }
            app.status_message = Some("No note selected to edit".to_string());
        }
        KeyCode::Char('f') => app.cycle_task_status(),
        KeyCode::Char('s') => app.cycle_note_sort(),
        KeyCode::Char('c') => app.clear_filters(),
        KeyCode::Char('n') => app.begin_new_note(),
        KeyCode::Char('a') => app.begin_add_task(),
        KeyCode::Char('r') => app.reload_index(Some("Vault reloaded")),
        KeyCode::Esc if !app.search_query.is_empty() || app.active_tag.is_some() => {
            app.clear_filters();
        }
        _ => {}
    }

    Ok(None)
}

fn launch_external_editor(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    note_path: &Path,
) -> Result<()> {
    let (cmd, args) = resolve_editor();
    restore_terminal(terminal)?;

    let status = Command::new(&cmd).args(&args).arg(note_path).status();

    *terminal = setup_terminal()?;

    match status {
        Ok(exit) if exit.success() => {
            app.reload_index(Some("Closed editor & reloaded vault"));
        }
        Ok(exit) => {
            app.reload_index(Some(&format!("Editor exited with status {exit}")));
        }
        Err(err) => {
            app.status_message = Some(format!("Failed to launch {cmd}: {err}"));
        }
    }
    Ok(())
}
