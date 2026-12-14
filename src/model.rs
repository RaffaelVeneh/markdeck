use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::Serialize;

/// A single Markdown note indexed from the vault.
#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub id: usize,
    pub path: PathBuf,
    pub rel_path: String,
    pub folder: String,
    pub title: String,
    pub tags: Vec<String>,
    pub modified: Option<DateTime<Utc>>,
    pub line_count: usize,
    #[serde(skip_serializing)]
    pub content: String,
    pub open_tasks: usize,
    pub done_tasks: usize,
}

/// A Markdown checkbox task extracted from a note.
#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: usize,
    pub note_id: usize,
    pub path: PathBuf,
    pub rel_path: String,
    pub note_title: String,
    pub line_number: usize,
    pub checked: bool,
    pub text: String,
    pub tags: Vec<String>,
    pub inline_tags: Vec<String>,
    #[serde(skip_serializing)]
    pub raw_line: String,
}

/// Sorting options for the note list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoteSort {
    #[default]
    ModifiedDesc,
    TitleAsc,
    PathAsc,
}

impl NoteSort {
    /// Cycles to the next sort mode.
    pub fn next(self) -> Self {
        match self {
            Self::ModifiedDesc => Self::TitleAsc,
            Self::TitleAsc => Self::PathAsc,
            Self::PathAsc => Self::ModifiedDesc,
        }
    }

    /// Returns a human-readable label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::ModifiedDesc => "modified",
            Self::TitleAsc => "title",
            Self::PathAsc => "path",
        }
    }
}

/// Completion status filter for tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskStatusFilter {
    #[default]
    Open,
    All,
    Done,
}

impl TaskStatusFilter {
    /// Cycles to the next task filter.
    pub fn next(self) -> Self {
        match self {
            Self::Open => Self::All,
            Self::All => Self::Done,
            Self::Done => Self::Open,
        }
    }

    /// Returns a human-readable label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::All => "all",
            Self::Done => "done",
        }
    }
}

/// In-memory index of notes, tasks, tags, and folders in a vault.
#[derive(Debug, Clone)]
pub struct VaultIndex {
    pub root: PathBuf,
    pub notes: Vec<Note>,
    pub tasks: Vec<Task>,
    pub tag_counts: BTreeMap<String, usize>,
    pub folders: Vec<String>,
}
