use std::collections::BTreeMap;

use anyhow::Result;
use clap::Parser;

use markdeck::cli::{Cli, Commands};
use markdeck::model::{TaskStatusFilter, VaultIndex};
use markdeck::ops::{append_task_to_note, create_note, toggle_task_in_file};
use markdeck::parser::normalize_tag;
use markdeck::search::{filter_notes, filter_tasks, search_matching_lines};
use markdeck::tui;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let vault_dir = cli.vault_dir();

    let Some(command) = cli.command else {
        return tui::run(&vault_dir);
    };

    let index = VaultIndex::build(&vault_dir)?;

    match command {
        Commands::Notes { tag, sort, json } => {
            let notes = filter_notes(&index, "", tag.as_deref(), sort.into());
            if json {
                println!("{}", serde_json::to_string_pretty(&notes)?);
            } else {
                for note in notes {
                    let tags_str = if note.tags.is_empty() {
                        String::new()
                    } else {
                        note.tags
                            .iter()
                            .map(|t| format!("#{t}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    println!(
                        "{}\t{}\t[{}/{} tasks]\t{}",
                        note.rel_path,
                        note.title,
                        note.open_tasks,
                        note.open_tasks + note.done_tasks,
                        tags_str
                    );
                }
            }
        }
        Commands::Tasks {
            open,
            done,
            tag,
            note,
            json,
        } => {
            let status = if open {
                TaskStatusFilter::Open
            } else if done {
                TaskStatusFilter::Done
            } else {
                TaskStatusFilter::All
            };
            let mut tasks = filter_tasks(&index, "", tag.as_deref(), status);
            if let Some(ref note_filter) = note {
                let needle = note_filter.to_ascii_lowercase();
                tasks.retain(|t| {
                    t.rel_path.to_ascii_lowercase().contains(&needle)
                        || t.note_title.to_ascii_lowercase().contains(&needle)
                });
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&tasks)?);
            } else {
                for task in tasks {
                    let mark = if task.checked { "x" } else { " " };
                    println!(
                        "[{}] {} ({}:{})",
                        mark, task.text, task.rel_path, task.line_number
                    );
                }
            }
        }
        Commands::Tags { json } => {
            if json {
                let map: BTreeMap<&String, usize> =
                    index.tag_counts.iter().map(|(k, &v)| (k, v)).collect();
                println!("{}", serde_json::to_string_pretty(&map)?);
            } else {
                for (tag, count) in &index.tag_counts {
                    println!("#{tag}\t{count}");
                }
            }
        }
        Commands::Search { query, tag, json } => {
            let joined = query.join(" ");
            let norm_tag = tag.as_deref().and_then(normalize_tag);
            let hits = search_matching_lines(&index, &joined, norm_tag.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else {
                for hit in hits {
                    println!("{}:{}: {}", hit.rel_path, hit.line_number, hit.line_text);
                }
            }
        }
        Commands::Toggle { file, line } => {
            let resolved = index.resolve_note_path(&file)?;
            let next_checked = toggle_task_in_file(&resolved, line, None)?;
            let state = if next_checked { "checked" } else { "open" };
            println!("Toggled {}:{} -> [{}]", resolved.display(), line, state);
        }
        Commands::New { title, folder, tag } => {
            let created = create_note(&index.root, &title, folder.as_deref(), &tag)?;
            println!("Created {}", created.display());
        }
        Commands::Add { file, text } => {
            let resolved = index.resolve_note_path(&file)?;
            let joined = text.join(" ");
            let line = append_task_to_note(&resolved, &joined)?;
            println!("Added task at {}:{}", resolved.display(), line);
        }
    }

    Ok(())
}
