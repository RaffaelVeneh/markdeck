use std::path::PathBuf;

use crate::model::{Note, NoteSort, Task, TaskStatusFilter, VaultIndex};
use crate::ops::{append_task_to_note, create_note, toggle_task_in_file};
use crate::parser::normalize_tag;
use crate::search::{filter_notes, filter_tasks};

/// Top-level workspace tab in the TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Notes,
    Tasks,
    Tags,
}

/// Active keyboard input mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Search,
    NewNote,
    AddTask,
    Help,
}

/// Focused pane inside the current split layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFocus {
    Left,
    Right,
}

/// Filter options in the Tasks sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskSidebarItem {
    Status(TaskStatusFilter),
    Tag(String),
}

/// Complete state of the interactive TUI.
pub struct App {
    pub index: VaultIndex,
    pub view: ViewMode,
    pub input_mode: InputMode,
    pub focus: PaneFocus,
    pub note_sort: NoteSort,
    pub task_status: TaskStatusFilter,
    pub active_tag: Option<String>,
    pub search_query: String,
    pub modal_input: String,
    pub status_message: Option<String>,
    pub should_quit: bool,

    pub note_selected: usize,
    pub preview_scroll: u16,
    pub task_sidebar_selected: usize,
    pub task_selected: usize,
    pub tag_selected: usize,
    pub tag_note_selected: usize,
}

impl App {
    /// Initializes TUI state from an indexed vault.
    pub fn new(index: VaultIndex) -> Self {
        Self {
            index,
            view: ViewMode::Notes,
            input_mode: InputMode::Normal,
            focus: PaneFocus::Left,
            note_sort: NoteSort::ModifiedDesc,
            task_status: TaskStatusFilter::Open,
            active_tag: None,
            search_query: String::new(),
            modal_input: String::new(),
            status_message: None,
            should_quit: false,
            note_selected: 0,
            preview_scroll: 0,
            task_sidebar_selected: 0,
            task_selected: 0,
            tag_selected: 0,
            tag_note_selected: 0,
        }
    }

    pub fn set_view(&mut self, view: ViewMode) {
        self.view = view;
        self.focus = match view {
            ViewMode::Notes => PaneFocus::Left,
            ViewMode::Tasks => PaneFocus::Right,
            ViewMode::Tags => PaneFocus::Left,
        };
        self.clamp_selections();
    }

