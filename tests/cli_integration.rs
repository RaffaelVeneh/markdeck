use std::fs;
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

fn mdk_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mdk")
}

fn setup_vault() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("work")).unwrap();
    fs::write(
        dir.path().join("work/roadmap.md"),
        "---\ntitle: Q4 Roadmap\ntags: [work, rust]\n---\n\n# Q4 Roadmap\n\n- [ ] Build MarkDeck #cli\n- [x] Pick crate name\n\n```md\n- [ ] Ignore fenced task #ignored\n```\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("inbox.md"),
        "# Quick Inbox\n\n- [ ] Call Alex #personal\n",
    )
    .unwrap();
    dir
}

#[test]
fn cli_queries_and_mutations_work_end_to_end() {
    let vault = setup_vault();
    let root = vault.path();

    // 1. notes --json
    let notes_out = Command::new(mdk_bin())
        .args(["--dir", root.to_str().unwrap(), "notes", "--json"])
        .output()
        .unwrap();
    assert!(notes_out.status.success());
    let notes_json: Vec<Value> = serde_json::from_slice(&notes_out.stdout).unwrap();
    assert_eq!(notes_json.len(), 2);

    // 2. tasks --open --json
    let tasks_out = Command::new(mdk_bin())
        .args(["--dir", root.to_str().unwrap(), "tasks", "--open", "--json"])
        .output()
        .unwrap();
    assert!(tasks_out.status.success());
    let tasks_json: Vec<Value> = serde_json::from_slice(&tasks_out.stdout).unwrap();
    assert_eq!(tasks_json.len(), 2);

    // 3. tags --json (should not include #ignored from fenced block)
    let tags_out = Command::new(mdk_bin())
        .args(["--dir", root.to_str().unwrap(), "tags", "--json"])
        .output()
        .unwrap();
    assert!(tags_out.status.success());
    let tags_json: serde_json::Map<String, Value> =
        serde_json::from_slice(&tags_out.stdout).unwrap();
    assert!(tags_json.contains_key("cli"));
    assert!(tags_json.contains_key("work"));
    assert!(!tags_json.contains_key("ignored"));

    // 4. search
    let search_out = Command::new(mdk_bin())
        .args(["--dir", root.to_str().unwrap(), "search", "Alex", "--json"])
        .output()
        .unwrap();
    assert!(search_out.status.success());
    let hits: Vec<Value> = serde_json::from_slice(&search_out.stdout).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["rel_path"], "inbox.md");

    // 5. toggle
    let toggle_out = Command::new(mdk_bin())
        .args(["--dir", root.to_str().unwrap(), "toggle", "inbox.md", "3"])
        .output()
        .unwrap();
    assert!(toggle_out.status.success());
    let inbox_after = fs::read_to_string(root.join("inbox.md")).unwrap();
    assert!(inbox_after.contains("- [x] Call Alex #personal"));

    // 6. new
    let new_out = Command::new(mdk_bin())
        .args([
            "--dir",
            root.to_str().unwrap(),
            "new",
            "Release Checklist",
            "--folder",
            "work",
            "--tag",
            "release",
        ])
        .output()
        .unwrap();
    assert!(new_out.status.success());
    let created = root.join("work/release-checklist.md");
    assert!(created.exists());

    // 7. add
    let add_out = Command::new(mdk_bin())
        .args([
            "--dir",
            root.to_str().unwrap(),
            "add",
            "work/release-checklist.md",
            "Publish",
            "to",
            "GitHub",
        ])
        .output()
        .unwrap();
    assert!(add_out.status.success());
    let checklist = fs::read_to_string(&created).unwrap();
    assert!(checklist.contains("- [ ] Publish to GitHub"));
}
