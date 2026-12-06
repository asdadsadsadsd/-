# ~ (gpui-notes)

A notes app with native window, dark mode, and TUI-style interface built with [GPUI](https://www.gpui.rs) via `gpui-kit`.

## Requirements (Windows)

- Recent stable Rust (`rustup update`)
- Visual Studio Build Tools with **Desktop development with C++**

## Run

```powershell
cargo run --release
```

## Shortcuts

| Key | Action |
|-----|--------|
| `Ctrl+N` (`Cmd+N` on macOS) | New note |
| `Ctrl+F` (`Cmd+F` on macOS) | Focus search |
| `Ctrl+T` (`Cmd+T` on macOS) | Toggle trash |
| `Delete` (`Cmd+Delete` on macOS) | Move to trash / delete forever |
| `P` | Toggle pin (star) |
| `↑` / `↓` | Navigate notes list |
| `Enter` | Focus title for editing |
| `Escape` | Focus search |

All other actions use the mouse. Changes auto-save as you type.

## Features

- **Pinned notes** — Press `P` or click the ★ button to pin/unpin. Pinned notes stay at the top of the list with a gold star indicator.
- **Keyboard navigation** — Full list navigation with arrow keys, Enter to edit, Escape to return to search.

## Trash

- **Delete** (or `x borrar` button / `Delete` key) moves the note to trash — no confirmation, since it's recoverable.
- In trash: **Restore**, **Delete forever** (asks confirmation), and **Empty trash** (asks confirmation). Search also filters trash.
- Notes auto-purge after **30 days** (`TRASH_DAYS` constant in `main.rs`). Each trashed note shows days remaining.

## Data

Stored in `tui-notes` folder inside the system data directory:

- `notes.json` — active notes
- `trash.json` — trash (separate on purpose, so the TUI version doesn't see deleted notes)

| OS | Path |
|----|------|
| Linux | `~/.local/share/tui-notes/` |
| macOS | `~/Library/Application Support/tui-notes/` |
| Windows | `%APPDATA%\tui-notes\` |

## License

JetBrains Mono font is licensed under SIL Open Font License 1.1 (see `assets/OFL.txt`).