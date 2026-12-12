use crate::error::AppError;
use crate::text;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn ui_path(&self) -> PathBuf {
        self.dir.join("ui-state.json")
    }

    pub fn load_config(&self) -> Value {
        read_json(&self.config_path())
    }

    pub fn save_config(&self, value: &Value) -> Result<(), AppError> {
        write_json(&self.config_path(), value)
    }

    pub fn load_ui(&self) -> Value {
        read_json(&self.ui_path())
    }

    pub fn save_ui(&self, value: &Value) -> Result<(), AppError> {
        write_json(&self.ui_path(), value)
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = env_dir("APPDATA") {
        return dir.join("OdGit");
    }
    if let Some(dir) = env_dir("HOME") {
        return dir.join(".config").join("OdGit");
    }
    PathBuf::from("OdGit")
}

pub fn local_data_dir() -> PathBuf {
    if let Some(dir) = env_dir("LOCALAPPDATA") {
        return dir.join("OdGit");
    }
    if let Some(dir) = env_dir("APPDATA") {
        return dir.join("OdGit");
    }
    if let Some(dir) = env_dir("HOME") {
        return dir.join(".local").join("share").join("OdGit");
    }
    PathBuf::from("OdGit")
}

pub fn read_share_root(doc: &Value) -> String {
    let Some(obj) = doc.as_object() else {
        return String::new();
    };
    str_field(obj, &["shareRoot", "share_root"])
}

pub fn read_added(doc: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let Some(obj) = doc.as_object() else {
        return out;
    };
    for key in ["addedLocals", "added_locals"] {
        let Some(arr) = obj.get(key).and_then(|v| v.as_array()) else {
            continue;
        };
        for item in arr {
            if let Some(path) = item.as_str() {
                let path = path.trim();
                if !path.is_empty() && !out.iter().any(|have: &String| have == path) {
                    out.push(path.to_string());
                }
            }
        }
    }
    out
}

pub fn read_projects(doc: &Value) -> Vec<SavedProject> {
    let Some(arr) = doc.get("projects").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter().filter_map(project_from_value).collect()
}

pub fn read_marker(local: &Path) -> Option<SavedProject> {
    let text = fs::read_to_string(local.join(".od-git.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let obj = value.as_object()?;
    let remote = str_field(obj, &["remotePath", "remote_path"]);
    if remote.is_empty() {
        return None;
    }
    let local_path = local.to_string_lossy().to_string();
    let id = {
        let found = str_field(obj, &["projectId", "project_id"]);
        if found.is_empty() {
            fallback_id(&local_path)
        } else {
            found
        }
    };
    let visible = str_field(obj, &["visibleBranch", "visible_branch"]);
    Some(SavedProject {
        project_id: id,
        name: str_field(obj, &["name"]),
        local_path,
        remote_path: remote,
        visible_branch: if visible.is_empty() {
            "main".into()
        } else {
            visible
        },
        user_branch: str_field(obj, &["userBranch", "user_branch"]),
        display_name: str_field(obj, &["displayName", "display_name"]),
    })
}

pub fn team_root(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    let obj = value.as_object()?;
    let root = str_field(obj, &["shareRoot", "share_root"]);
    if root.is_empty() {
        None
    } else {
        Some(root)
    }
}

pub fn ui_slot(doc: &Value, group: &str, id: &str) -> String {
    doc.get(group)
        .and_then(|v| v.get(id))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

pub fn set_ui_slot(
    store: &Store,
    group: &str,
    id: &str,
    value: Option<&str>,
) -> Result<(), AppError> {
    let mut doc = store.load_ui();
    if !doc.is_object() {
        doc = Value::Object(Map::new());
    }
    let obj = doc
        .as_object_mut()
        .ok_or_else(|| AppError::new(text::NOT_THIS_TIME))?;
    let entry = obj
        .entry(group.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    let map = entry
        .as_object_mut()
        .ok_or_else(|| AppError::new(text::NOT_THIS_TIME))?;
    match value {
        Some(text) => {
            map.insert(id.to_string(), Value::String(text.to_string()));
        }
        None => {
            map.remove(id);
        }
    }
    store.save_ui(&doc)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedProject {
    pub project_id: String,
    pub name: String,
    pub local_path: String,
    pub remote_path: String,
    pub visible_branch: String,
    pub user_branch: String,
    pub display_name: String,
}

fn project_from_value(value: &Value) -> Option<SavedProject> {
    let obj = value.as_object()?;
    let local = str_field(obj, &["localPath", "local_path"]);
    let remote = str_field(obj, &["remotePath", "remote_path"]);
    if local.is_empty() || remote.is_empty() {
        return None;
    }
    let found = str_field(obj, &["projectId", "project_id"]);
    let id = if found.is_empty() {
        fallback_id(&local)
    } else {
        found
    };
    let visible = str_field(obj, &["visibleBranch", "visible_branch"]);
    Some(SavedProject {
        project_id: id,
        name: str_field(obj, &["name"]),
        local_path: local,
        remote_path: remote,
        visible_branch: if visible.is_empty() {
            "main".into()
        } else {
            visible
        },
        user_branch: str_field(obj, &["userBranch", "user_branch"]),
        display_name: str_field(obj, &["displayName", "display_name"]),
    })
}

fn str_field(obj: &Map<String, Value>, names: &[&str]) -> String {
    for name in names {
        if let Some(value) = obj.get(*name).and_then(|v| v.as_str()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn fallback_id(local: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(local.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_json(path: &Path) -> Value {
    let Ok(text) = fs::read_to_string(path) else {
        return Value::Object(Map::new());
    };
    serde_json::from_str(&text).unwrap_or_else(|_| Value::Object(Map::new()))
}

fn write_json(path: &Path, value: &Value) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    }
    let body = serde_json::to_string_pretty(value)
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    fs::write(path, format!("{body}\n"))
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))
}

fn env_dir(key: &str) -> Option<PathBuf> {
    let value = std::env::var(key).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}
