use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::model::TaskStatusFilter;
use crate::parser::{detect_opening_fence, is_closing_fence, parse_task_checkbox};
use crate::tui::app::{App, InputMode, PaneFocus, TaskSidebarItem, ViewMode};

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const HIGHLIGHT_BG: Color = Color::Rgb(30, 52, 68);

/// Renders the full MarkDeck TUI frame.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(frame.area());

    render_header(frame, app, chunks[0]);
    render_body(frame, app, chunks[1]);
    render_footer(frame, app, chunks[2]);

    match app.input_mode {
        InputMode::Help => render_help_modal(frame),
        InputMode::NewNote => {
            render_input_modal(frame, "New Note (e.g. folder/Title #tag)", &app.modal_input)
        }
        InputMode::AddTask => {
            let title = app
                .selected_note()
                .map(|n| format!("Add Task to {}", n.rel_path))
                .unwrap_or_else(|| "Add Task".to_string());
            render_input_modal(frame, &title, &app.modal_input);
        }
        InputMode::Normal | InputMode::Search => {}
    }
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![
        Span::styled(
            " MarkDeck (mdk) ",
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
    ];

    let tabs = [
        (ViewMode::Notes, "[1] Notes"),
        (ViewMode::Tasks, "[2] Tasks"),
        (ViewMode::Tags, "[3] Tags"),
    ];
    for (mode, label) in tabs {
        let style = if app.view == mode {
            Style::default()
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default().fg(Color::Gray)
        };
        spans.push(Span::styled(label, style));
        spans.push(Span::raw("  "));
    }

    spans.push(Span::styled(
        format!(
            "| {} notes · {}/{} open tasks",
            app.index.notes.len(),
            app.index.total_open_tasks(),
            app.index.tasks.len()
        ),
        Style::default().fg(Color::Gray),
    ));

    if let Some(ref tag) = app.active_tag {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!(" #{tag} "),
            Style::default().fg(Color::Black).bg(Color::Yellow),
        ));
    }

    if app.view == ViewMode::Notes {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("sort:{}", app.note_sort.label()),
            Style::default().fg(MUTED),
        ));
    } else if app.view == ViewMode::Tasks {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("status:{}", app.task_status.label()),
            Style::default().fg(MUTED),
        ));
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(MUTED));
    let header = Paragraph::new(Line::from(spans)).block(block);
    frame.render_widget(header, area);
}

fn render_body(frame: &mut Frame, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(area);

    match app.view {
        ViewMode::Notes => {
            render_notes_list(frame, app, panes[0]);
            render_note_preview(frame, app, panes[1]);
        }
        ViewMode::Tasks => {
            render_task_sidebar(frame, app, panes[0]);
            render_task_list(frame, app, panes[1]);
        }
        ViewMode::Tags => {
            render_tag_list(frame, app, panes[0]);
            render_tag_notes(frame, app, panes[1]);
        }
    }
}

fn pane_border_style(focused: bool) -> Style {
    if focused {
        Style::default().fg(ACCENT)
    } else {
        Style::default().fg(MUTED)
    }
}

fn render_notes_list(frame: &mut Frame, app: &App, area: Rect) {
    let notes = app.filtered_notes();
    let items: Vec<ListItem> = if notes.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "No matching notes. Press 'n' to create one.",
            Style::default().fg(MUTED),
        )))]
    } else {
        notes
            .iter()
            .map(|note| {
                let task_badge = if note.open_tasks > 0 {
                    format!(" [{} open]", note.open_tasks)
                } else {
                    String::new()
                };
                let tags_str = if note.tags.is_empty() {
                    String::new()
                } else {
                    let preview: Vec<String> =
                        note.tags.iter().take(3).map(|t| format!("#{t}")).collect();
                    format!("  {}", preview.join(" "))
                };

                let line1 = Line::from(vec![
                    Span::styled(
                        note.title.clone(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(task_badge, Style::default().fg(Color::Yellow)),
                ]);
                let line2 = Line::from(vec![
                    Span::styled(note.rel_path.clone(), Style::default().fg(MUTED)),
                    Span::styled(tags_str, Style::default().fg(ACCENT)),
                ]);
                ListItem::new(vec![line1, line2])
            })
            .collect()
    };

    let mut state = ListState::default();
    if !notes.is_empty() {
        state.select(Some(app.note_selected));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(" Notes ({}) ", notes.len()))
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Left)),
        )
        .highlight_style(Style::default().bg(HIGHLIGHT_BG))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_note_preview(frame: &mut Frame, app: &App, area: Rect) {
    let Some(note) = app.selected_note() else {
        let empty = Paragraph::new("Select a note to preview or press 'n' to create a new note.")
            .block(
                Block::default()
                    .title(" Preview ")
                    .borders(Borders::ALL)
                    .border_style(pane_border_style(app.focus == PaneFocus::Right)),
            )
            .style(Style::default().fg(MUTED));
        frame.render_widget(empty, area);
        return;
    };

    let lines = style_markdown_lines(&note.content);
    let title = format!(
        " {} ({}) — {} open / {} done ",
        note.title, note.rel_path, note.open_tasks, note.done_tasks
    );

    let preview = Paragraph::new(lines)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Right)),
        )
        .wrap(Wrap { trim: false })
        .scroll((app.preview_scroll, 0));

    frame.render_widget(preview, area);
}

