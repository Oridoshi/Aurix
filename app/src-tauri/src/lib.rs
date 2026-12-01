//! Point d'entrée Tauri d'Aurix.
//! Règle : `src-tauri` ne contient aucune logique audio. Il traduit les commandes
//! Tauri en [`eq_core::Command`] et les [`eq_core::Event`] en événements Tauri.

mod commands;
mod i18n;
mod shortcuts;
mod state;
mod tray;

use std::sync::Arc;

use eq_core::{CurrentPlatform, Engine};

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let platform = Arc::new(CurrentPlatform::new());
    let engine = Engine::start(platform);
    let app_state = AppState::new(engine.handle());

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::list_outputs,
            commands::set_bypass,
            commands::get_bypass,
        ])
        .run(tauri::generate_context!())
        .expect("erreur lors du lancement de l'application Aurix");

    engine.stop();
}
