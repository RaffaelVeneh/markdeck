use serde::Serialize;

use crate::index::compare_note_order;
use crate::model::{Note, NoteSort, Task, TaskStatusFilter, VaultIndex};
use crate::parser::normalize_tag;

/// Parsed search query split into explicit tag filters and text search terms.
#[derive(Debug, Clone, Default)]
pub struct ParsedQuery {
    pub tags: Vec<String>,
    pub terms: Vec<String>,
}

/// A line-level search match across the vault.
#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub rel_path: String,
    pub note_title: String,
    pub line_number: usize,
    pub line_text: String,
}

/// Parses a search string into `#tag` / `tag:<name>` filters and free-text terms.
pub fn parse_query(raw: &str) -> ParsedQuery {
    let mut parsed = ParsedQuery::default();
    for token in raw.split_whitespace() {
        if let Some(rest) = token
            .strip_prefix("tag:")
            .or_else(|| token.strip_prefix('#'))
        {
            if let Some(norm) = normalize_tag(rest) {
                parsed.tags.push(norm);
                continue;
            }
        }
        let lower = token.to_ascii_lowercase();
        if !lower.is_empty() {
            parsed.terms.push(lower);
        }
    }
    parsed
}

/// Filters and ranks notes matching `query` and optional `active_tag`.
pub fn filter_notes<'a>(
    index: &'a VaultIndex,
    query: &str,
    active_tag: Option<&str>,
    sort: NoteSort,
) -> Vec<&'a Note> {
    let parsed = parse_query(query);
    let active_norm = active_tag.and_then(normalize_tag);

    let mut matched: Vec<(u8, &'a Note)> = index
        .notes
        .iter()
        .filter_map(|note| {
            if let Some(ref tag) = active_norm {
                if !note_has_tag(note, tag) {
                    return None;
                }
            }
            for tag in &parsed.tags {
                if !note_has_tag(note, tag) {
                    return None;
                }
            }

            if parsed.terms.is_empty() {
                return Some((0, note));
            }

            let title_lower = note.title.to_ascii_lowercase();
            let path_lower = note.rel_path.to_ascii_lowercase();
            let content_lower = note.content.to_ascii_lowercase();

            let mut all_in_header = true;
            for term in &parsed.terms {
                let in_header = title_lower.contains(term)
                    || path_lower.contains(term)
                    || note.tags.iter().any(|t| t.contains(term));
                if !in_header {
                    all_in_header = false;
                    if !content_lower.contains(term) {
                        return None;
                    }
                }
            }

            let tier = if all_in_header { 0 } else { 1 };
            Some((tier, note))
        })
        .collect();

    matched.sort_by(|(tier_a, note_a), (tier_b, note_b)| {
        tier_a
            .cmp(tier_b)
            .then_with(|| compare_note_order(note_a, note_b, sort))
    });

    matched.into_iter().map(|(_, n)| n).collect()
}

/// Filters tasks across all notes by status, optional `active_tag`, and `query`.
pub fn filter_tasks<'a>(
    index: &'a VaultIndex,
    query: &str,
    active_tag: Option<&str>,
    status: TaskStatusFilter,
) -> Vec<&'a Task> {
    let parsed = parse_query(query);
    let active_norm = active_tag.and_then(normalize_tag);

    index
        .tasks
        .iter()
        .filter(|task| match status {
            TaskStatusFilter::All => true,
            TaskStatusFilter::Open => !task.checked,
            TaskStatusFilter::Done => task.checked,
        })
        .filter(|task| {
            if let Some(ref tag) = active_norm {
                if !task_has_tag(task, tag) {
                    return false;
                }
            }
            for tag in &parsed.tags {
                if !task_has_tag(task, tag) {
                    return false;
                }
            }

            let text_lower = task.text.to_ascii_lowercase();
            let title_lower = task.note_title.to_ascii_lowercase();
            let path_lower = task.rel_path.to_ascii_lowercase();

            parsed.terms.iter().all(|term| {
                text_lower.contains(term)
                    || title_lower.contains(term)
                    || path_lower.contains(term)
                    || task.tags.iter().any(|t| t.contains(term))
            })
        })
        .collect()
}

/// Searches matching lines across all indexed notes for CLI `mdk search`.
pub fn search_matching_lines(
    index: &VaultIndex,
    query: &str,
    active_tag: Option<&str>,
) -> Vec<SearchHit> {
    let parsed = parse_query(query);
    let active_norm = active_tag.and_then(normalize_tag);
    let mut hits = Vec::new();

    for note in index.sorted_notes(NoteSort::PathAsc) {
        if let Some(ref tag) = active_norm {
            if !note_has_tag(note, tag) {
                continue;
            }
        }
        if !parsed.tags.iter().all(|t| note_has_tag(note, t)) {
            continue;
        }

        if parsed.terms.is_empty() {
            hits.push(SearchHit {
                rel_path: note.rel_path.clone(),
                note_title: note.title.clone(),
                line_number: 1,
                line_text: note.title.clone(),
            });
            continue;
        }

        for (idx, line) in note.content.lines().enumerate() {
            let line_lower = line.to_ascii_lowercase();
            if parsed.terms.iter().all(|term| line_lower.contains(term)) {
                hits.push(SearchHit {
                    rel_path: note.rel_path.clone(),
                    note_title: note.title.clone(),
                    line_number: idx + 1,
                    line_text: line.trim().to_string(),
                });
            }
        }
    }

    hits
}

fn note_has_tag(note: &Note, tag: &str) -> bool {
    note.tags
        .iter()
        .any(|t| t == tag || t.starts_with(&format!("{tag}/")))
}

fn task_has_tag(task: &Task, tag: &str) -> bool {
    task.tags
        .iter()
        .any(|t| t == tag || t.starts_with(&format!("{tag}/")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn filters_notes_and_tasks_with_tags_and_terms() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("rust.md"),
            "# Rust Guide\n- [ ] Build CLI #rust #cli\n- [x] Setup repo\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("groceries.md"),
            "# Groceries\n- [ ] Buy coffee #home\n",
        )
        .unwrap();

        let index = VaultIndex::build(dir.path()).unwrap();

        let notes = filter_notes(&index, "#rust cli", None, NoteSort::TitleAsc);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "Rust Guide");

        let open_tasks = filter_tasks(&index, "", Some("rust"), TaskStatusFilter::Open);
        assert_eq!(open_tasks.len(), 1);
        assert_eq!(open_tasks[0].text, "Build CLI #rust #cli");

        let hits = search_matching_lines(&index, "coffee", None);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line_number, 2);
    }
}
