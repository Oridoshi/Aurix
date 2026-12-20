//! Point d'entrée Tauri 2 d'Aurix.
//! Règle : `src-tauri` ne contient aucune logique audio. Il traduit les commandes
//! Tauri en [`eq_core::Command`] et les [`eq_core::Event`] en événements Tauri.

mod commands;
mod i18n;
mod shortcuts;
mod state;
mod tray;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::Ordering;
use std::thread;

use eq_core::{CloseAction, CurrentPlatform, Engine, Event, Store};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tracing::info;

use crate::shortcuts::apply_shortcuts;
use crate::state::AppState;
use crate::tray::{open_or_create_main_window, refresh_tray_menu, setup_tray};

/// Taille maximale de `aurix.log` avant rotation vers `aurix.log.prev` (512 Ko => <= 1 Mo sur disque).
const MAX_LOG_BYTES: u64 = 512 * 1024;

/// Écrivain de log ultra-léger avec rotation automatique (zéro dépendance, zéro tampon RAM).
struct RotatingLogInner {
    path: PathBuf,
    prev_path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl RotatingLogInner {
    fn open(path: PathBuf) -> Self {
        let prev_path = path.with_extension("log.prev");
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        // Rotation dès le démarrage si l'ancien fichier dépasse déjà le plafond.
        let existing_len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if existing_len >= MAX_LOG_BYTES {
            let _ = fs::remove_file(&prev_path);
            let _ = fs::rename(&path, &prev_path);
        }
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        let size = file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map(|m| m.len())
            .unwrap_or(0);
        Self {
            path,
            prev_path,
            file,
            size,
        }
    }

    fn rotate(&mut self) {
        self.file = None;
        let _ = fs::remove_file(&self.prev_path);
        let _ = fs::rename(&self.path, &self.prev_path);
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .ok();
        self.size = 0;
    }

    fn write_bytes(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.size.saturating_add(buf.len() as u64) >= MAX_LOG_BYTES {
            self.rotate();
        }
        if let Some(file) = &mut self.file {
            let n = file.write(buf)?;
            self.size = self.size.saturating_add(n as u64);
            Ok(n)
        } else {
            Ok(buf.len())
        }
    }
}

#[derive(Clone)]
struct RotatingLogWriter {
    inner: Arc<Mutex<RotatingLogInner>>,
}

impl RotatingLogWriter {
    fn new(path: PathBuf) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RotatingLogInner::open(path))),
        }
    }
}

struct RotatingLogGuard {
    inner: Arc<Mutex<RotatingLogInner>>,
}

impl Write for RotatingLogGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Ok(mut guard) = self.inner.lock() {
            guard.write_bytes(buf)
        } else {
            Ok(buf.len())
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(file) = &mut guard.file {
                let _ = file.flush();
            }
        }
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RotatingLogWriter {
    type Writer = RotatingLogGuard;

    fn make_writer(&'a self) -> Self::Writer {
        RotatingLogGuard {
            inner: Arc::clone(&self.inner),
        }
    }
}

