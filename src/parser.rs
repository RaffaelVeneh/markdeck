use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::model::{Note, Task};

/// Parses a Markdown document into a [`Note`] and its extracted [`Task`] items.
///
/// Frontmatter metadata (`title`, `tags`/`tag`), fenced code blocks (`` ``` `` / `~~~`),
/// inline `#tags`, and `- [ ]` / `- [x]` checkboxes are parsed while preserving exact
/// 1-based source line numbers.
pub fn parse_markdown(
    note_id: usize,
    path: PathBuf,
    rel_path: String,
    content: String,
    modified: Option<DateTime<Utc>>,
) -> (Note, Vec<Task>) {
    let clean_content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let lines: Vec<&str> = clean_content.lines().collect();
    let line_count = lines.len();

    let (frontmatter_title, frontmatter_tags, body_start_idx) = extract_frontmatter(&lines);

    let mut note_tags: BTreeSet<String> = frontmatter_tags.into_iter().collect();
    let mut heading_title: Option<String> = None;
    let mut raw_tasks: Vec<ParsedTaskLine> = Vec::new();
    let mut open_tasks = 0usize;
    let mut done_tasks = 0usize;

    let mut active_fence: Option<(char, usize)> = None;

    for (idx, &raw_line) in lines.iter().enumerate().skip(body_start_idx) {
        let trimmed = raw_line.trim_start();
        if let Some((fence_char, fence_len)) = active_fence {
            if is_closing_fence(trimmed, fence_char, fence_len) {
                active_fence = None;
            }
            continue;
        }
        if let Some(fence) = detect_opening_fence(trimmed) {
            active_fence = Some(fence);
            continue;
        }

        if heading_title.is_none() {
            if let Some(title) = parse_h1_heading(trimmed) {
                heading_title = Some(title);
            }
        }

        let line_tags = extract_inline_tags(raw_line);
        for tag in &line_tags {
            note_tags.insert(tag.clone());
        }

        if let Some((checked, text)) = parse_task_checkbox(raw_line) {
            if checked {
                done_tasks += 1;
            } else {
                open_tasks += 1;
            }
            raw_tasks.push(ParsedTaskLine {
                line_number: idx + 1,
                checked,
                text,
                inline_tags: line_tags,
                raw_line: raw_line.to_string(),
            });
        }
    }

    let title = frontmatter_title
        .filter(|s| !s.trim().is_empty())
        .or(heading_title)
        .unwrap_or_else(|| fallback_title(&path));

    let folder = Path::new(&rel_path)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    let sorted_note_tags: Vec<String> = note_tags.into_iter().collect();

    let tasks = raw_tasks
        .into_iter()
        .enumerate()
        .map(|(offset, t)| {
            let mut combined: BTreeSet<String> = sorted_note_tags.iter().cloned().collect();
            for tag in &t.inline_tags {
                combined.insert(tag.clone());
            }
            Task {
                id: offset,
                note_id,
                path: path.clone(),
                rel_path: rel_path.clone(),
                note_title: title.clone(),
                line_number: t.line_number,
                checked: t.checked,
                text: t.text,
                tags: combined.into_iter().collect(),
                inline_tags: t.inline_tags,
                raw_line: t.raw_line,
            }
        })
        .collect();

    let note = Note {
        id: note_id,
        path,
        rel_path,
        folder,
        title,
        tags: sorted_note_tags,
        modified,
        line_count,
        content,
        open_tasks,
        done_tasks,
    };

    (note, tasks)
}

struct ParsedTaskLine {
    line_number: usize,
    checked: bool,
    text: String,
    inline_tags: Vec<String>,
    raw_line: String,
}

fn fallback_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string()
}

fn extract_frontmatter(lines: &[&str]) -> (Option<String>, Vec<String>, usize) {
    if lines.first().map(|l| l.trim()) != Some("---") {
        return (None, Vec::new(), 0);
    }

    let Some(end_rel) = lines
        .iter()
        .skip(1)
        .position(|l| matches!(l.trim(), "---" | "..."))
    else {
        return (None, Vec::new(), 0);
    };

    let end_idx = end_rel + 1;
    let yaml_block = lines[1..end_idx].join("\n");
    let body_start = end_idx + 1;

    let Ok(serde_yaml::Value::Mapping(map)) =
        serde_yaml::from_str::<serde_yaml::Value>(&yaml_block)
    else {
        return (None, Vec::new(), body_start);
    };

    let title = map
        .get(serde_yaml::Value::String("title".to_string()))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());

    let mut tags = Vec::new();
    for key in ["tags", "tag"] {
        if let Some(val) = map.get(serde_yaml::Value::String(key.to_string())) {
            collect_yaml_tags(val, &mut tags);
        }
    }

    (title, tags, body_start)
}

fn collect_yaml_tags(val: &serde_yaml::Value, out: &mut Vec<String>) {
    match val {
        serde_yaml::Value::Sequence(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    if let Some(norm) = normalize_tag(s) {
                        out.push(norm);
                    }
                }
            }
        }
        serde_yaml::Value::String(s) => {
            for part in s.split([',', ' ', '\t']) {
                if let Some(norm) = normalize_tag(part) {
                    out.push(norm);
                }
            }
        }
        _ => {}
    }
}

