//! Persistance JSON atomique et migrations de schéma (étape 4).

use std::path::PathBuf;

/// Gestionnaire des fichiers de configuration (`settings.json`, `profiles.json`,
/// `assignments.json`, `routing.json`).
#[derive(Clone, Debug)]
pub struct Store {
    config_dir: PathBuf,
}

impl Store {
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn config_dir(&self) -> &PathBuf {
        &self.config_dir
    }
}
