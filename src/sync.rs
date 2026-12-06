use crate::{Note, Trashed, secure_storage};
use reqwest::Client;
use serde::{Deserialize, Serialize};

const GIST_API: &str = "https://api.github.com/gists";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncConfig {
    pub gist_id: Option<String>,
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

#[derive(Serialize, Deserialize)]
struct GistFile {
    content: String,
}

#[derive(Serialize, Deserialize)]
struct GistRequest {
    description: String,
    public: bool,
    files: std::collections::HashMap<String, GistFile>,
}

#[derive(Deserialize)]
struct GistResponse {
    files: std::collections::HashMap<String, GistFile>,
}

pub async fn load_config() -> Result<Option<SyncConfig>, String> {
    let token = secure_storage::load_token()?;
    if token.is_none() {
        return Ok(None);
    }
    Ok(Some(SyncConfig { gist_id: None }))
}

pub async fn save_config(_config: &SyncConfig) -> Result<(), String> {
    Ok(())
}

pub async fn save_config_with_token(_config: &SyncConfig, token: &str) -> Result<(), String> {
    secure_storage::store_token(token)
}

pub fn delete_config() -> Result<(), String> {
    secure_storage::delete_token()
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

pub async fn push_to_gist(config: &SyncConfig, data: &CloudData, token: &str) -> Result<(), String> {
    let gist_id = config
        .gist_id
        .as_ref()
        .ok_or("No gist ID configured")?;
    let mut files = std::collections::HashMap::new();
    let content = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    files.insert(
        "notes.json".to_string(),
        GistFile { content },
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

pub async fn pull_from_gist(config: &SyncConfig, token: &str) -> Result<CloudData, String> {
    let gist_id = config
        .gist_id
        .as_ref()
        .ok_or("No gist ID configured")?;
    let url = format!("{}/{}", GIST_API, gist_id);
    let resp = gist_request(reqwest::Method::GET, &url, token, None).await?;
    let gist: GistResponse = resp.json().await.map_err(|e| e.to_string())?;
    let content = gist
        .files
        .get("notes.json")
        .ok_or("notes.json not found in gist")?
        .content
        .clone();
    let mut data: CloudData = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    if data.version == 0 {
        data.version = 1;
    }
    Ok(data)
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
}