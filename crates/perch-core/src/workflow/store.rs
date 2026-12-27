use std::{
    fs,
    path::{Path, PathBuf},
};

use super::Workflow;
use crate::{Error, Result, error::IoContext, settings::write_atomic, text::normalise};

const FILE: &str = "workflow.json";
const MAX_IMPORT: u64 = 5 * 1024 * 1024;

/// Each workflow is a folder holding `workflow.json` and any files its scripts need.
pub struct Store {
    root: PathBuf,
}

impl Store {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Unreadable workflows are logged and skipped.
    #[must_use]
    pub fn load(&self) -> Vec<Workflow> {
        let mut all: Vec<Workflow> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|folder| {
                let id = folder
                    .file_name()
                    .into_string()
                    .ok()
                    .filter(|id| is_id(id))?;
                let path = folder.path().join(FILE);
                let parsed = read(&path);
                parsed
                    .inspect_err(|e| log::warn!("skipping workflow {id}: {e}"))
                    .ok()
                    .map(|w| Workflow { id, ..w })
            })
            .collect();
        all.sort_by_key(|w| w.name.to_lowercase());
        all
    }

    /// Working directory for the scripts of a workflow.
    pub fn folder(&self, id: &str) -> Result<PathBuf> {
        if !is_id(id) {
            return Err(Error::NotFound("The workflow"));
        }
        Ok(self.root.join(id))
    }

    /// Creates the workflow if its ID is empty. Returns the ID.
    pub fn save(&self, workflow: &Workflow) -> Result<String> {
        workflow.validate()?;
        let id = if workflow.id.is_empty() {
            self.free_id(&workflow.name)
        } else {
            workflow.id.clone()
        };
        let folder = self.folder(&id)?;
        if !workflow.id.is_empty() && !folder.exists() {
            return Err(Error::NotFound("The workflow"));
        }
        fs::create_dir_all(&folder).at(&folder)?;
        let stored = Workflow {
            id: id.clone(),
            ..workflow.clone()
        };
        write_atomic(&folder.join(FILE), &serde_json::to_vec_pretty(&stored)?)?;
        Ok(id)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let folder = self.folder(id)?;
        fs::remove_dir_all(&folder).at(folder)
    }

    /// Imported workflows start disabled, because their scripts can do anything the user can.
    pub fn import(&self, path: &Path) -> Result<String> {
        if fs::metadata(path).at(path)?.len() > MAX_IMPORT {
            return Err(Error::invalid("This file is too large to be a workflow."));
        }
        let workflow =
            read(path).map_err(|e| Error::invalid(format!("This is not a Perch workflow. {e}")))?;
        self.save(&Workflow {
            id: String::new(),
            enabled: false,
            ..workflow
        })
    }

    pub fn export(&self, id: &str, to: &Path) -> Result<()> {
        let from = self.folder(id)?.join(FILE);
        fs::copy(&from, to).at(to)?;
        Ok(())
    }

    fn free_id(&self, name: &str) -> String {
        let base: String = normalise(name)
            .chars()
            .filter_map(|c| match c {
                ' ' => Some('-'),
                c if c.is_ascii_alphanumeric() => Some(c),
                _ => None,
            })
            .take(40)
            .collect();
        // The prefix avoids names that Windows reserves, such as `con` or `nul`.
        let base = format!("wf-{base}");
        (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|id| !self.root.join(id).exists())
            .unwrap_or(base)
    }
}

fn read(path: &Path) -> Result<Workflow> {
    let text = fs::read_to_string(path).at(path)?;
    let workflow: Workflow = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    workflow.validate()?;
    Ok(workflow)
}

/// Rejects anything that could leave the workflows folder.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Workflow {
        serde_json::from_str(r#"{"id":"../../evil","name":"My Flow!","enabled":true}"#).unwrap()
    }

    #[test]
    fn imports_disabled_with_a_new_id() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("in.json");
        fs::write(&file, serde_json::to_string(&sample()).unwrap()).unwrap();
        let store = Store::new(dir.path().join("workflows"));
        assert_eq!(store.import(&file).unwrap(), "wf-my-flow");
        assert_eq!(store.import(&file).unwrap(), "wf-my-flow-2");
        let all = store.load();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|w| !w.enabled));
        store.delete("wf-my-flow").unwrap();
        assert_eq!(store.load().len(), 1);
    }

    #[test]
    fn refuses_paths_as_ids() {
        let store = Store::new("root".into());
        assert!(store.save(&sample()).is_err());
        assert!(store.delete("..").is_err());
        assert!(store.folder("a/b").is_err());
    }
}