fn init_logging(log_path: &PathBuf) {
    let writer = RotatingLogWriter::new(log_path.clone());
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(false)
        .with_writer(writer)
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_or_create_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let log_path = config_dir.join("logs").join("aurix.log");
            init_logging(&log_path);
            info!(?config_dir, start_minimized, "Démarrage d'Aurix");

            let store = Store::new(config_dir.clone());
            let platform = Arc::new(CurrentPlatform::new());
            let engine = Engine::start_with_store(platform, store);
            let handle = engine.handle();

            // Thread relais des événements `eq-core` vers la webview (uniquement si ouverte).
            let event_rx = engine.events().clone();
            let app_handle = app.handle().clone();
            thread::Builder::new()
                .name("aurix-event-bridge".into())
                .spawn(move || {
                    while let Ok(ev) = event_rx.recv() {
                        match &ev {
                            Event::DevicesChanged { outputs } => {
                                let _ = app_handle.emit("devices-changed", outputs);
                                refresh_tray_menu(&app_handle);
                            }
                            Event::OutputSwitched { from, to, reason } => {
                                let _ = app_handle.emit(
                                    "output-switched",
                                    serde_json::json!({ "from": from, "to": to, "reason": reason }),
                                );
                                refresh_tray_menu(&app_handle);
                            }
                            Event::CableStatusChanged { status } => {
                                let _ = app_handle.emit("cable-status", status);
                            }
                            Event::SettingsChanged { settings } => {
                                let _ = app_handle.emit("settings-changed", settings);
                            }
                            Event::Spectrum { bins } => {
                                if app_handle.get_webview_window("main").is_some() {
                                    let _ = app_handle.emit("spectrum", bins);
                                }
                            }
                            Event::Levels { levels } => {
                                if app_handle.get_webview_window("main").is_some() {
                                    let _ = app_handle.emit("levels", levels);
                                }
                            }
                            Event::Error { message } => {
                                let _ = app_handle.emit("error", message);
                            }
                        }
                    }
                })
                .ok();

            // Garde le thread `Engine` vivant jusqu'à la fin du processus.
            // (Il est arrêté proprement sur `tray-quit` ou `RunEvent::Exit`.)
            std::mem::forget(engine);

            let initial_settings = handle.get_settings().unwrap_or_default();
            app.manage(AppState::new(handle.clone(), config_dir, log_path));

            setup_tray(app.handle())?;
            let _ = apply_shortcuts(app.handle(), &initial_settings);

            // Synchronise l'entrée de démarrage automatique Windows avec le chemin réel de cet exécutable.
            let autostart = app.autolaunch();
            if initial_settings.autostart {
                let _ = autostart.enable();
            } else {
                let _ = autostart.disable();
            }

            // Démarrage réduit dans le tray (`--minimized`) : détruire la webview initiale (0% RAM UI).
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.destroy();
                }
                let _ = handle.set_spectrum_active(false);
            } else {
                if let (Some(win), Some(icon)) = (
                    app.get_webview_window("main"),
                    app.default_window_icon().cloned(),
                ) {
                    let _ = win.set_icon(icon);
                }
                let _ = handle.set_spectrum_active(true);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // Section 9 : fenêtre fermée = webview détruite, spectre coupé (0% CPU/RAM UI).
            match event {
                WindowEvent::Destroyed => {
                    if window.label() == "main" {
                        if let Some(state) = window.app_handle().try_state::<AppState>() {
                            let _ = state.engine.set_spectrum_active(false);
                        }
                    }
                }
                WindowEvent::Focused(false) => {
                    // Mini-panneau Tray : détruit dès qu'on clique ailleurs (0 Mo RAM au repos).
                    if window.label() == "tray-popup" {
                        let _ = window.destroy();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_outputs,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::duplicate_profile,
            commands::reorder_profiles,
            commands::get_assignments,
            commands::save_assignment,
            commands::clear_assignment,
            commands::preview_profile,
            commands::cancel_preview,
            commands::get_priority_list,
            commands::set_priority_list,
            commands::forget_device,
            commands::set_active_outputs,
            commands::set_mixer_channels,
            commands::get_mixer_channels,
            commands::set_strip_band,
            commands::set_strip_preamp,
            commands::set_strip_profile,
            commands::set_band,
            commands::set_preamp,
            commands::set_eq_mode,
            commands::set_bypass,
            commands::get_bypass,
            commands::import_presets,
            commands::export_presets,
            commands::import_presets_dialog,
            commands::export_presets_dialog,
            commands::get_settings,
            commands::set_settings,
            commands::cable_status,
            commands::get_audio_health,
            commands::list_audio_apps,
            commands::set_audio_app_volume,
            commands::start_cable_install,
            commands::auto_install_cable,
            commands::set_spectrum_active,
            commands::play_lr_test,
            commands::open_main_window,
            commands::prepare_for_update,
            commands::export_full_backup_dialog,
            commands::import_full_backup_dialog,
            commands::open_config_dir,
            commands::export_logs,
        ])
        .build(tauri::generate_context!())
        .expect("erreur lors de l'initialisation d'Aurix");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                let quitting = state.quitting.load(Ordering::SeqCst);
                let close_action = state
                    .engine
                    .get_settings()
                    .map(|s| s.close_action)
                    .unwrap_or(CloseAction::Tray);

                if !quitting && close_action == CloseAction::Tray {
                    // Empêche la fermeture du processus : le moteur Rust + le tray restent actifs.
                    api.prevent_exit();
                } else {
                    state.engine.shutdown_sync();
                }
            }
        }
        RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.engine.shutdown_sync();
            }
        }
        _ => {}
    });
}