fn style_markdown_lines(content: &str) -> Vec<Line<'static>> {
    let mut styled = Vec::new();
    let mut active_fence: Option<(char, usize)> = None;

    for (idx, line) in content.lines().enumerate() {
        let line_no = format!("{:>3} │ ", idx + 1);
        let trimmed = line.trim_start();

        if let Some((fc, fl)) = active_fence {
            if is_closing_fence(trimmed, fc, fl) {
                active_fence = None;
            }
            styled.push(Line::from(vec![
                Span::styled(line_no, Style::default().fg(MUTED)),
                Span::styled(line.to_string(), Style::default().fg(Color::DarkGray)),
            ]));
            continue;
        }
        if let Some(fence) = detect_opening_fence(trimmed) {
            active_fence = Some(fence);
            styled.push(Line::from(vec![
                Span::styled(line_no, Style::default().fg(MUTED)),
                Span::styled(line.to_string(), Style::default().fg(Color::DarkGray)),
            ]));
            continue;
        }

        let body_span = if trimmed.starts_with('#') {
            Span::styled(
                line.to_string(),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )
        } else if let Some((checked, _)) = parse_task_checkbox(line) {
            if checked {
                Span::styled(
                    line.to_string(),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::DIM),
                )
            } else {
                Span::styled(line.to_string(), Style::default().fg(Color::Yellow))
            }
        } else {
            Span::raw(line.to_string())
        };

        styled.push(Line::from(vec![
            Span::styled(line_no, Style::default().fg(MUTED)),
            body_span,
        ]));
    }

    styled
}

