//! État Tauri : contient uniquement la poignée (`Sender`) vers le thread engine.

use eq_core::EngineHandle;

pub struct AppState {
    pub engine: EngineHandle,
}

impl AppState {
    pub fn new(engine: EngineHandle) -> Self {
        Self { engine }
    }
}