    pub fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            PaneFocus::Left => PaneFocus::Right,
            PaneFocus::Right => PaneFocus::Left,
        };
    }

    pub fn filtered_notes(&self) -> Vec<&Note> {
        filter_notes(
            &self.index,
            &self.search_query,
            self.active_tag.as_deref(),
            self.note_sort,
        )
    }

    pub fn filtered_tasks(&self) -> Vec<&Task> {
        filter_tasks(
            &self.index,
            &self.search_query,
            self.active_tag.as_deref(),
            self.task_status,
        )
    }

    pub fn tag_list(&self) -> Vec<(String, usize)> {
        let needle = self.search_query.trim().to_ascii_lowercase();
        self.index
            .tag_counts
            .iter()
            .filter(|(tag, _)| needle.is_empty() || tag.contains(&needle))
            .map(|(k, &v)| (k.clone(), v))
            .collect()
    }

    pub fn selected_tag_in_tags_view(&self) -> Option<String> {
        let tags = self.tag_list();
        tags.get(self.tag_selected).map(|(t, _)| t.clone())
    }

    pub fn notes_for_selected_tag(&self) -> Vec<&Note> {
        let Some(tag) = self.selected_tag_in_tags_view() else {
            return Vec::new();
        };
        filter_notes(&self.index, "", Some(&tag), self.note_sort)
    }

    pub fn task_sidebar_items(&self) -> Vec<TaskSidebarItem> {
        let mut items = vec![
            TaskSidebarItem::Status(TaskStatusFilter::Open),
            TaskSidebarItem::Status(TaskStatusFilter::All),
            TaskSidebarItem::Status(TaskStatusFilter::Done),
        ];
        for tag in self.index.tag_counts.keys() {
            items.push(TaskSidebarItem::Tag(tag.clone()));
        }
        items
    }

    pub fn selected_note(&self) -> Option<&Note> {
        match self.view {
            ViewMode::Notes => {
                let notes = self.filtered_notes();
                notes.get(self.note_selected).copied()
            }
            ViewMode::Tasks => {
                let tasks = self.filtered_tasks();
                let task = tasks.get(self.task_selected)?;
                self.index.note_by_id(task.note_id)
            }
            ViewMode::Tags => {
                let notes = self.notes_for_selected_tag();
                notes.get(self.tag_note_selected).copied()
            }
        }
    }

    pub fn active_note_path(&self) -> Option<PathBuf> {
        self.selected_note().map(|n| n.path.clone())
    }

    pub fn move_down(&mut self, step: usize) {
        match (self.view, self.focus) {
            (ViewMode::Notes, PaneFocus::Left) => {
                let len = self.filtered_notes().len();
                if len > 0 {
                    let prev = self.note_selected;
                    self.note_selected = (self.note_selected + step).min(len - 1);
                    if self.note_selected != prev {
                        self.preview_scroll = 0;
                    }
                }
            }
            (ViewMode::Notes, PaneFocus::Right) => {
                let max_scroll = self
                    .selected_note()
                    .map(|n| n.line_count.saturating_sub(1))
                    .unwrap_or(0);
                self.preview_scroll = (self.preview_scroll as usize + step).min(max_scroll) as u16;
            }
            (ViewMode::Tasks, PaneFocus::Left) => {
                let len = self.task_sidebar_items().len();
                if len > 0 {
                    self.task_sidebar_selected = (self.task_sidebar_selected + step).min(len - 1);
                    self.apply_task_sidebar_selection();
                }
            }
            (ViewMode::Tasks, PaneFocus::Right) => {
                let len = self.filtered_tasks().len();
                if len > 0 {
                    self.task_selected = (self.task_selected + step).min(len - 1);
                }
            }
            (ViewMode::Tags, PaneFocus::Left) => {
                let len = self.tag_list().len();
                if len > 0 {
                    let prev = self.tag_selected;
                    self.tag_selected = (self.tag_selected + step).min(len - 1);
                    if self.tag_selected != prev {
                        self.tag_note_selected = 0;
                    }
                }
            }
            (ViewMode::Tags, PaneFocus::Right) => {
                let len = self.notes_for_selected_tag().len();
                if len > 0 {
                    self.tag_note_selected = (self.tag_note_selected + step).min(len - 1);
                }
            }
        }
    }

    pub fn move_up(&mut self, step: usize) {
        match (self.view, self.focus) {
            (ViewMode::Notes, PaneFocus::Left) => {
                let prev = self.note_selected;
                self.note_selected = self.note_selected.saturating_sub(step);
                if self.note_selected != prev {
                    self.preview_scroll = 0;
                }
            }
            (ViewMode::Notes, PaneFocus::Right) => {
                self.preview_scroll = self.preview_scroll.saturating_sub(step as u16);
            }
            (ViewMode::Tasks, PaneFocus::Left) => {
                self.task_sidebar_selected = self.task_sidebar_selected.saturating_sub(step);
                self.apply_task_sidebar_selection();
            }
            (ViewMode::Tasks, PaneFocus::Right) => {
                self.task_selected = self.task_selected.saturating_sub(step);
            }
            (ViewMode::Tags, PaneFocus::Left) => {
                let prev = self.tag_selected;
                self.tag_selected = self.tag_selected.saturating_sub(step);
                if self.tag_selected != prev {
                    self.tag_note_selected = 0;
                }
            }
            (ViewMode::Tags, PaneFocus::Right) => {
                self.tag_note_selected = self.tag_note_selected.saturating_sub(step);
            }
        }
    }

    pub fn move_top(&mut self) {
        match (self.view, self.focus) {
            (ViewMode::Notes, PaneFocus::Left) => {
                self.note_selected = 0;
                self.preview_scroll = 0;
            }
            (ViewMode::Notes, PaneFocus::Right) => self.preview_scroll = 0,
            (ViewMode::Tasks, PaneFocus::Left) => {
                self.task_sidebar_selected = 0;
                self.apply_task_sidebar_selection();
            }
            (ViewMode::Tasks, PaneFocus::Right) => self.task_selected = 0,
            (ViewMode::Tags, PaneFocus::Left) => {
                self.tag_selected = 0;
                self.tag_note_selected = 0;
            }
            (ViewMode::Tags, PaneFocus::Right) => self.tag_note_selected = 0,
        }
    }

    pub fn move_bottom(&mut self) {
        match (self.view, self.focus) {
            (ViewMode::Notes, PaneFocus::Left) => {
                let len = self.filtered_notes().len();
                self.note_selected = len.saturating_sub(1);
                self.preview_scroll = 0;
            }
            (ViewMode::Notes, PaneFocus::Right) => {
                self.preview_scroll = self
                    .selected_note()
                    .map(|n| n.line_count.saturating_sub(1))
                    .unwrap_or(0) as u16;
            }
            (ViewMode::Tasks, PaneFocus::Left) => {
                let len = self.task_sidebar_items().len();
                self.task_sidebar_selected = len.saturating_sub(1);
                self.apply_task_sidebar_selection();
            }
            (ViewMode::Tasks, PaneFocus::Right) => {
                let len = self.filtered_tasks().len();
                self.task_selected = len.saturating_sub(1);
            }
            (ViewMode::Tags, PaneFocus::Left) => {
                let len = self.tag_list().len();
                self.tag_selected = len.saturating_sub(1);
                self.tag_note_selected = 0;
            }
            (ViewMode::Tags, PaneFocus::Right) => {
                let len = self.notes_for_selected_tag().len();
                self.tag_note_selected = len.saturating_sub(1);
            }
        }
    }

    fn apply_task_sidebar_selection(&mut self) {
        let items = self.task_sidebar_items();
        if let Some(item) = items.get(self.task_sidebar_selected) {
            match item {
                TaskSidebarItem::Status(status) => {
                    self.task_status = *status;
                    self.active_tag = None;
                }
                TaskSidebarItem::Tag(tag) => {
                    self.active_tag = Some(tag.clone());
                }
            }
            self.task_selected = 0;
        }
    }

    pub fn toggle_selected_task(&mut self) {
        if self.view != ViewMode::Tasks {
            self.status_message =
                Some("Switch to [2] Tasks view and press Space to toggle a task".to_string());
            return;
        }
        let Some(task) = self.filtered_tasks().get(self.task_selected).cloned() else {
            return;
        };

        let path = task.path.clone();
        let rel_path = task.rel_path.clone();
        let line = task.line_number;
        let expected = task.checked;

        match toggle_task_in_file(&path, line, Some(expected)) {
            Ok(next_checked) => {
                let mark = if next_checked { "x" } else { " " };
                self.reload_index(Some(&format!("Toggled [{mark}] {rel_path}:{line}")));
            }
            Err(err) => {
                self.reload_index(Some(&format!("Toggle failed: {err}")));
            }
        }
    }

    /// Handles `Enter` in Normal mode. Returns a path if an external editor should be launched.
    pub fn activate_selected(&mut self) -> Option<PathBuf> {
        match self.view {
            ViewMode::Notes => self.active_note_path(),
            ViewMode::Tasks => {
                if self.focus == PaneFocus::Left {
                    self.apply_task_sidebar_selection();
                    self.focus = PaneFocus::Right;
                    return None;
                }
                let task = self.filtered_tasks().get(self.task_selected).cloned()?;
                let target_rel = task.rel_path.clone();
                let target_line = task.line_number;
                self.view = ViewMode::Notes;
                self.focus = PaneFocus::Right;
                if let Some(pos) = self
                    .filtered_notes()
                    .iter()
                    .position(|n| n.rel_path == target_rel)
                {
                    self.note_selected = pos;
                }
                self.preview_scroll = target_line.saturating_sub(4) as u16;
                self.status_message = Some(format!("Opened {target_rel}:{target_line}"));
                None
            }
            ViewMode::Tags => {
                if self.focus == PaneFocus::Left {
                    if let Some(tag) = self.selected_tag_in_tags_view() {
                        self.active_tag = Some(tag.clone());
                        self.view = ViewMode::Notes;
                        self.focus = PaneFocus::Left;
                        self.note_selected = 0;
                        self.preview_scroll = 0;
                        self.status_message = Some(format!("Filtered notes by #{tag}"));
                    }
                    None
                } else {
                    self.active_note_path()
                }
            }
        }
    }

    pub fn cycle_task_status(&mut self) {
        self.task_status = self.task_status.next();
        self.task_selected = 0;
        self.status_message = Some(format!("Task filter: {}", self.task_status.label()));
    }

    pub fn cycle_note_sort(&mut self) {
        self.note_sort = self.note_sort.next();
        self.note_selected = 0;
        self.preview_scroll = 0;
        self.status_message = Some(format!("Note sort: {}", self.note_sort.label()));
    }

    pub fn clear_filters(&mut self) {
        self.search_query.clear();
        self.active_tag = None;
        self.clamp_selections();
        self.status_message = Some("Cleared filters".to_string());
    }

    pub fn begin_new_note(&mut self) {
        self.modal_input.clear();
        self.input_mode = InputMode::NewNote;
    }

    pub fn begin_add_task(&mut self) {
        if self.selected_note().is_none() {
            self.status_message = Some("Select a note before adding a task".to_string());
            return;
        }
        self.modal_input.clear();
        self.input_mode = InputMode::AddTask;
    }

    pub fn submit_new_note(&mut self) {
        let raw = self.modal_input.trim().to_string();
        self.modal_input.clear();
        self.input_mode = InputMode::Normal;
        if raw.is_empty() {
            return;
        }

        let mut tags = Vec::new();
        let mut title_parts = Vec::new();
        for token in raw.split_whitespace() {
            if let Some(tag_part) = token.strip_prefix('#') {
                if let Some(norm) = normalize_tag(tag_part) {
                    tags.push(norm);
                    continue;
                }
            }
            title_parts.push(token);
        }

        let title_or_path = title_parts.join(" ");
        match create_note(&self.index.root, &title_or_path, None, &tags) {
            Ok(created) => {
                let rel = created
                    .strip_prefix(&self.index.root)
                    .unwrap_or(&created)
                    .to_string_lossy()
                    .replace('\\', "/");
                self.reload_index(Some(&format!("Created {rel}")));
                self.view = ViewMode::Notes;
                self.focus = PaneFocus::Left;
                if let Some(pos) = self.filtered_notes().iter().position(|n| n.rel_path == rel) {
                    self.note_selected = pos;
                    self.preview_scroll = 0;
                }
            }
            Err(err) => {
                self.status_message = Some(format!("Create failed: {err}"));
            }
        }
    }

    pub fn submit_add_task(&mut self) {
        let text = self.modal_input.trim().to_string();
        self.modal_input.clear();
        self.input_mode = InputMode::Normal;
        if text.is_empty() {
            return;
        }
        let Some(note) = self.selected_note().cloned() else {
            self.status_message = Some("No note selected".to_string());
            return;
        };
        match append_task_to_note(&note.path, &text) {
            Ok(line) => {
                self.reload_index(Some(&format!("Added task at {}:{}", note.rel_path, line)));
            }
            Err(err) => {
                self.status_message = Some(format!("Add task failed: {err}"));
            }
        }
    }

    pub fn reload_index(&mut self, msg: Option<&str>) {
        let prev_note_rel = self.selected_note().map(|n| n.rel_path.clone());
        match VaultIndex::build(&self.index.root) {
            Ok(new_index) => {
                self.index = new_index;
                if let Some(rel) = prev_note_rel {
                    if self.view == ViewMode::Notes {
                        if let Some(pos) =
                            self.filtered_notes().iter().position(|n| n.rel_path == rel)
                        {
                            self.note_selected = pos;
                        }
                    }
                }
                self.clamp_selections();
                if let Some(m) = msg {
                    self.status_message = Some(m.to_string());
                }
            }
            Err(err) => {
                self.status_message = Some(format!("Reload failed: {err}"));
            }
        }
    }

    pub fn clamp_selections(&mut self) {
        let note_len = self.filtered_notes().len();
        self.note_selected = if note_len == 0 {
            0
        } else {
            self.note_selected.min(note_len - 1)
        };

        let task_len = self.filtered_tasks().len();
        self.task_selected = if task_len == 0 {
            0
        } else {
            self.task_selected.min(task_len - 1)
        };

        let sidebar_len = self.task_sidebar_items().len();
        self.task_sidebar_selected = if sidebar_len == 0 {
            0
        } else {
            self.task_sidebar_selected.min(sidebar_len - 1)
        };

        let tag_len = self.tag_list().len();
        self.tag_selected = if tag_len == 0 {
            0
        } else {
            self.tag_selected.min(tag_len - 1)
        };

        let tag_notes_len = self.notes_for_selected_tag().len();
        self.tag_note_selected = if tag_notes_len == 0 {
            0
        } else {
            self.tag_note_selected.min(tag_notes_len - 1)
        };
    }
}
