use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::model::NoteSort;

/// MarkDeck (`mdk`) — Local Markdown note & task TUI and query CLI.
#[derive(Debug, Parser)]
#[command(
    name = "mdk",
    version,
    about = "MarkDeck — Keyboard-driven local Markdown note & task TUI and query CLI"
)]
pub struct Cli {
    /// Vault directory containing Markdown notes (defaults to current directory).
    #[arg(short, long, global = true, value_name = "DIR")]
    pub dir: Option<PathBuf>,

    /// Optional vault path when launching the interactive TUI (`mdk [PATH]`).
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Cli {
    /// Resolves the target vault directory from `--dir`, positional `PATH`, or `.`.
    pub fn vault_dir(&self) -> PathBuf {
        self.dir
            .clone()
            .or_else(|| self.path.clone())
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Sort order argument for CLI commands.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SortArg {
    Modified,
    Title,
    Path,
}

impl From<SortArg> for NoteSort {
    fn from(arg: SortArg) -> Self {
        match arg {
            SortArg::Modified => NoteSort::ModifiedDesc,
            SortArg::Title => NoteSort::TitleAsc,
            SortArg::Path => NoteSort::PathAsc,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// List notes in the vault.
    Notes {
        /// Filter notes by tag (with or without leading #).
        #[arg(short, long)]
        tag: Option<String>,
        /// Sort order for results.
        #[arg(short, long, value_enum, default_value_t = SortArg::Modified)]
        sort: SortArg,
        /// Output JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
    /// Query tasks (- [ ] / - [x]) across all notes.
    Tasks {
        /// Show only open tasks (- [ ]).
        #[arg(long, conflicts_with = "done")]
        open: bool,
        /// Show only completed tasks (- [x]).
        #[arg(long, conflicts_with = "open")]
        done: bool,
        /// Filter tasks by tag (with or without leading #).
        #[arg(short, long)]
        tag: Option<String>,
        /// Filter tasks by note path or title substring.
        #[arg(short, long)]
        note: Option<String>,
        /// Output JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
    /// List all tags and note counts across the vault.
    Tags {
        /// Output JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
    /// Search notes and lines by text and #tag tokens.
    Search {
        /// Search terms or #tag filters.
        #[arg(required = true)]
        query: Vec<String>,
        /// Additional tag filter.
        #[arg(short, long)]
        tag: Option<String>,
        /// Output JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
    /// Toggle a task checkbox at FILE:LINE directly on disk.
    Toggle {
        /// Note path (absolute or relative to vault root).
        file: PathBuf,
        /// 1-based line number of the task.
        line: usize,
    },
    /// Create a new Markdown note in the vault.
    New {
        /// Note title or relative file path.
        title: String,
        /// Optional subfolder inside the vault.
        #[arg(short, long)]
        folder: Option<String>,
        /// Optional tags to include in YAML frontmatter.
        #[arg(short, long)]
        tag: Vec<String>,
    },
    /// Append a new `- [ ]` task to an existing note.
    Add {
        /// Target note path (absolute or relative to vault root).
        file: PathBuf,
        /// Task text.
        #[arg(required = true)]
        text: Vec<String>,
    },
}
