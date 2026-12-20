//! Wrappers fins `#[tauri::command]` vers `eq-core` (Section 14).
//! Aucune logique audio ne réside dans ce module.

use std::collections::HashMap;
use std::fs;

use eq_core::{
    ActiveOutput, AudioAppInfo, AudioHealth, BandPatch, CableStatus, DeviceId, EqMode,
    MixerChannel, OutputStatus, PriorityList, Profile, ProfileId, Settings,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::shortcuts::apply_shortcuts;
use crate::state::AppState;
use crate::tray::refresh_tray_menu;

const VB_CABLE_OFFICIAL_URL: &str = "https://vb-audio.com/Cable/";

#[tauri::command]
pub fn list_outputs(state: State<'_, AppState>) -> Result<Vec<OutputStatus>, String> {
    state.engine.list_outputs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> Result<Vec<Profile>, String> {
    state.engine.list_profiles().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_profile(profile: Profile, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.save_profile(profile).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_profile(id: ProfileId, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.delete_profile(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn duplicate_profile(id: ProfileId, state: State<'_, AppState>) -> Result<Profile, String> {
    state.engine.duplicate_profile(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reorder_profiles(order: Vec<ProfileId>, state: State<'_, AppState>) -> Result<(), String> {
    state
        .engine
        .reorder_profiles(order)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_assignments(
    state: State<'_, AppState>,
) -> Result<HashMap<DeviceId, ProfileId>, String> {
    state.engine.get_assignments().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_assignment(
    device: DeviceId,
    profile: ProfileId,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .save_assignment(device, profile)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_assignment(device: DeviceId, state: State<'_, AppState>) -> Result<(), String> {
    state
        .engine
        .clear_assignment(device)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_profile(
    device: DeviceId,
    profile: ProfileId,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .preview_profile(device, profile)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_preview(device: DeviceId, state: State<'_, AppState>) -> Result<(), String> {
    state
        .engine
        .cancel_preview(device)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_priority_list(state: State<'_, AppState>) -> Result<PriorityList, String> {
    state.engine.get_priority_list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_priority_list(
    list: Vec<DeviceId>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_priority_list(list)
        .map_err(|e| e.to_string())?;
    refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub fn forget_device(
    device: DeviceId,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .forget_device(device)
        .map_err(|e| e.to_string())?;
    refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub fn set_active_outputs(
    outputs: Vec<ActiveOutput>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_active_outputs(outputs)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mixer_channels(
    channels: Vec<MixerChannel>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_mixer_channels(channels)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("aurix-state-sync", ());
    Ok(())
}

#[tauri::command]
pub fn get_mixer_channels(state: State<'_, AppState>) -> Result<Vec<MixerChannel>, String> {
    state.engine.get_mixer_channels().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_strip_band(
    strip_id: String,
    band_index: usize,
    patch: BandPatch,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_strip_band(strip_id, band_index, patch)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_strip_preamp(
    strip_id: String,
    preamp_db: f32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_strip_preamp(strip_id, preamp_db)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_strip_profile(
    strip_id: String,
    profile: Profile,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_strip_profile(strip_id, profile)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_band(
    device: DeviceId,
    band_index: usize,
    patch: BandPatch,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_band(device, band_index, patch)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_preamp(
    device: DeviceId,
    preamp_db: f32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_preamp(device, preamp_db)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_eq_mode(
    profile: ProfileId,
    mode: EqMode,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_eq_mode(profile, mode)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_bypass(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.set_bypass(enabled).map_err(|e| e.to_string())?;
    refresh_tray_menu(&app);
    let _ = app.emit("aurix-state-sync", ());
    Ok(())
}

#[tauri::command]
pub fn get_bypass(state: State<'_, AppState>) -> Result<bool, String> {
    state.engine.get_bypass().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_presets(path: String, state: State<'_, AppState>) -> Result<Vec<Profile>, String> {
    let json = fs::read_to_string(&path).map_err(|e| format!("Lecture impossible : {e}"))?;
    state.engine.import_presets(json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_presets(
    path: String,
    ids: Vec<ProfileId>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let json = state
        .engine
        .export_presets(ids)
        .map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Écriture impossible : {e}"))
}

/// Ouvre la boîte de dialogue native Windows « Ouvrir » pour importer un ou plusieurs
/// fichiers presets Aurix (`.json`) ou FxSound (`.fac`).
#[tauri::command]
pub async fn import_presets_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<Vec<Profile>>, String> {
    let engine = state.engine.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<Vec<Profile>>, String> {
        let Some(file_paths) = app
            .dialog()
            .file()
            .set_title("Importer des presets (Aurix JSON / FxSound .fac / AutoEQ .txt)")
            .add_filter("Presets Aurix, FxSound & AutoEQ", &["json", "fac", "txt"])
            .add_filter("AutoEQ / EqualizerAPO (*.txt)", &["txt"])
            .add_filter("Presets FxSound (*.fac)", &["fac"])
            .add_filter("Presets Aurix (*.json)", &["json"])
            .blocking_pick_files()
        else {
            return Ok(None);
        };

        let mut all_imported = Vec::new();
        for file_path in file_paths {
            let path = file_path
                .into_path()
                .map_err(|e| format!("Chemin invalide : {e}"))?;
            let content =
                fs::read_to_string(&path).map_err(|e| format!("Lecture impossible : {e}"))?;
            let imported = engine.import_presets(content).map_err(|e| e.to_string())?;
            all_imported.extend(imported);
        }
        Ok(Some(all_imported))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ouvre la boîte de dialogue native Windows « Enregistrer sous » pour exporter un ou plusieurs presets.
#[tauri::command]
pub async fn export_presets_dialog(
    ids: Vec<ProfileId>,
    default_name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let engine = state.engine.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let file_name = if default_name.trim().is_empty() {
            "aurix-preset.json".to_string()
        } else {
            format!("{}.json", default_name.trim().replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_"))
        };

        let Some(file_path) = app
            .dialog()
            .file()
            .set_title("Exporter un preset Aurix")
            .set_file_name(&file_name)
            .add_filter("Presets Aurix (JSON)", &["json"])
            .blocking_save_file()
        else {
            return Ok(None);
        };

        let path = file_path
            .into_path()
            .map_err(|e| format!("Chemin invalide : {e}"))?;
        let json = engine.export_presets(ids).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| format!("Écriture impossible : {e}"))?;
        Ok(Some(path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state.engine.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_settings(
    settings: Settings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    apply_shortcuts(&app, &settings)?;

    // Synchronise le démarrage avec Windows via tauri-plugin-autostart.
    let autostart = app.autolaunch();
    if settings.autostart {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }

    state
        .engine
        .set_settings(settings)
        .map_err(|e| e.to_string())?;
    refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub fn cable_status(state: State<'_, AppState>) -> Result<CableStatus, String> {
    state.engine.cable_status().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_audio_health(state: State<'_, AppState>) -> Result<AudioHealth, String> {
    state.engine.get_audio_health().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_audio_apps(state: State<'_, AppState>) -> Result<Vec<AudioAppInfo>, String> {
    state.engine.list_audio_apps().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_audio_app_volume(
    exe: String,
    volume: f32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_audio_app_volume(exe, volume)
        .map_err(|e| e.to_string())
}

/// Ouvre la page officielle VB-Audio avec le consentement de l'utilisateur (Section 8).
/// Aurix ne redistribue jamais le pilote VB-Cable.
#[tauri::command]
pub fn start_cable_install(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(VB_CABLE_OFFICIAL_URL, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Télécharge le pack officiel VB-Cable depuis vb-audio.com dans `%TEMP%`, le décompresse
/// et lance `VBCABLE_Setup_x64.exe` avec élévation administrateur UAC (Section 8).
#[tauri::command]
pub async fn auto_install_cable() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        tauri::async_runtime::spawn_blocking(|| -> Result<(), String> {
            let ps_script = r#"
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:TEMP 'AurixVBCable'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$zip = Join-Path $dir 'VBCABLE_Driver_Pack.zip'
$urls = @(
    'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip',
    'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack43.zip'
)
$downloaded = $false
foreach ($u in $urls) {
    try {
        Invoke-WebRequest -Uri $u -OutFile $zip -UseBasicParsing
        $downloaded = $true
        break
    } catch {}
}
if (-not $downloaded) {
    throw 'Téléchargement depuis vb-audio.com impossible. Utilisez le bouton Site officiel.'
}
Expand-Archive -Path $zip -DestinationPath $dir -Force
$setup = Get-ChildItem -Path $dir -Filter 'VBCABLE_Setup_x64.exe' -Recurse | Select-Object -First 1
if (-not $setup) {
    throw 'Installateur VBCABLE_Setup_x64.exe introuvable dans l archive.'
}
Start-Process -FilePath $setup.FullName -Verb RunAs -Wait
"#;

            let output = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    ps_script,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Impossible de lancer PowerShell : {e}"))?;

            if output.status.success() {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if stderr.is_empty() {
                    Err("L'installation a été annulée ou a échoué.".into())
                } else {
                    Err(stderr)
                }
            }
        })
        .await
        .map_err(|e| format!("Erreur tâche d'installation : {e}"))?
    }

    #[cfg(not(windows))]
    {
        Err("L'installation automatique de VB-Cable est réservée à Windows.".into())
    }
}

#[tauri::command]
pub fn set_spectrum_active(active: bool, state: State<'_, AppState>) -> Result<(), String> {
    state
        .engine
        .set_spectrum_active(active)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn play_lr_test(strip_id: String, state: State<'_, AppState>) -> Result<(), String> {
    state
        .engine
        .play_lr_test(strip_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("tray-popup") {
        let _ = win.destroy();
    }
    crate::tray::open_or_create_main_window(&app);
}

/// Prépare Aurix à se fermer proprement juste avant l'installation d'une mise à jour auto
/// (autorise la sortie malgré `CloseAction::Tray` et restaure le périphérique Windows par défaut).
#[tauri::command]
pub fn prepare_for_update(state: State<'_, AppState>) {
    state
        .quitting
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.engine.shutdown_sync();
}

/// Exporte toute la configuration Aurix (settings, profiles, assignments, routing) en un seul JSON.
#[tauri::command]
pub async fn export_full_backup_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let Some(file_path) = app
            .dialog()
            .file()
            .set_title("Sauvegarder toute la configuration Aurix")
            .set_file_name("aurix-backup.json")
            .add_filter("Sauvegarde Aurix (JSON)", &["json"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("Chemin invalide : {e}"))?;

        let read_opt = |name: &str| -> Option<serde_json::Value> {
            fs::read_to_string(config_dir.join(name))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
        };

        let bundle = serde_json::json!({
            "aurix_backup_version": 1,
            "app_version": env!("CARGO_PKG_VERSION"),
            "settings": read_opt("settings.json"),
            "profiles": read_opt("profiles.json"),
            "assignments": read_opt("assignments.json"),
            "routing": read_opt("routing.json"),
        });

        let content =
            serde_json::to_string_pretty(&bundle).map_err(|e| format!("Sérialisation : {e}"))?;
        fs::write(&path, content).map_err(|e| format!("Écriture impossible : {e}"))?;
        Ok(Some(path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Restaure toute la configuration Aurix depuis un fichier de sauvegarde JSON.
#[tauri::command]
pub async fn import_full_backup_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<usize>, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<usize>, String> {
        let Some(file_path) = app
            .dialog()
            .file()
            .set_title("Restaurer une sauvegarde complète Aurix")
            .add_filter("Sauvegarde Aurix (JSON)", &["json"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("Chemin invalide : {e}"))?;
        let content =
            fs::read_to_string(&path).map_err(|e| format!("Lecture impossible : {e}"))?;
        let bundle: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Fichier de sauvegarde invalide : {e}"))?;

        if bundle.get("aurix_backup_version").is_none() {
            return Err("Ce fichier n'est pas une sauvegarde complète Aurix.".into());
        }

        let _ = fs::create_dir_all(&config_dir);
        let mut restored = 0usize;
        for (key, file_name) in [
            ("settings", "settings.json"),
            ("profiles", "profiles.json"),
            ("assignments", "assignments.json"),
            ("routing", "routing.json"),
        ] {
            if let Some(val) = bundle.get(key) {
                if !val.is_null() {
                    let pretty = serde_json::to_string_pretty(val)
                        .map_err(|e| format!("Sérialisation {file_name} : {e}"))?;
                    fs::write(config_dir.join(file_name), pretty)
                        .map_err(|e| format!("Écriture {file_name} : {e}"))?;
                    restored += 1;
                }
            }
        }
        Ok(Some(restored))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _ = fs::create_dir_all(&state.config_dir);
    app.opener()
        .open_path(state.config_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Exporte un rapport de diagnostic lisible (version, sorties, câble, journaux) — Section 19.3.
#[tauri::command]
pub fn export_logs(state: State<'_, AppState>) -> Result<String, String> {
    let report_path = state.config_dir.join("aurix-diagnostic.txt");
    let _ = fs::create_dir_all(&state.config_dir);

    let outputs = state.engine.list_outputs().unwrap_or_default();
    let cable = state.engine.cable_status().unwrap_or_default();
    let existing_log = fs::read_to_string(&state.log_path).unwrap_or_default();

    let report = format!(
        "=== Aurix Diagnostic Report ===\nVersion: {}\nCable status: {:?}\nOutputs ({}):\n{:#?}\n\n=== Logs ===\n{}\n",
        env!("CARGO_PKG_VERSION"),
        cable,
        outputs.len(),
        outputs,
        existing_log
    );

    fs::write(&report_path, report).map_err(|e| e.to_string())?;
    Ok(report_path.to_string_lossy().to_string())
}
