//! Raccourcis clavier globaux (Section 10 & Étape 13).
//! Actions supportées : bypass, preset suivant/précédent, sortie suivante, volume +/-.

use std::collections::HashSet;

use eq_core::{ActiveOutput, Settings};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing::warn;

use crate::state::AppState;
use crate::tray::{refresh_tray_menu, show_osd};

/// Enregistre tous les raccourcis configurés dans `settings.shortcuts`.
/// Vérifie d'abord les conflits internes entre deux actions.
pub fn apply_shortcuts(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    // Détection des conflits entre actions configurées.
    let mut seen = HashSet::new();
    for (action, maybe_combo) in &settings.shortcuts {
        if let Some(combo) = maybe_combo {
            let norm = combo.trim().to_ascii_lowercase();
            if norm.is_empty() {
                continue;
            }
            if !seen.insert(norm) {
                return Err(format!(
                    "Conflit de raccourci clavier détecté pour « {action} » ({combo})"
                ));
            }
        }
    }

    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    for (action, maybe_combo) in &settings.shortcuts {
        let Some(combo) = maybe_combo else {
            continue;
        };
        let combo_trimmed = combo.trim();
        if combo_trimmed.is_empty() {
            continue;
        }

        let action_owned = action.clone();
        if let Err(e) = gs.on_shortcut(combo_trimmed, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                handle_shortcut_action(app, &action_owned);
            }
        }) {
            warn!(
                action = %action,
                combo = %combo_trimmed,
                error = %e,
                "Impossible d'enregistrer le raccourci global"
            );
        }
    }

    Ok(())
}

fn handle_shortcut_action(app: &AppHandle, action: &str) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let show_notif = state
        .engine
        .get_settings()
        .map(|s| s.notifications_enabled)
        .unwrap_or(true);

    match action {
        "bypass" => {
            let current = state.engine.get_bypass().unwrap_or(false);
            let next = !current;
            let _ = state.engine.set_bypass(next);
            refresh_tray_menu(app);
            let _ = app.emit("aurix-state-sync", ());
            if show_notif {
                show_osd(app, "Aurix · Bypass", if next { "Égaliseur désactivé" } else { "Égaliseur actif" });
            }
        }
        "next_preset" | "prev_preset" => {
            let Ok(profiles) = state.engine.list_profiles() else {
                return;
            };
            let Ok(outputs) = state.engine.list_outputs() else {
                return;
            };
            let Some(primary) = outputs.into_iter().find(|o| o.is_primary) else {
                return;
            };
            if profiles.is_empty() {
                return;
            }
            let cur_idx = profiles
                .iter()
                .position(|p| p.id == primary.applied_profile_id)
                .unwrap_or(0);
            let next_idx = if action == "next_preset" {
                (cur_idx + 1) % profiles.len()
            } else {
                (cur_idx + profiles.len() - 1) % profiles.len()
            };
            let target = &profiles[next_idx];
            let _ = state
                .engine
                .save_assignment(primary.info.id, target.id.clone());
            let _ = app.emit("aurix-state-sync", ());
            if show_notif {
                show_osd(app, "Aurix · Preset", &target.name);
            }
        }
        "next_output" => {
            let Ok(outputs) = state.engine.list_outputs() else {
                return;
            };
            let connected: Vec<_> = outputs.into_iter().filter(|o| o.info.is_connected).collect();
            if connected.len() < 2 {
                return;
            }
            let cur_idx = connected.iter().position(|o| o.is_primary).unwrap_or(0);
            let next_out = &connected[(cur_idx + 1) % connected.len()];
            let next_dev = next_out.info.id.clone();
            let next_name = next_out.info.name.clone();
            if let Ok(mut prio) = state.engine.get_priority_list() {
                prio.order.retain(|x| x != &next_dev);
                prio.order.insert(0, next_dev);
                let _ = state.engine.set_priority_list(prio.order);
                refresh_tray_menu(app);
                let _ = app.emit("aurix-state-sync", ());
                if show_notif {
                    show_osd(app, "Aurix · Sortie", &next_name);
                }
            }
        }
        "volume_up" | "volume_down" => {
            let delta = if action == "volume_up" { 0.05 } else { -0.05 };
            if let Ok(outputs) = state.engine.list_outputs() {
                let mut new_pct = 100u32;
                let active: Vec<ActiveOutput> = outputs
                    .into_iter()
                    .filter(|o| o.is_active)
                    .map(|o| {
                        let vol = if o.is_primary {
                            let v = (o.volume + delta).clamp(0.0, 1.0);
                            new_pct = (v * 100.0).round() as u32;
                            v
                        } else {
                            o.volume
                        };
                        ActiveOutput {
                            device_id: o.info.id,
                            profile_id: o.applied_profile_id,
                            volume: vol,
                            muted: o.muted,
                            delay_ms: o.delay_ms,
                        }
                    })
                    .collect();
                if !active.is_empty() {
                    let _ = state.engine.set_active_outputs(active);
                    let _ = app.emit("aurix-state-sync", ());
                    if show_notif {
                        show_osd(app, "Aurix · Volume", &format!("{new_pct}%"));
                    }
                }
            }
        }
        other => {
            // Raccourcis par canal : `strip_mute:<id>`, `strip_vol_up:<id>`, `strip_vol_down:<id>`.
            let (kind, strip_id) = if let Some(id) = other.strip_prefix("strip_mute:") {
                ("mute", id)
            } else if let Some(id) = other.strip_prefix("strip_vol_up:") {
                ("up", id)
            } else if let Some(id) = other.strip_prefix("strip_vol_down:") {
                ("down", id)
            } else {
                return;
            };

            if let Ok(mut channels) = state.engine.get_mixer_channels() {
                let mut osd_msg: Option<(String, String)> = None;
                for ch in &mut channels {
                    if ch.id == strip_id {
                        match kind {
                            "mute" => {
                                ch.muted = !ch.muted;
                                osd_msg = Some((
                                    ch.label.clone(),
                                    if ch.muted { "Muet".into() } else { format!("Actif ({}%)", (ch.volume * 100.0).round() as u32) },
                                ));
                            }
                            "up" => {
                                ch.volume = (ch.volume + 0.10).clamp(0.0, 1.0);
                                ch.muted = false;
                                osd_msg = Some((ch.label.clone(), format!("Volume {}%", (ch.volume * 100.0).round() as u32)));
                            }
                            "down" => {
                                ch.volume = (ch.volume - 0.10).clamp(0.0, 1.0);
                                osd_msg = Some((ch.label.clone(), format!("Volume {}%", (ch.volume * 100.0).round() as u32)));
                            }
                            _ => {}
                        }
                    }
                }
                if let Some((title, detail)) = osd_msg {
                    let _ = state.engine.set_mixer_channels(channels);
                    let _ = app.emit("aurix-state-sync", ());
                    if show_notif {
                        show_osd(app, &format!("Aurix · {title}"), &detail);
                    }
                }
            }
        }
    }
}