/// Normalizes a tag string to lowercase without leading `#`.
pub fn normalize_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#').trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.chars().next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/'))
    {
        Some(trimmed.to_ascii_lowercase())
    } else {
        None
    }
}

/// Detects an opening fenced code block (` ``` ` or `~~~`) and returns `(char, len)`.
pub fn detect_opening_fence(trimmed_line: &str) -> Option<(char, usize)> {
    let first = trimmed_line.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed_line.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        // CommonMark: backtick info strings cannot contain backticks.
        if first == '`' && trimmed_line[count..].contains('`') {
            return None;
        }
        Some((first, count))
    } else {
        None
    }
}

/// Checks if a trimmed line closes an active fenced code block.
pub fn is_closing_fence(trimmed_line: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed_line
        .chars()
        .take_while(|&c| c == fence_char)
        .count();
    count >= min_len && trimmed_line[count..].trim().is_empty()
}

fn parse_h1_heading(trimmed_line: &str) -> Option<String> {
    let rest = trimmed_line.strip_prefix("# ")?;
    let title = rest.trim().trim_end_matches('#').trim();
    if title.is_empty() {
        None
    } else {
        Some(title.to_string())
    }
}

/// Parses a Markdown checkbox task line (`- [ ] text`, `* [x] text`, `+ [X] text`).
///
/// Returns `Some((checked, task_text))` if valid.
pub fn parse_task_checkbox(line: &str) -> Option<(bool, String)> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    let bullet = chars.next()?;
    if !matches!(bullet, '-' | '*' | '+') {
        return None;
    }
    let after_bullet = chars.as_str();
    if !after_bullet.starts_with(char::is_whitespace) {
        return None;
    }
    let after_ws = after_bullet.trim_start();
    let (checked, rest) = if let Some(r) = after_ws.strip_prefix("[ ]") {
        (false, r)
    } else {
        let r = after_ws
            .strip_prefix("[x]")
            .or_else(|| after_ws.strip_prefix("[X]"))?;
        (true, r)
    };

    if rest.is_empty() {
        Some((checked, String::new()))
    } else if rest.starts_with(char::is_whitespace) {
        Some((checked, rest.trim().to_string()))
    } else {
        None
    }
}

/// Extracts `#tag` tokens from a line while skipping inline backtick code spans,
/// URL fragments (`https://...#anchor`), and numeric hashes (`#123`).
pub fn extract_inline_tags(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut tags = BTreeSet::new();
    let mut in_code = false;
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'`' {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            i += 1;
            continue;
        }
        if bytes[i] == b'#' {
            let valid_prefix = if i == 0 {
                true
            } else {
                let prev = bytes[i - 1];
                prev.is_ascii_whitespace() || matches!(prev, b'(' | b'[' | b'{' | b',' | b';')
            };
            if valid_prefix && i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic() {
                let start = i + 1;
                let mut end = start + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || matches!(bytes[end], b'_' | b'-' | b'/'))
                {
                    end += 1;
                }
                let raw = &line[start..end];
                let clean = raw.trim_end_matches('/');
                if !clean.is_empty() {
                    tags.insert(clean.to_ascii_lowercase());
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }

    tags.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_tags_and_ignores_code_fences() {
        let md = "\
---
title: Sprint Planning
tags: [Work, \"#Rust\", backend]
---

# Ignored H1 because frontmatter has title

- [ ] Ship v1 #cli
- [x] Write parser #rust/tui

```markdown
- [ ] Fake task inside fence #fake
```

~~~
* [ ] Another fake task #ignored
~~~

Check URL https://example.com#section and issue #42 and `#code-tag`.
";
        let (note, tasks) = parse_markdown(
            0,
            PathBuf::from("work/sprint.md"),
            "work/sprint.md".to_string(),
            md.to_string(),
            None,
        );

        assert_eq!(note.title, "Sprint Planning");
        assert_eq!(note.folder, "work");
        assert_eq!(note.open_tasks, 1);
        assert_eq!(note.done_tasks, 1);
        assert_eq!(
            note.tags,
            vec!["backend", "cli", "rust", "rust/tui", "work"]
        );
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].line_number, 8);
        assert!(!tasks[0].checked);
        assert_eq!(tasks[0].text, "Ship v1 #cli");
        assert_eq!(tasks[1].line_number, 9);
        assert!(tasks[1].checked);
    }

    #[test]
    fn falls_back_to_h1_then_filename_and_survives_bad_yaml() {
        let md = "\
---
title: [broken yaml
---

# Real Heading

* [X] Uppercase X
";
        let (note, tasks) = parse_markdown(
            0,
            PathBuf::from("notes/fallback.md"),
            "notes/fallback.md".to_string(),
            md.to_string(),
            None,
        );
        assert_eq!(note.title, "Real Heading");
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].checked);
        assert_eq!(tasks[0].line_number, 7);

        let (no_heading, _) = parse_markdown(
            1,
            PathBuf::from("daily-log.md"),
            "daily-log.md".to_string(),
            "Just some plain text.".to_string(),
            None,
        );
        assert_eq!(no_heading.title, "daily-log");
    }
}
