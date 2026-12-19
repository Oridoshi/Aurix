//! Icône et menu de la zone de notification (tray) + gestion fenêtre fermée = webview détruite
//! (Section 9 & Étape 12).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use eq_core::{DeviceId, ProfileId};
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tracing::warn;

use crate::i18n::{BackLocale, tray_strings};
use crate::state::AppState;

pub const TRAY_ID: &str = "aurix-tray";

static OSD_GEN: AtomicU64 = AtomicU64::new(0);

/// Ouvre ou ferme le mini-panneau rapide dans la barre des tâches (détruit au blur = 0 Mo au repos).
pub fn toggle_tray_popover(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("tray-popup") {
        let _ = win.destroy();
        return;
    }

    let popup_w = 328.0_f64;
    let popup_h = 396.0_f64;
    let mut x = 100.0_f64;
    let mut y = 100.0_f64;
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let sw = (mon.size().width as f64) / scale;
        let sh = (mon.size().height as f64) / scale;
        x = (sw - popup_w - 14.0).max(8.0);
        y = (sh - popup_h - 58.0).max(8.0);
    }

    let builder = WebviewWindowBuilder::new(
        app,
        "tray-popup",
        WebviewUrl::App("index.html?view=tray".into()),
    )
    .title("Aurix")
    .inner_size(popup_w, popup_h)
    .position(x, y)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true);

    if let Ok(win) = builder.build() {
        let _ = win.set_focus();
    }
}

/// Affiche un bandeau OSD discret pendant ~1,6 s (sans voler le focus), puis détruit la fenêtre (0 Mo au repos).
pub fn show_osd(app: &AppHandle, title: &str, detail: &str) {
    let generation = OSD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let payload = serde_json::json!({ "title": title, "detail": detail });

    if let Some(win) = app.get_webview_window("osd") {
        let _ = win.emit("osd-update", payload);
    } else {
        let osd_w = 270.0_f64;
        let osd_h = 56.0_f64;
        let mut x = 100.0_f64;
        let mut y = 40.0_f64;
        if let Ok(Some(mon)) = app.primary_monitor() {
            let scale = mon.scale_factor().max(1.0);
            let sw = (mon.size().width as f64) / scale;
            x = (sw - osd_w - 20.0).max(8.0);
            y = 24.0;
        }
        let encoded_t: String = title
            .bytes()
            .flat_map(|b| format!("%{b:02X}").chars().collect::<Vec<_>>())
            .collect();
        let encoded_d: String = detail
            .bytes()
            .flat_map(|b| format!("%{b:02X}").chars().collect::<Vec<_>>())
            .collect();
        let url = format!("index.html?view=osd&t={encoded_t}&d={encoded_d}");
        let builder = WebviewWindowBuilder::new(app, "osd", WebviewUrl::App(url.into()))
            .title("Aurix OSD")
            .inner_size(osd_w, osd_h)
            .position(x, y)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false);
        if let Ok(win) = builder.build() {
            let _ = win.set_ignore_cursor_events(true);
        }
    }

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1650));
        if OSD_GEN.load(Ordering::SeqCst) == generation {
            if let Some(win) = app_clone.get_webview_window("osd") {
                let _ = win.destroy();
            }
        }
    });
}

/// Ouvre la fenêtre principale si elle existe, sinon la recrée (car fermer = détruire la webview).
pub fn open_or_create_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    } else {
        let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("Aurix")
            .inner_size(1200.0, 760.0)
            .min_inner_size(900.0, 600.0)
            .decorations(false)
            .disable_drag_drop_handler();

        match builder.build() {
            Ok(win) => {
                if let Some(icon) = app.default_window_icon().cloned() {
                    let _ = win.set_icon(icon);
                }
                let _ = win.set_focus();
            }
            Err(e) => {
                warn!(error = %e, "Impossible de recréer la fenêtre principale");
            }
        }
    }

    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.engine.set_spectrum_active(true);
    }
}

/// Construit le menu du tray dans la langue configurée dans `settings.json`.
pub fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<AppState>();
    let settings = state.engine.get_settings().unwrap_or_default();
    let locale = BackLocale::from_setting(settings.language);
    let strings = tray_strings(locale);

    let bypassed = state.engine.get_bypass().unwrap_or(false);
    let profiles = state.engine.list_profiles().unwrap_or_default();
    let outputs = state.engine.list_outputs().unwrap_or_default();

    let open_item = MenuItemBuilder::with_id("tray-open", strings.open).build(app)?;
    let bypass_label = if bypassed {
        strings.bypass_on
    } else {
        strings.bypass_off
    };
    let bypass_item = MenuItemBuilder::with_id("tray-bypass", bypass_label).build(app)?;

    let mut presets_sub = SubmenuBuilder::new(app, strings.presets);
    for p in &profiles {
        presets_sub = presets_sub.text(format!("preset:{}", p.id.0), &p.name);
    }
    let presets_menu = presets_sub.build()?;

    let mut outputs_sub = SubmenuBuilder::new(app, strings.outputs);
    for o in outputs.iter().filter(|o| o.info.is_connected) {
        let label = if o.is_primary {
            format!("● {}", o.info.name)
        } else {
            o.info.name.clone()
        };
        outputs_sub = outputs_sub.text(format!("output:{}", o.info.id.0), label);
    }
    let outputs_menu = outputs_sub.build()?;

    let quit_item = MenuItemBuilder::with_id("tray-quit", strings.quit).build(app)?;

    MenuBuilder::new(app)
        .item(&open_item)
        .separator()
        .item(&bypass_item)
        .item(&presets_menu)
        .item(&outputs_menu)
        .separator()
        .item(&quit_item)
        .build()
}

/// Met à jour dynamiquement le menu du tray (changement de langue, bypass, appareils ou presets).
pub fn refresh_tray_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

/// Initialise l'icône de tray au démarrage de l'application.
pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_tray_menu(app)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Aurix — Égaliseur Audio Système")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                toggle_tray_popover(tray.app_handle());
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                if let Some(win) = tray.app_handle().get_webview_window("tray-popup") {
                    let _ = win.destroy();
                }
                open_or_create_main_window(tray.app_handle());
            }
            _ => {}
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            let state = app.state::<AppState>();

            if id == "tray-open" {
                open_or_create_main_window(app);
            } else if id == "tray-bypass" {
                let current = state.engine.get_bypass().unwrap_or(false);
                let _ = state.engine.set_bypass(!current);
                refresh_tray_menu(app);
                let _ = app.emit("aurix-state-sync", ());
            } else if id == "tray-quit" {
                state.quitting.store(true, Ordering::SeqCst);
                state.engine.shutdown_sync();
                app.exit(0);
            } else if let Some(prof_id) = id.strip_prefix("preset:") {
                if let Ok(outputs) = state.engine.list_outputs() {
                    if let Some(primary) = outputs.into_iter().find(|o| o.is_primary) {
                        let _ = state
                            .engine
                            .save_assignment(primary.info.id, ProfileId(prof_id.to_string()));
                        let _ = app.emit("aurix-state-sync", ());
                    }
                }
            } else if let Some(dev_id) = id.strip_prefix("output:") {
                if let Ok(mut prio) = state.engine.get_priority_list() {
                    let target = DeviceId(dev_id.to_string());
                    prio.order.retain(|x| x != &target);
                    prio.order.insert(0, target);
                    let _ = state.engine.set_priority_list(prio.order);
                    refresh_tray_menu(app);
                    let _ = app.emit("aurix-state-sync", ());
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
