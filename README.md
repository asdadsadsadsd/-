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

### Security Architecture

The sync system implements defense-in-depth with multiple security layers:

#### 1. Token Storage (OS Keyring Only)
- **GitHub Personal Access Token stored directly in system keyring** — Windows Credential Manager, macOS Keychain, Linux Secret Service
- **No token on disk** — The token never touches the filesystem, encrypted or otherwise
- **Token validation** — Tokens are verified against GitHub API before storage
- **Fine-grained PAT support** — Both classic (`ghp_...`) and fine-grained (`github_pat_...`) tokens supported; fine-grained recommended for least-privilege access

#### 2. Note Encryption (End-to-End)
- **Argon2id key derivation** — Passphrase → encryption key (m=65536, t=3, p=1, 32-byte output)
- **AES-256-GCM authenticated encryption** — Each sync payload encrypted with unique salt + nonce
- **Envelope format** — `kdf_salt | nonce | ciphertext` (base64 encoded) for cryptographic agility
- **Passphrase never leaves device** — Used only for local encryption/decryption, never transmitted
- **No recovery** — Lost passphrase = unrecoverable data (by design)

#### 3. Data Integrity & Limits
- **10 MB response limit** — Rejects oversized gist responses
- **20,000 notes max** — Prevents resource exhaustion
- **1 MB per note** — Individual note size limit
- **Files >1 MB** — Downloaded via `raw_url` from gist.githubusercontent.com (GitHub API truncates large files)
- **Versioned sync protocol** — Conflict detection with timestamp-based resolution

#### 4. Filesystem Hardening (Unix)
- **Config directory: 0700** — Owner-only access
- **Config file: 0600** — Owner read/write only
- Atomic writes via temporary files + rename

#### 5. Memory Safety
- **`SecretString` wrapper** — Implements `Zeroize` + `Drop` for automatic memory zeroing on release
- **No `Debug`/`Clone` on secrets** — Prevents accidental logging or duplication
- **`Arc<SecretString>`** — Shared ownership without cloning sensitive data
- **Note**: token and passphrase are kept in `SecretString` with cleanup on release; the UI input widget may leave transient copies in memory

### Setup

1. Press `Ctrl+S` (or click ☁ button) to open sync configuration
2. **Step 1 - Token**: Create a GitHub Personal Access Token:
   - **Classic**: [GitHub Settings → Tokens (classic)](https://github.com/settings/tokens) → "Generate new token (classic)" → select `gist` scope
   - **Fine-grained (recommended)**: [GitHub Settings → Fine-grained tokens](https://github.com/settings/personal-access-tokens) → "Generate new token" → select "Gists" permission (read/write)
3. Paste the token and click "siguiente"
4. **Step 2 - Passphrase**: Enter a strong passphrase (min 8 chars) to encrypt your notes
   - This passphrase derives the encryption key via Argon2id
   - **Never stored, never transmitted** — Write it down; no recovery exists
5. A private gist is created automatically for your encrypted notes

### Sync Behavior

- **Automatic push** — Changes pushed ~2 seconds after editing stops
- **Automatic pull** — On startup, pulls latest changes and merges intelligently
- **Conflict resolution** — If the same note is edited on two devices, both versions are preserved with a `[CONFLICT]` prefix
- **Trash sync** — Deleted notes in trash are also synced
- **Status indicator** — Top bar shows sync status: ☁ (synced), ⟳ (syncing), ⚠ (conflict), ✗ (error)

### Remove Sync

Press `Ctrl+D` to completely remove sync configuration:
- Deletes token from system keyring
- Removes local sync config (`sync.json`)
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

Sync configuration:
- `sync.json` — sync metadata (gist ID, passphrase hash) with 0600 permissions
- Token stored in OS keyring under service `gpui-notes`, account `sync-token`

| OS | Keyring Path |
|----|--------------|
| Linux | `~/.local/share/keyrings/` (via Secret Service) |
| macOS | `~/Library/Keychains/` (Keychain) |
| Windows | Credential Manager |

## Cryptographic Primitives

| Purpose | Algorithm | Parameters |
|---------|-----------|------------|
| KDF | Argon2id | m=65536, t=3, p=1, 32-byte output, 16-byte salt |
| Encryption | AES-256-GCM | 12-byte nonce, 16-byte tag |
| Encoding | Base64 (standard) | Envelope: `salt|nonce|ciphertext` |
| Passphrase hash (config) | Argon2id | Same as KDF, stored as PHC string |

## License

JetBrains Mono font is licensed under SIL Open Font License 1.1 (see `assets/OFL.txt`).