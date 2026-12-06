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
| `Ctrl+S` (`Cmd+S` on macOS) | Configure cloud sync |
| `Ctrl+D` (`Cmd+D` on macOS) | Remove cloud sync |
| `Delete` (`Cmd+Delete` on macOS) | Move to trash / delete forever |
| `P` | Toggle pin (star) |
| `↑` / `↓` | Navigate notes list |
| `Enter` | Focus title for editing |
| `Escape` | Focus search |

All other actions use the mouse. Changes auto-save as you type.

## Features

- **Pinned notes** — Press `P` or click the ★ button to pin/unpin. Pinned notes stay at the top of the list with a gold star indicator.
- **Keyboard navigation** — Full list navigation with arrow keys, Enter to edit, Escape to return to search.
- **Real-time clock** — Shows current time and date in the sidebar.
- **Word/character count** — Stats panel shows note statistics.

## Cloud Sync (GitHub Gists)

Secure, encrypted synchronization across devices using GitHub Gists as the backend.

### Security Features

- **End-to-end encryption** — Your GitHub token is encrypted with AES-256-GCM before being stored on disk
- **OS keyring integration** — The encryption master key is stored in your system's credential manager (Windows Credential Manager, macOS Keychain, Linux Secret Service), never in plain text
- **Token validation** — Tokens are validated against GitHub API before saving
- **No token leakage** — Token never appears in logs, error messages, or UI after setup
- **Fine-grained PAT support** — Supports both classic (`ghp_...`) and fine-grained (`github_pat_...`) tokens; fine-grained tokens are recommended for better security
- **Secure memory handling** — Sensitive data is zeroed from memory on drop using `zeroize`

### Setup

1. Press `Ctrl+S` (or click ☁ button) to open sync configuration
2. Create a GitHub Personal Access Token:
   - **Classic**: Go to [GitHub Settings → Tokens (classic)](https://github.com/settings/tokens) → "Generate new token (classic)" → select `gist` scope
   - **Fine-grained (recommended)**: Go to [GitHub Settings → Fine-grained tokens](https://github.com/settings/personal-access-tokens) → "Generate new token" → select "Gists" permission (read/write)
3. Paste the token in the dialog and click "guardar"
4. A private gist will be created automatically for your notes

### Sync Behavior

- **Automatic push** — Changes are pushed to the gist ~2 seconds after editing stops
- **Automatic pull** — On startup, pulls latest changes and merges intelligently
- **Conflict resolution** — If the same note is edited on two devices, both versions are preserved with a `[CONFLICT]` prefix
- **Trash sync** — Deleted notes in trash are also synced
- **Status indicator** — Top bar shows sync status: ☁ (synced), ⟳ (syncing), ⚠ (conflict), ✗ (error)

### Remove Sync

Press `Ctrl+D` to completely remove sync configuration:
- Deletes encrypted token from disk
- Removes master key from system keyring
- Clears local sync state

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

Sync configuration (encrypted):
- `sync.enc` — encrypted sync data (token + gist ID)
- Master key stored in OS keyring under service `gpui-notes`, account `sync-token`

| OS | Keyring Path |
|----|--------------|
| Linux | `~/.local/share/keyrings/` (via Secret Service) |
| macOS | `~/Library/Keychains/` (Keychain) |
| Windows | Credential Manager |

## License

JetBrains Mono font is licensed under SIL Open Font License 1.1 (see `assets/OFL.txt`).