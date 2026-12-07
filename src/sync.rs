use crate::{Note, Trashed, crypto::EncryptedEnvelope};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zeroize::Zeroizing;

const GIST_API: &str = "https://api.github.com/gists";
const GIST_FILENAME: &str = "notes.json.enc";
const MAX_RESPONSE_SIZE: usize = 10_485_760;
const MAX_NOTES: usize = 20_000;
const MAX_NOTE_SIZE: usize = 1_048_576;
const MAX_PAYLOAD: usize = 10_485_760;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SyncConfig {
    pub gist_id: Option<String>,
}

impl SyncConfig {
    pub fn new() -> Self {
        Self {
            gist_id: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CloudData {
    pub notes: Vec<Note>,
    pub trash: Vec<Trashed>,
    pub version: u32,
    pub updated_at: String,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Conflict {
    pub local_note: Note,
    pub remote_note: Note,
}

/// Response from GET /gists (list endpoint)
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct GistListItem {
    id: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    files: HashMap<String, GistFileMeta>,
}

/// Minimal file metadata from list endpoint (no content field)
#[derive(Deserialize, Clone, Debug, Default)]
struct GistFileMeta {
    #[serde(default)]
    _raw_url: Option<String>,
    #[serde(default)]
    _size: Option<u64>,
}

/// Response from GET /gists/{id} (detail endpoint)
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct GistDetail {
    id: String,
    #[serde(default)]
    files: HashMap<String, GistFileDetail>,
}

/// File detail from detail endpoint (may have truncated content)
#[derive(Deserialize, Clone, Debug, Default)]
struct GistFileDetail {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    truncated: Option<bool>,
    #[serde(default)]
    raw_url: Option<String>,
}

/// Request body for creating/updating a gist
#[derive(Serialize, Debug)]
struct GistFile {
    content: String,
}

#[derive(Serialize, Debug)]
struct GistRequest {
    description: String,
    public: bool,
    files: HashMap<String, GistFile>,
}

/// Minimal response from create/update (only need the id)
#[derive(Deserialize, Debug)]
struct GistIdResponse {
    id: String,
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("gpui-notes/0.1.0")
        .build()
        .map_err(|e| e.to_string())
}

async fn gist_request(
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> Result<reqwest::Response, String> {
    let client = client()?;
    let mut req = client
        .request(method, url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github.v3+json");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status();
        return Err(match status.as_u16() {
            401 => "Authentication failed - token may be invalid or expired".to_string(),
            403 => "Access forbidden - token may lack required permissions".to_string(),
            404 => "Gist not found".to_string(),
            422 => "Validation failed - check token scopes".to_string(),
            _ => format!("GitHub API error: {}", status),
        });
    }
    Ok(resp)
}

/// Crea el gist de sincronización. Corre en el runtime de Tokio (ver `net.rs`).
pub async fn create_gist(data: &CloudData, token: &str, passphrase: &str) -> Result<String, String> {
    let data = data.clone();
    let token = Zeroizing::new(token.to_owned());
    let passphrase = Zeroizing::new(passphrase.to_owned());
    crate::net::run(async move { create_gist_impl(&data, &token, &passphrase).await }).await
}

async fn create_gist_impl(data: &CloudData, token: &str, passphrase: &str) -> Result<String, String> {
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    let envelope = EncryptedEnvelope::encrypt(json.as_bytes(), passphrase)?;

    let mut files = HashMap::new();
    files.insert(
        GIST_FILENAME.to_string(),
        GistFile {
            content: serde_json::to_string(&envelope).map_err(|e| e.to_string())?,
        },
    );

    let req = GistRequest {
        description: "gpui-notes sync".to_string(),
        public: false,
        files,
    };

    let resp = gist_request(
        reqwest::Method::POST,
        GIST_API,
        token,
        Some(serde_json::to_value(req).unwrap()),
    )
    .await?;

    let gist: GistIdResponse = resp.json().await.map_err(|e| e.to_string())?;
    Ok(gist.id)
}

/// Sube las notas al gist. Corre en el runtime de Tokio (ver `net.rs`).
pub async fn push_to_gist(config: &SyncConfig, data: &CloudData, token: &str, passphrase: &str) -> Result<(), String> {
    let config = config.clone();
    let data = data.clone();
    let token = Zeroizing::new(token.to_owned());
    let passphrase = Zeroizing::new(passphrase.to_owned());
    crate::net::run(async move { push_to_gist_impl(&config, &data, &token, &passphrase).await }).await
}

async fn push_to_gist_impl(config: &SyncConfig, data: &CloudData, token: &str, passphrase: &str) -> Result<(), String> {
    let gist_id = config.gist_id.as_ref().ok_or("No gist ID configured")?;

    validate_gist_id(gist_id)?;

    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    let envelope = EncryptedEnvelope::encrypt(json.as_bytes(), passphrase)?;

    let mut files = HashMap::new();
    files.insert(
        GIST_FILENAME.to_string(),
        GistFile {
            content: serde_json::to_string(&envelope).map_err(|e| e.to_string())?,
        },
    );

    let req = GistRequest {
        description: "gpui-notes sync".to_string(),
        public: false,
        files,
    };

    let url = format!("{}/{}", GIST_API, gist_id);
    gist_request(
        reqwest::Method::PATCH,
        &url,
        token,
        Some(serde_json::to_value(req).unwrap()),
    )
    .await?;

    Ok(())
}

/// Busca el gist de sincronización. Corre en el runtime de Tokio (ver `net.rs`).
pub async fn find_existing_gist(token: &str) -> Result<Option<String>, String> {
    let token = Zeroizing::new(token.to_owned());
    crate::net::run(async move { find_existing_gist_impl(&token).await }).await
}

async fn find_existing_gist_impl(token: &str) -> Result<Option<String>, String> {
    let client = client()?;
    let mut page = 1;
    const PER_PAGE: u32 = 100;
    const MAX_PAGES: u32 = 5;

    while page <= MAX_PAGES {
        let url = format!("{}?per_page={}&page={}", GIST_API, PER_PAGE, page);
        let resp = client
            .get(&url)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github.v3+json")
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !resp.status().is_success() {
            let status = resp.status();
            return Err(match status.as_u16() {
                401 => "Authentication failed - token may be invalid or expired".to_string(),
                403 => "Access forbidden - token may lack required permissions".to_string(),
                _ => format!("GitHub API error: {}", status),
            });
        }

        let gists: Vec<GistListItem> = resp.json().await.map_err(|e| e.to_string())?;

        if let Some(gist_id) = select_sync_gist(&gists) {
            return Ok(Some(gist_id));
        }

        if gists.len() < PER_PAGE as usize {
            break;
        }
        page += 1;
    }

    Ok(None)
}

fn select_sync_gist(gists: &[GistListItem]) -> Option<String> {
    for gist in gists {
        if gist.description.as_deref() == Some("gpui-notes sync") && gist.files.contains_key(GIST_FILENAME) {
            return Some(gist.id.clone());
        }
    }
    None
}

fn validate_gist_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("Gist ID cannot be empty".to_string());
    }
    if id.len() < 20 || id.len() > 40 {
        return Err("Gist ID length invalid".to_string());
    }
    for c in id.chars() {
        if !c.is_ascii_hexdigit() || c.is_ascii_uppercase() {
            return Err("Gist ID must be lowercase hexadecimal".to_string());
        }
    }
    Ok(())
}

/// Determines if a file detail needs to be downloaded from raw_url
fn needs_raw_download(detail: &GistFileDetail) -> bool {
    detail.truncated == Some(true) || detail.content.is_none()
}

/// Descarga y descifra las notas del gist. Corre en el runtime de Tokio (ver `net.rs`).
pub async fn pull_from_gist(config: &SyncConfig, token: &str, passphrase: &str) -> Result<CloudData, String> {
    let config = config.clone();
    let token = Zeroizing::new(token.to_owned());
    let passphrase = Zeroizing::new(passphrase.to_owned());
    crate::net::run(async move { pull_from_gist_impl(&config, &token, &passphrase).await }).await
}

async fn pull_from_gist_impl(config: &SyncConfig, token: &str, passphrase: &str) -> Result<CloudData, String> {
    let gist_id = config.gist_id.as_ref().ok_or("No gist ID configured")?;

    validate_gist_id(gist_id)?;

    let url = format!("{}/{}", GIST_API, gist_id);
    let resp = gist_request(reqwest::Method::GET, &url, token, None).await?;

    let body = resp.bytes().await.map_err(|e| e.to_string())?;
    if body.len() > MAX_RESPONSE_SIZE {
        return Err(format!("Response too large: {} bytes (max {})", body.len(), MAX_RESPONSE_SIZE));
    }

    let gist: GistDetail = serde_json::from_slice(&body).map_err(|e| e.to_string())?;

    let file_detail = gist
        .files
        .get(GIST_FILENAME)
        .ok_or("notes.json.enc not found in gist")?;

    // If content is truncated or missing, download from raw_url
    let content = if needs_raw_download(file_detail) {
        let raw_url = file_detail.raw_url.as_ref().ok_or("truncated file missing raw_url")?;

        // Security: only allow gist.githubusercontent.com
        if !raw_url.starts_with("https://gist.githubusercontent.com/") {
            return Err(format!("raw_url host not allowed: {}", raw_url));
        }

        let client = client()?;
        let raw_resp = client
            .get(raw_url)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github.v3+json")
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !raw_resp.status().is_success() {
            return Err(format!("Failed to download raw content: {}", raw_resp.status()));
        }

        let raw_bytes = raw_resp.bytes().await.map_err(|e| e.to_string())?;
        if raw_bytes.len() > MAX_RESPONSE_SIZE {
            return Err(format!("Raw content too large: {} bytes (max {})", raw_bytes.len(), MAX_RESPONSE_SIZE));
        }

        String::from_utf8(raw_bytes.to_vec()).map_err(|e| e.to_string())?
    } else {
        file_detail.content.clone().ok_or("file content is missing")?
    };

    let envelope: EncryptedEnvelope = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    let decrypted = envelope.decrypt(passphrase)?;

    if decrypted.len() > MAX_PAYLOAD {
        return Err(format!("Decrypted data too large: {} bytes (max {})", decrypted.len(), MAX_PAYLOAD));
    }

    let mut data: CloudData = serde_json::from_slice(&decrypted).map_err(|e| e.to_string())?;

    if data.notes.len() > MAX_NOTES {
        return Err(format!("Too many notes: {} (max {})", data.notes.len(), MAX_NOTES));
    }

    for note in &data.notes {
        let note_size = serde_json::to_string(note).map_err(|e| e.to_string())?.len();
        if note_size > MAX_NOTE_SIZE {
            return Err(format!("Note {} exceeds maximum size", note.id));
        }
    }

    if data.version == 0 {
        data.version = 1;
    }

    Ok(data)
}

/// Pure merge function for push - takes local and remote, returns merged CloudData
/// This is separate from the UI merge to allow testing
#[allow(dead_code)]
pub fn merge_for_push(
    local: CloudData,
    remote: CloudData,
    next_id: &mut dyn FnMut() -> u64,
) -> (CloudData, Vec<Conflict>) {
    merge(local, remote, next_id)
}

pub fn merge(
    local: CloudData,
    remote: CloudData,
    next_id: &mut dyn FnMut() -> u64,
) -> (CloudData, Vec<Conflict>) {
    let mut merged_notes = local.notes;
    let mut merged_trash = local.trash;
    let mut conflicts = Vec::new();

    for remote_note in remote.notes {
        match merged_notes.iter_mut().find(|n| n.id == remote_note.id) {
            Some(local_note) => {
                if local_note.updated == remote_note.updated {
                    if local_note.title != remote_note.title || local_note.body != remote_note.body {
                        conflicts.push(Conflict {
                            local_note: local_note.clone(),
                            remote_note: remote_note.clone(),
                        });
                        let conflict_note = Note {
                            id: next_id(),
                            title: format!("[CONFLICT] {}", local_note.title),
                            body: format!(
                                "LOCAL (updated {}):\n{}\n---\nREMOTE (updated {}):\n{}",
                                crate::fmt_date(local_note.updated),
                                local_note.body,
                                crate::fmt_date(remote_note.updated),
                                remote_note.body
                            ),
                            updated: crate::now(),
                            pinned: false,
                        };
                        merged_notes.push(conflict_note);
                    }
                } else if remote_note.updated > local_note.updated {
                    *local_note = remote_note;
                } else if local_note.title != remote_note.title || local_note.body != remote_note.body {
                    conflicts.push(Conflict {
                        local_note: local_note.clone(),
                        remote_note: remote_note.clone(),
                    });
                    let conflict_note = Note {
                        id: next_id(),
                        title: format!("[CONFLICT] {}", local_note.title),
                        body: format!(
                            "LOCAL (updated {}):\n{}\n---\nREMOTE (updated {}):\n{}",
                            crate::fmt_date(local_note.updated),
                            local_note.body,
                            crate::fmt_date(remote_note.updated),
                            remote_note.body
                        ),
                        updated: crate::now(),
                        pinned: false,
                    };
                    merged_notes.push(conflict_note);
                }
            }
            None => {
                merged_notes.push(remote_note);
            }
        }
    }

    for remote_trashed in remote.trash {
        match merged_trash.iter_mut().find(|t| t.note.id == remote_trashed.note.id) {
            Some(local_trashed) => {
                if local_trashed.deleted_at != remote_trashed.deleted_at
                    || local_trashed.note.updated != remote_trashed.note.updated
                {
                    let conflict_trashed = Trashed {
                        note: Note {
                            id: next_id(),
                            title: format!("[CONFLICT] {}", remote_trashed.note.title),
                            body: format!(
                                "LOCAL (deleted {}):\n{}\n---\nREMOTE (deleted {}):\n{}",
                                crate::fmt_date(local_trashed.deleted_at),
                                local_trashed.note.body,
                                crate::fmt_date(remote_trashed.deleted_at),
                                remote_trashed.note.body
                            ),
                            updated: remote_trashed.note.updated,
                            pinned: false,
                        },
                        deleted_at: crate::now(),
                    };
                    merged_trash.push(conflict_trashed);
                } else if remote_trashed.deleted_at > local_trashed.deleted_at {
                    *local_trashed = remote_trashed;
                }
            }
            None => {
                merged_trash.push(remote_trashed);
            }
        }
    }

    let merged_updated = if remote.updated_at > local.updated_at {
        remote.updated_at
    } else {
        local.updated_at
    };

    (
        CloudData {
            notes: merged_notes,
            trash: merged_trash,
            version: std::cmp::max(local.version, remote.version) + 1,
            updated_at: merged_updated,
        },
        conflicts,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_note(id: u64, title: &str, updated: i64) -> Note {
        Note {
            id,
            title: title.to_string(),
            body: "body".to_string(),
            updated,
            pinned: false,
        }
    }

    fn make_trashed(note: Note, deleted_at: i64) -> Trashed {
        Trashed { note, deleted_at }
    }

    #[test]
    fn test_merge_no_conflict() {
        let mut next_id = 100;
        let local = CloudData {
            notes: vec![make_note(1, "A", 100)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let remote = CloudData {
            notes: vec![make_note(2, "B", 200)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let (merged, conflicts) = merge(local, remote, &mut || { next_id += 1; next_id });
        assert_eq!(merged.notes.len(), 2);
        assert!(conflicts.is_empty());
    }

    #[test]
    fn test_merge_remote_newer() {
        let mut next_id = 100;
        let local = CloudData {
            notes: vec![make_note(1, "A", 100)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let remote = CloudData {
            notes: vec![make_note(1, "A Updated", 200)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let (merged, conflicts) = merge(local, remote, &mut || { next_id += 1; next_id });
        assert_eq!(merged.notes.len(), 1);
        assert_eq!(merged.notes[0].title, "A Updated");
        assert!(conflicts.is_empty());
    }

    #[test]
    fn test_merge_conflict() {
        let mut next_id = 100;
        let local = CloudData {
            notes: vec![make_note(1, "A", 200)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let remote = CloudData {
            notes: vec![make_note(1, "B", 200)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let (merged, conflicts) = merge(local, remote, &mut || { next_id += 1; next_id });
        assert_eq!(merged.notes.len(), 2);
        assert_eq!(conflicts.len(), 1);
        assert!(merged.notes.iter().any(|n| n.title.starts_with("[CONFLICT]")));
    }

    #[test]
    fn test_select_sync_gist_exact_match() {
        let gists = vec![
            GistListItem {
                id: "abc123".to_string(),
                description: Some("other".to_string()),
                files: HashMap::new(),
            },
            GistListItem {
                id: "def456".to_string(),
                description: Some("gpui-notes sync".to_string()),
                files: {
                    let mut m = HashMap::new();
                    m.insert("notes.json.enc".to_string(), GistFileMeta { _raw_url: None, _size: None });
                    m
                },
            },
        ];
        let result = select_sync_gist(&gists);
        assert_eq!(result, Some("def456".to_string()));
    }

    #[test]
    fn test_select_sync_gist_null_description() {
        let gists = vec![
            GistListItem {
                id: "abc123".to_string(),
                description: None,
                files: {
                    let mut m = HashMap::new();
                    m.insert("notes.json.enc".to_string(), GistFileMeta { _raw_url: None, _size: None });
                    m
                },
            },
        ];
        let result = select_sync_gist(&gists);
        assert_eq!(result, None);
    }

    #[test]
    fn test_select_sync_gist_no_file() {
        let gists = vec![
            GistListItem {
                id: "abc123".to_string(),
                description: Some("gpui-notes sync".to_string()),
                files: HashMap::new(),
            },
        ];
        let result = select_sync_gist(&gists);
        assert_eq!(result, None);
    }

    #[test]
    fn test_select_sync_gist_no_match() {
        let gists = vec![
            GistListItem {
                id: "abc123".to_string(),
                description: Some("other".to_string()),
                files: {
                    let mut m = HashMap::new();
                    m.insert("notes.json.enc".to_string(), GistFileMeta { _raw_url: None, _size: None });
                    m
                },
            },
        ];
        let result = select_sync_gist(&gists);
        assert_eq!(result, None);
    }

    #[test]
    fn test_needs_raw_download_truncated() {
        let detail = GistFileDetail {
            content: Some("partial".to_string()),
            truncated: Some(true),
            raw_url: Some("https://gist.githubusercontent.com/xxx".to_string()),
        };
        assert!(needs_raw_download(&detail));
    }

    #[test]
    fn test_needs_raw_download_no_content() {
        let detail = GistFileDetail {
            content: None,
            truncated: Some(false),
            raw_url: Some("https://gist.githubusercontent.com/xxx".to_string()),
        };
        assert!(needs_raw_download(&detail));
    }

    #[test]
    fn test_needs_raw_download_complete() {
        let detail = GistFileDetail {
            content: Some("complete".to_string()),
            truncated: Some(false),
            raw_url: None,
        };
        assert!(!needs_raw_download(&detail));
    }

    #[test]
    fn test_validate_gist_id_valid() {
        assert!(validate_gist_id("abcdef1234567890abcdef1234567890abcd").is_ok());
        assert!(validate_gist_id("0123456789abcdef0123456789abcdef01234567").is_ok());
    }

    #[test]
    fn test_validate_gist_id_invalid_empty() {
        assert!(validate_gist_id("").is_err());
    }

    #[test]
    fn test_validate_gist_id_invalid_uppercase() {
        assert!(validate_gist_id("ABCDEF1234567890ABCDEF1234567890ABCD").is_err());
    }

    #[test]
    fn test_validate_gist_id_invalid_special_chars() {
        assert!(validate_gist_id("../x").is_err());
        assert!(validate_gist_id("abc!@#").is_err());
    }

    #[test]
    fn test_validate_gist_id_invalid_length() {
        assert!(validate_gist_id("abc").is_err());
        assert!(validate_gist_id("0123456789abcdef0123456789abcdef012345678").is_err()); // 41 chars
    }

    #[test]
    fn test_gist_list_item_deserialization() {
        let json = r#"{
            "id": "abc123",
            "description": null,
            "files": {
                "notes.json.enc": {
                    "raw_url": "https://gist.githubusercontent.com/xxx",
                    "size": 123
                }
            }
        }"#;
        let item: GistListItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.id, "abc123");
        assert_eq!(item.description, None);
        assert!(item.files.contains_key("notes.json.enc"));
    }

    #[test]
    fn test_gist_detail_deserialization_full_content() {
        let json = r#"{
            "id": "abc123",
            "files": {
                "notes.json.enc": {
                    "content": "full content here",
                    "truncated": false,
                    "raw_url": "https://gist.githubusercontent.com/xxx"
                }
            }
        }"#;
        let detail: GistDetail = serde_json::from_str(json).unwrap();
        assert_eq!(detail.id, "abc123");
        let file = detail.files.get("notes.json.enc").unwrap();
        assert_eq!(file.content, Some("full content here".to_string()));
        assert_eq!(file.truncated, Some(false));
    }

    #[test]
    fn test_gist_detail_deserialization_truncated() {
        let json = r#"{
            "id": "abc123",
            "files": {
                "notes.json.enc": {
                    "content": "partial",
                    "truncated": true,
                    "raw_url": "https://gist.githubusercontent.com/xxx"
                }
            }
        }"#;
        let detail: GistDetail = serde_json::from_str(json).unwrap();
        let file = detail.files.get("notes.json.enc").unwrap();
        assert_eq!(file.content, Some("partial".to_string()));
        assert_eq!(file.truncated, Some(true));
        assert!(needs_raw_download(file));
    }

    #[test]
    fn test_merge_for_push() {
        let mut next_id = 100;
        let local = CloudData {
            notes: vec![make_note(1, "Local Note", 100)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let remote = CloudData {
            notes: vec![make_note(2, "Remote Note", 200)],
            trash: vec![],
            version: 1,
            updated_at: "2024-01-01T00:00:00Z".to_string(),
        };
        let (merged, conflicts) = merge_for_push(local, remote, &mut || { next_id += 1; next_id });
        assert_eq!(merged.notes.len(), 2);
        assert!(conflicts.is_empty());
        assert!(merged.notes.iter().any(|n| n.title == "Local Note"));
        assert!(merged.notes.iter().any(|n| n.title == "Remote Note"));
    }
}