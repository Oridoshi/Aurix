//! Wrappers fins `#[tauri::command]` vers `eq-core`.

use eq_core::DeviceInfo;
use tauri::State;

use crate::state::AppState;

#[tauri::command]
pub fn list_outputs(state: State<'_, AppState>) -> Result<Vec<DeviceInfo>, String> {
    state.engine.list_outputs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_bypass(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.set_bypass(enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_bypass(state: State<'_, AppState>) -> Result<bool, String> {
    state.engine.get_bypass().map_err(|e| e.to_string())
}
