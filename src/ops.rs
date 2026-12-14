use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use tempfile::NamedTempFile;

use crate::parser::normalize_tag;

/// Splits `content` into line slices while preserving each line's exact ending
/// (`\r\n`, `\n`, or none on the final line).
pub fn split_lines_preserving_endings(content: &str) -> Vec<&str> {
    if content.is_empty() {
        return Vec::new();
    }
    content.split_inclusive('\n').collect()
}

/// Toggles the checkbox state on a single Markdown task line, preserving
/// indentation, bullet character (`-`, `*`, `+`), task text, and exact line ending.
pub fn toggle_task_line(line: &str, expected_checked: Option<bool>) -> Result<(String, bool)> {
    let (body, ending) = if let Some(stripped) = line.strip_suffix("\r\n") {
        (stripped, "\r\n")
    } else if let Some(stripped) = line.strip_suffix('\n') {
        (stripped, "\n")
    } else {
        (line, "")
    };

    let indent_len = body.len() - body.trim_start().len();
    let indent = &body[..indent_len];
    let after_indent = &body[indent_len..];

    let mut chars = after_indent.chars();
    let Some(bullet) = chars.next() else {
        bail!("line is empty and not a Markdown task");
    };
    if !matches!(bullet, '-' | '*' | '+') {
        bail!("line does not start with a Markdown list bullet");
    }

    let after_bullet = chars.as_str();
    let ws_after_bullet_len = after_bullet.len() - after_bullet.trim_start().len();
    if ws_after_bullet_len == 0 {
        bail!("missing space after list bullet");
    }
    let ws_after_bullet = &after_bullet[..ws_after_bullet_len];
    let after_ws = &after_bullet[ws_after_bullet_len..];

    let (currently_checked, rest) = if let Some(r) = after_ws.strip_prefix("[ ]") {
        (false, r)
    } else if let Some(r) = after_ws
        .strip_prefix("[x]")
        .or_else(|| after_ws.strip_prefix("[X]"))
    {
        (true, r)
    } else {
        bail!("line does not contain a Markdown task checkbox");
    };

    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        bail!("invalid checkbox syntax on task line");
    }

    if let Some(expected) = expected_checked {
        if currently_checked != expected {
            bail!(
                "task state changed on disk (expected {}, found {})",
                if expected { "checked" } else { "unchecked" },
                if currently_checked {
                    "checked"
                } else {
                    "unchecked"
                }
            );
        }
    }

    let next_checked = !currently_checked;
    let next_box = if next_checked { "[x]" } else { "[ ]" };
    let updated = format!("{indent}{bullet}{ws_after_bullet}{next_box}{rest}{ending}");
    Ok((updated, next_checked))
}

/// Atomically toggles a Markdown checkbox on 1-based `line_number` in `path`.
///
/// Returns the new checked state (`true` if now checked, `false` if now open).
pub fn toggle_task_in_file(
    path: &Path,
    line_number: usize,
    expected_checked: Option<bool>,
) -> Result<bool> {
    if line_number == 0 {
        bail!("line number must be >= 1");
    }

    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut lines = split_lines_preserving_endings(&content);
    let idx = line_number - 1;
    if idx >= lines.len() {
        bail!(
            "line {} out of range for {} ({} lines)",
            line_number,
            path.display(),
            lines.len()
        );
    }

    let (updated_line, next_checked) = toggle_task_line(lines[idx], expected_checked)
        .with_context(|| format!("cannot toggle {}:{}", path.display(), line_number))?;

    let mut new_content = String::with_capacity(content.len() + 4);
    for (i, line) in lines.drain(..).enumerate() {
        if i == idx {
            new_content.push_str(&updated_line);
        } else {
            new_content.push_str(line);
        }
    }

    atomic_write(path, new_content.as_bytes())?;
    Ok(next_checked)
}