fn render_task_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let items_data = app.task_sidebar_items();
    let items: Vec<ListItem> = items_data
        .iter()
        .map(|item| match item {
            TaskSidebarItem::Status(status) => {
                let count = match status {
                    TaskStatusFilter::Open => app.index.tasks.iter().filter(|t| !t.checked).count(),
                    TaskStatusFilter::All => app.index.tasks.len(),
                    TaskStatusFilter::Done => app.index.tasks.iter().filter(|t| t.checked).count(),
                };
                let active = app.active_tag.is_none() && app.task_status == *status;
                let style = if active {
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(Span::styled(
                    format!("Status: {} ({count})", status.label()),
                    style,
                )))
            }
            TaskSidebarItem::Tag(tag) => {
                let count = app.index.tag_counts.get(tag).copied().unwrap_or(0);
                let active = app.active_tag.as_deref() == Some(tag.as_str());
                let style = if active {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                };
                ListItem::new(Line::from(Span::styled(format!("#{tag} ({count})"), style)))
            }
        })
        .collect();

    let mut state = ListState::default();
    if !items_data.is_empty() {
        state.select(Some(app.task_sidebar_selected));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .title(" Filters & Tags ")
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Left)),
        )
        .highlight_style(Style::default().bg(HIGHLIGHT_BG))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_task_list(frame: &mut Frame, app: &App, area: Rect) {
    let tasks = app.filtered_tasks();
    let items: Vec<ListItem> = if tasks.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "No tasks match the current filter.",
            Style::default().fg(MUTED),
        )))]
    } else {
        tasks
            .iter()
            .map(|task| {
                let (box_str, box_color, text_style) = if task.checked {
                    (
                        "[x] ",
                        Color::Green,
                        Style::default().fg(Color::Gray).add_modifier(Modifier::DIM),
                    )
                } else {
                    ("[ ] ", Color::Yellow, Style::default())
                };
                let loc = format!("  {}:{}", task.rel_path, task.line_number);
                ListItem::new(Line::from(vec![
                    Span::styled(box_str, Style::default().fg(box_color)),
                    Span::styled(task.text.clone(), text_style),
                    Span::styled(loc, Style::default().fg(MUTED)),
                ]))
            })
            .collect()
    };

    let mut state = ListState::default();
    if !tasks.is_empty() {
        state.select(Some(app.task_selected));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(
                    " Tasks ({}) — Space: toggle · Enter: open note ",
                    tasks.len()
                ))
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Right)),
        )
        .highlight_style(Style::default().bg(HIGHLIGHT_BG))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_tag_list(frame: &mut Frame, app: &App, area: Rect) {
    let tags = app.tag_list();
    let items: Vec<ListItem> = if tags.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "No tags indexed yet.",
            Style::default().fg(MUTED),
        )))]
    } else {
        tags.iter()
            .map(|(tag, count)| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("#{tag}"), Style::default().fg(ACCENT)),
                    Span::styled(format!(" ({count})"), Style::default().fg(MUTED)),
                ]))
            })
            .collect()
    };

    let mut state = ListState::default();
    if !tags.is_empty() {
        state.select(Some(app.tag_selected));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(" Tags ({}) ", tags.len()))
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Left)),
        )
        .highlight_style(Style::default().bg(HIGHLIGHT_BG))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_tag_notes(frame: &mut Frame, app: &App, area: Rect) {
    let selected_tag = app.selected_tag_in_tags_view();
    let notes = app.notes_for_selected_tag();
    let items: Vec<ListItem> = if notes.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "Select a tag to view matching notes.",
            Style::default().fg(MUTED),
        )))]
    } else {
        notes
            .iter()
            .map(|note| {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        note.title.clone(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!("  {}", note.rel_path), Style::default().fg(MUTED)),
                    Span::styled(
                        format!("  [{} open]", note.open_tasks),
                        Style::default().fg(Color::Yellow),
                    ),
                ]))
            })
            .collect()
    };

    let mut state = ListState::default();
    if !notes.is_empty() {
        state.select(Some(app.tag_note_selected));
    }

    let title = match selected_tag {
        Some(tag) => format!(" Notes tagged #{tag} ({}) ", notes.len()),
        None => " Notes ".to_string(),
    };

    let list = List::new(items)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(pane_border_style(app.focus == PaneFocus::Right)),
        )
        .highlight_style(Style::default().bg(HIGHLIGHT_BG))
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let content = if app.input_mode == InputMode::Search {
        Line::from(vec![
            Span::styled(
                " / Search: ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::raw(app.search_query.clone()),
            Span::styled("█", Style::default().fg(ACCENT)),
            Span::styled("   (Enter: apply, Esc: clear)", Style::default().fg(MUTED)),
        ])
    } else {
        let mut spans = Vec::new();
        if !app.search_query.is_empty() {
            spans.push(Span::styled(
                format!("filter:\"{}\"  ", app.search_query),
                Style::default().fg(Color::Yellow),
            ));
        }
        if let Some(ref msg) = app.status_message {
            spans.push(Span::styled(
                format!("{msg}  |  "),
                Style::default().fg(Color::Green),
            ));
        }
        spans.push(Span::styled(
            "1-3:views  Tab:pane  j/k:move  /:search  Space:toggle  f:status  s:sort  e:edit  n:new  a:add-task  ?:help  q:quit",
            Style::default().fg(Color::Gray),
        ));
        Line::from(spans)
    };

    let border_color = if app.input_mode == InputMode::Search {
        ACCENT
    } else {
        MUTED
    };

    let footer = Paragraph::new(content).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color)),
    );
    frame.render_widget(footer, area);
}

fn render_input_modal(frame: &mut Frame, title: &str, value: &str) {
    let area = centered_rect(64, 5, frame.area());
    frame.render_widget(Clear, area);
    let paragraph = Paragraph::new(Line::from(vec![
        Span::raw(value.to_string()),
        Span::styled("█", Style::default().fg(ACCENT)),
    ]))
    .block(
        Block::default()
            .title(format!(" {title} (Enter: confirm, Esc: cancel) "))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    frame.render_widget(paragraph, area);
}

fn render_help_modal(frame: &mut Frame) {
    let area = centered_rect(72, 18, frame.area());
    frame.render_widget(Clear, area);
    let lines = vec![
        Line::from(Span::styled(
            "MarkDeck (mdk) Keybindings",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("  1 / 2 / 3       Switch between Notes, Tasks, and Tags views"),
        Line::from("  Tab             Switch focus between left and right panes"),
        Line::from("  j / k / ↑ / ↓   Move selection or scroll preview"),
        Line::from("  g / G           Jump to top / bottom"),
        Line::from("  /               Incremental search (supports #tag tokens)"),
        Line::from("  Space           Toggle selected task (- [ ] <-> - [x]) in Tasks view"),
        Line::from("  Enter           Open note / jump to task source / filter by tag"),
        Line::from("  e               Open selected note in $EDITOR"),
        Line::from("  n               Create a new Markdown note"),
        Line::from("  a               Quick-add a - [ ] task to selected note"),
        Line::from("  f / s / c       Cycle task status / cycle note sort / clear filters"),
        Line::from("  r / ? / q       Reload vault / toggle help / quit"),
    ];

    let help = Paragraph::new(lines).block(
        Block::default()
            .title(" Help (Esc or ? to close) ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    frame.render_widget(help, area);
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let popup_height = height.min(area.height.saturating_sub(2)).max(3);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(popup_height),
            Constraint::Fill(1),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}
