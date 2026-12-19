//! État Tauri : contient uniquement la poignée (`EngineHandle`) vers le thread engine
//! et les chemins de configuration/journaux. Aucune logique audio ici (Section 13 & 17).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use eq_core::EngineHandle;

pub struct AppState {
    pub engine: EngineHandle,
    pub config_dir: PathBuf,
    pub log_path: PathBuf,
    /// Passe à `true` lorsque l'utilisateur clique « Quitter » dans le tray.
    pub quitting: AtomicBool,
}

impl AppState {
    pub fn new(engine: EngineHandle, config_dir: PathBuf, log_path: PathBuf) -> Self {
        Self {
            engine,
            config_dir,
            log_path,
            quitting: AtomicBool::new(false),
        }
    }
}