/// Creates a new Markdown note safely inside `root`, returning its path.
///
/// Refuses path traversal (`..` or rooted segments) and refuses to overwrite an
/// existing file.
pub fn create_note(
    root: &Path,
    title_or_path: &str,
    folder: Option<&str>,
    tags: &[String],
) -> Result<PathBuf> {
    let raw = title_or_path.trim();
    if raw.is_empty() {
        bail!("note title or path cannot be empty");
    }

    let mut rel_path = PathBuf::new();
    if let Some(dir) = folder {
        let trimmed_dir = dir.trim();
        if !trimmed_dir.is_empty() {
            validate_safe_relative(Path::new(trimmed_dir))?;
            rel_path.push(trimmed_dir);
        }
    }

    let candidate = Path::new(raw);
    if candidate.components().count() > 1 {
        validate_safe_relative(candidate)?;
        let mut with_ext = candidate.to_path_buf();
        if with_ext.extension().is_none() {
            with_ext.set_extension("md");
        }
        rel_path.push(with_ext);
    } else {
        let stem = raw
            .strip_suffix(".md")
            .or_else(|| raw.strip_suffix(".markdown"))
            .unwrap_or(raw);
        let slug = slugify_filename(stem);
        rel_path.push(format!("{slug}.md"));
    }

    let target = root.join(&rel_path);
    if target.exists() {
        bail!("note already exists: {}", target.display());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    let display_title = candidate
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(raw);

    let normalized_tags: Vec<String> = tags.iter().filter_map(|t| normalize_tag(t)).collect();
    let mut content = String::new();
    if !normalized_tags.is_empty() {
        content.push_str("---\n");
        content.push_str(&format!("title: \"{}\"\n", escape_yaml_str(display_title)));
        content.push_str("tags:\n");
        for tag in &normalized_tags {
            content.push_str(&format!("  - {tag}\n"));
        }
        content.push_str("---\n\n");
    }
    content.push_str(&format!("# {display_title}\n\n"));

    let parent = target
        .parent()
        .context("target note path has no parent directory")?;
    let mut temp = NamedTempFile::new_in(parent)
        .with_context(|| format!("failed to create temp file in {}", parent.display()))?;
    temp.write_all(content.as_bytes())?;
    temp.flush()?;
    temp.persist_noclobber(&target)
        .map_err(|e| e.error)
        .with_context(|| format!("failed to create note {}", target.display()))?;

    Ok(target)
}

/// Appends `- [ ] <task_text>` to the end of an existing note and returns the
/// 1-based line number of the newly added task.
pub fn append_task_to_note(path: &Path, task_text: &str) -> Result<usize> {
    let trimmed = task_text.trim();
    if trimmed.is_empty() {
        bail!("task text cannot be empty");
    }

    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let line_ending = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };

    let mut updated = content.clone();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push_str(line_ending);
    }
    updated.push_str(&format!("- [ ] {trimmed}{line_ending}"));

    atomic_write(path, updated.as_bytes())?;
    let line_number = updated.lines().count();
    Ok(line_number)
}

/// Resolves the user's preferred external editor command (`VISUAL`, then `EDITOR`,
/// then platform default).
pub fn resolve_editor() -> (String, Vec<String>) {
    for var in ["VISUAL", "EDITOR"] {
        if let Ok(val) = std::env::var(var) {
            let parts: Vec<String> = val.split_whitespace().map(str::to_string).collect();
            if let Some((cmd, args)) = parts.split_first() {
                if !cmd.is_empty() {
                    return (cmd.clone(), args.to_vec());
                }
            }
        }
    }

    if cfg!(windows) {
        ("notepad".to_string(), Vec::new())
    } else {
        ("vi".to_string(), Vec::new())
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("target file path has no parent directory")?;
    let mut temp = NamedTempFile::new_in(parent)
        .with_context(|| format!("failed to create temp file in {}", parent.display()))?;
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.persist(path)
        .map_err(|e| e.error)
        .with_context(|| format!("failed to persist {}", path.display()))?;
    Ok(())
}

fn validate_safe_relative(path: &Path) -> Result<()> {
    if path.is_absolute() {
        bail!("path must be relative to vault root: {}", path.display());
    }
    for comp in path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("unsafe path component in {}", path.display());
            }
        }
    }
    Ok(())
}

fn slugify_filename(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if matches!(ch, ' ' | '-' | '_' | '.') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed
    }
}

fn escape_yaml_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn toggles_crlf_and_lf_preserving_markers() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("tasks.md");
        fs::write(&file, "# Tasks\r\n  * [ ] First task\r\n- [x] Done\n").unwrap();

        let next = toggle_task_in_file(&file, 2, Some(false)).unwrap();
        assert!(next);
        let updated = fs::read_to_string(&file).unwrap();
        assert_eq!(updated, "# Tasks\r\n  * [x] First task\r\n- [x] Done\n");

        // Mismatched expected state must error without mutating file.
        assert!(toggle_task_in_file(&file, 2, Some(false)).is_err());

        let next2 = toggle_task_in_file(&file, 3, Some(true)).unwrap();
        assert!(!next2);
        let updated2 = fs::read_to_string(&file).unwrap();
        assert_eq!(updated2, "# Tasks\r\n  * [x] First task\r\n- [ ] Done\n");
    }

    #[test]
    fn creates_note_safely_and_blocks_traversal() {
        let dir = TempDir::new().unwrap();
        assert!(create_note(dir.path(), "../escape.md", None, &[]).is_err());
        assert!(create_note(dir.path(), "ok", Some("../bad"), &[]).is_err());

        let created = create_note(
            dir.path(),
            "Weekly Sync",
            Some("work"),
            &["#Meeting".to_string(), "rust".to_string()],
        )
        .unwrap();
        assert!(created.ends_with(Path::new("work").join("weekly-sync.md")));
        let body = fs::read_to_string(&created).unwrap();
        assert!(body.contains("title: \"Weekly Sync\""));
        assert!(body.contains("  - meeting"));
        assert!(body.contains("# Weekly Sync"));

        // Duplicate creation must fail.
        assert!(create_note(dir.path(), "Weekly Sync", Some("work"), &[]).is_err());
    }

    #[test]
    fn appends_task_with_existing_line_ending() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("note.md");
        fs::write(&file, "# Note\r\nHello").unwrap();

        let line = append_task_to_note(&file, "Buy milk #errands").unwrap();
        assert_eq!(line, 3);
        let content = fs::read_to_string(&file).unwrap();
        assert_eq!(content, "# Note\r\nHello\r\n- [ ] Buy milk #errands\r\n");
    }
}
