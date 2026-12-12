use crate::error::AppError;
use crate::pathcanon::PathCanon;
use crate::text;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    pub version: u32,
    pub share_root: Option<String>,
    #[serde(default)]
    pub added_folders: Vec<String>,
    #[serde(default)]
    pub projects: Vec<ProjectRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub project_id: String,
    pub local_path: String,
    pub remote_path: String,
    pub visible_branch: String,
    pub user_branch: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamFile {
    pub version: u32,
    pub share_root: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarkerFile {
    pub project_id: String,
    pub remote_path: String,
    pub visible_branch: String,
    pub user_branch: String,
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            version: 1,
            share_root: None,
            added_folders: Vec::new(),
            projects: Vec::new(),
        }
    }
}

pub struct Store {
    pub path: PathBuf,
    pub data: ConfigFile,
}

impl Store {
    pub fn load(path: &Path) -> Result<Self, AppError> {
        if !path.exists() {
            return Ok(Self {
                path: path.to_path_buf(),
                data: ConfigFile::default(),
            });
        }
        let text = fs::read_to_string(path)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
        let data = serde_json::from_str(&text)
            .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
        Ok(Self {
            path: path.to_path_buf(),
            data,
        })
    }

    pub fn save(&self) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
        }
        write_json(&self.path, &self.data)
    }

    pub fn upsert_project(&mut self, record: ProjectRecord) {
        if let Some(found) = self.data.projects.iter_mut().find(|item| {
            item.project_id == record.project_id || item.local_path == record.local_path
        }) {
            *found = record;
        } else {
            self.data.projects.push(record);
        }
    }
}

pub fn set_share_root(
    store: &mut Store,
    canon: &PathCanon,
    share_root: &Path,
) -> Result<String, AppError> {
    let listed = fs::read_dir(share_root);
    if listed.is_err() {
        return Err(AppError::new(text::ROOT_UNREADABLE));
    }
    let stored = canon.remote_url(&share_root.to_string_lossy());
    if stored.is_empty() {
        return Err(AppError::new(text::ROOT_UNREADABLE));
    }
    let team_path = share_root.join(".od-git-team.json");
    if team_path.is_file() {
        let text = fs::read_to_string(&team_path)
            .map_err(|err| AppError::with_detail(text::ROOT_UNREADABLE, err.to_string()))?;
        let team: TeamFile = serde_json::from_str(&text)
            .map_err(|err| AppError::with_detail(text::ROOT_MISMATCH, err.to_string()))?;
        if !canon.same(&team.share_root, &stored) {
            return Err(AppError::new(text::ROOT_MISMATCH));
        }
    } else {
        write_json(
            &team_path,
            &TeamFile {
                version: 1,
                share_root: stored.clone(),
            },
        )?;
    }
    store.data.share_root = Some(stored.clone());
    store.save()?;
    Ok(stored)
}

pub fn read_marker(dir: &Path) -> Option<MarkerFile> {
    let text = fs::read_to_string(dir.join(".od-git.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_marker(dir: &Path, marker: &MarkerFile) -> Result<(), AppError> {
    write_json(&dir.join(".od-git.json"), marker)
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|err| AppError::with_detail(text::NOT_THIS_TIME, err.to_string()))
}
