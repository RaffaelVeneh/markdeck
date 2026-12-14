# MarkDeck (`mdk`)

**MarkDeck** (`mdk`) is a fast, keyboard-driven terminal UI (TUI) and query CLI for plain local Markdown (`.md`) files, written in Rust.

Your folder of `.md` files stays the single source of truth — no proprietary database, no cloud lock-in, and full compatibility with VS Code, Obsidian, Neovim, and Git.

---

## Features

- **Browse & preview notes**: Scan any vault or project folder (respecting `.gitignore` via `ignore`), sort by modified date, title, or path, and preview Markdown with styled headings, checkboxes, and code blocks.
- **Cross-file task aggregation**: Automatically collect `- [ ]` and `- [x]` checkboxes across all `.md` files (skipping fenced code blocks).
- **Safe atomic task toggling**: Press `Space` in Tasks view (or run `mdk toggle`) to flip `[ ]` ↔ `[x]` on the exact line on disk, preserving CRLF/LF line endings via atomic temp-file replacement.
- **Frontmatter & `#tag` indexing**: Reads YAML frontmatter (`title`, `tags`/`tag`) and inline `#tags` (ignoring URL fragments, numeric hashes like `#42`, and inline code spans).
- **Incremental search**: Press `/` to filter notes, tasks, or tags live with both text terms and `#tag` tokens.
- **`$EDITOR` integration & quick capture**: Press `e` to edit in `$VISUAL` / `$EDITOR`, `n` to create a new note, or `a` to quick-add a `- [ ]` task.
- **Live file watching**: Automatically reloads the in-memory index when `.md` files change outside the TUI.
- **Scriptable CLI subcommands**: Query notes, tasks, tags, and matching lines in plain text or `--json`.

---

## TUI Layout

```text
┌─────────────────────────────────────────────────────────────────────────┐
│ MarkDeck (mdk)  [1] Notes  [2] Tasks  [3] Tags  | 12 notes · 5/18 open │
├─────────────────────────┬───────────────────────────────────────────────┤
│ Notes / Filters / Tags  │ Note Preview / Task List / Matching Notes     │
│                         │                                               │
│ ▸ Q4 Roadmap [1 open]   │   1 │ ---                                     │
│   work/roadmap.md #work │   2 │ title: Q4 Roadmap                       │
│                         │   ...                                         │
├─────────────────────────┴───────────────────────────────────────────────┤
│ 1-3:views  Tab:pane  j/k:move  /:search  Space:toggle  e:edit  ?:help   │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## Keybindings

| Key | Action |
| --- | --- |
| `1` / `2` / `3` | Switch between **Notes**, **Tasks**, and **Tags** views |
| `Tab` | Switch focus between left and right panes |
| `j` / `k` / `↑` / `↓` | Move selection or scroll preview |
| `g` / `G` (`Home` / `End`) | Jump to top / bottom |
| `PgUp` / `PgDn` | Page up / down |
| `/` | Open incremental search bar (`Enter` applies, `Esc` clears) |
| `Space` | Toggle selected task (`- [ ]` ↔ `- [x]`) in Tasks view |
| `Enter` | Open note in `$EDITOR` (Notes), jump to task note (Tasks), or filter by tag (Tags) |
| `e` | Open selected note in `$VISUAL` / `$EDITOR` |
| `n` | Create a new Markdown note (supports `folder/Title #tag`) |
| `a` | Quick-add a `- [ ]` task to the selected note |
| `f` | Cycle task status filter (`open` → `all` → `done`) |
| `s` | Cycle note sort (`modified` → `title` → `path`) |
| `c` | Clear active search and tag filters |
| `r` | Reload vault index |
| `?` | Toggle keybindings help overlay |
| `q` / `Ctrl+C` | Quit |

---

## CLI Usage

Launch the interactive TUI:

```bash
mdk                  # current directory
mdk ~/notes          # specific vault path
mdk -d ~/notes       # via global --dir flag
```

Run scriptable queries and mutations:

```bash
mdk notes --sort modified --tag work
mdk notes --json

mdk tasks --open --tag rust
mdk tasks --done --note roadmap --json

mdk tags
mdk search "roadmap #cli" --json

mdk toggle work/roadmap.md 7
mdk new "Weekly Sync" --folder work --tag meeting
mdk add work/roadmap.md "Review PR #42"
```

---

## Installation

Build and install locally with Cargo:

```bash
git clone https://github.com/RaffaelVeneh/markdeck.git
cd markdeck
cargo install --path .
```

Ensure `~/.cargo/bin` (or `%USERPROFILE%\.cargo\bin` on Windows) is on your `PATH`, then run `mdk --help`.

---

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

## License

[MIT](LICENSE)
