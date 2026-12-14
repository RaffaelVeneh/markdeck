use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::{bail, Result};
use chrono::{DateTime, Utc};
use ignore::WalkBuilder;

use crate::model::{Note, NoteSort, Task, VaultIndex};
use crate::parser::parse_markdown;

impl VaultIndex {
    /// Scans `root` for Markdown files (`.md`, `.markdown`) respecting `.gitignore`
    /// and builds an in-memory index of notes, tasks, tags, and folders.
    pub fn build(root: &Path) -> Result<Self> {
        if !root.exists() {
            bail!("vault directory does not exist: {}", root.display());
        }
        if !root.is_dir() {
            bail!("vault path is not a directory: {}", root.display());
        }

        let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());

        let mut notes = Vec::new();
        let mut tasks = Vec::new();
        let mut tag_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut folder_set: BTreeSet<String> = BTreeSet::new();

        let walker = WalkBuilder::new(&canonical_root)
            .hidden(true)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .sort_by_file_path(|a, b| a.cmp(b))
            .build();

        for entry in walker.flatten() {
            let path = entry.path();
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            if !is_markdown_file(path) {
                continue;
            }

            // Skip files that are not valid UTF-8 rather than aborting the whole vault scan.
            let Ok(content) = fs::read_to_string(path) else {
                continue;
            };

            let rel_path = path
                .strip_prefix(&canonical_root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");

            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .map(DateTime::<Utc>::from);

            let note_id = notes.len();
            let (note, mut note_tasks) =
                parse_markdown(note_id, path.to_path_buf(), rel_path, content, modified);

            if !note.folder.is_empty() {
                folder_set.insert(note.folder.clone());
            }
            for tag in &note.tags {
                *tag_counts.entry(tag.clone()).or_insert(0) += 1;
            }
            for task in &mut note_tasks {
                task.id = tasks.len();
                tasks.push(task.clone());
            }
            notes.push(note);
        }

        Ok(Self {
            root: canonical_root,
            notes,
            tasks,
            tag_counts,
            folders: folder_set.into_iter().collect(),
        })
    }

    /// Returns references to all notes sorted by `sort`.
    pub fn sorted_notes(&self, sort: NoteSort) -> Vec<&Note> {
        let mut list: Vec<&Note> = self.notes.iter().collect();
        sort_note_refs(&mut list, sort);
        list
    }

    /// Looks up a note by its `note_id`.
    pub fn note_by_id(&self, note_id: usize) -> Option<&Note> {
        self.notes.get(note_id)
    }

    /// Looks up a task by its `task_id`.
    pub fn task_by_id(&self, task_id: usize) -> Option<&Task> {
        self.tasks.get(task_id)
    }

    /// Counts open tasks across the vault.
    pub fn total_open_tasks(&self) -> usize {
        self.tasks.iter().filter(|t| !t.checked).count()
    }

    /// Resolves a user-supplied file argument against the vault root.
    pub fn resolve_note_path(&self, file: &Path) -> Result<std::path::PathBuf> {
        if file.is_absolute() {
            return Ok(file.to_path_buf());
        }
        let direct = self.root.join(file);
        if direct.exists() {
            return Ok(direct);
        }
        let normalized = file.to_string_lossy().replace('\\', "/");
        if let Some(found) = self
            .notes
            .iter()
            .find(|n| n.rel_path == normalized || n.rel_path.ends_with(&format!("/{normalized}")))
        {
            return Ok(found.path.clone());
        }
        Ok(direct)
    }

    /// Returns a human-readable summary of the indexed vault.
    pub fn describe(&self) -> String {
        format!(
            "{} ({} notes, {} tasks)",
            self.root.display(),
            self.notes.len(),
            self.tasks.len()
        )
    }
}

/// Sorts a mutable slice of note references in place.
pub fn sort_note_refs(notes: &mut [&Note], sort: NoteSort) {
    notes.sort_by(|a, b| match sort {
        NoteSort::ModifiedDesc => b
            .modified
            .cmp(&a.modified)
            .then_with(|| a.rel_path.cmp(&b.rel_path)),
        NoteSort::TitleAsc => a
            .title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.rel_path.cmp(&b.rel_path)),
        NoteSort::PathAsc => a.rel_path.cmp(&b.rel_path),
    });
}

/// Compares note relevance against a query when sorting ties or search results.
pub fn compare_note_order(a: &Note, b: &Note, sort: NoteSort) -> Ordering {
    match sort {
        NoteSort::ModifiedDesc => b
            .modified
            .cmp(&a.modified)
            .then_with(|| a.rel_path.cmp(&b.rel_path)),
        NoteSort::TitleAsc => a
            .title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.rel_path.cmp(&b.rel_path)),
        NoteSort::PathAsc => a.rel_path.cmp(&b.rel_path),
    }
}

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn builds_index_and_respects_gitignore() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(".gitignore"), "ignored.md\nsecret/\n").unwrap();
        fs::write(dir.path().join("alpha.md"), "# Alpha\n- [ ] One #dev\n").unwrap();
        fs::create_dir_all(dir.path().join("sub")).unwrap();
        fs::write(
            dir.path().join("sub/beta.markdown"),
            "# Beta\n- [x] Done #dev\n",
        )
        .unwrap();
        fs::write(dir.path().join("ignored.md"), "# Ignored\n- [ ] Nope\n").unwrap();
        fs::create_dir_all(dir.path().join("secret")).unwrap();
        fs::write(dir.path().join("secret/hidden.md"), "# Secret\n").unwrap();

        // Initialize a dummy .git folder so `ignore` honors .gitignore.
        fs::create_dir_all(dir.path().join(".git")).unwrap();

        let index = VaultIndex::build(dir.path()).unwrap();
        assert_eq!(index.notes.len(), 2);
        assert_eq!(index.tasks.len(), 2);
        assert_eq!(index.total_open_tasks(), 1);
        assert_eq!(index.tag_counts.get("dev"), Some(&2));
        assert_eq!(index.folders, vec!["sub".to_string()]);
    }
}
