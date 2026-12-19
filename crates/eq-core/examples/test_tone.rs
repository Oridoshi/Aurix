//! Exemple `test_tone` (Étape 5) : joue un signal de test multi-fréquences sur une sortie
//! réelle via `cpal` en appliquant l'EQ temps réel dans le callback audio, et bascule entre
//! plusieurs presets (`Plat` -> `Basses renforcées` -> `Bypass` -> `Gaming (Pas)`) sans clic.
//!
//! Utilisation :
//!   cargo run -p eq-core --example test_tone
//!   cargo run -p eq-core --example test_tone -- <index_sortie_active>

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eq_core::{CurrentPlatform, Engine, Platform, builtin_presets};

fn main() {
    let platform = Arc::new(CurrentPlatform::new());
    let outputs: Vec<_> = platform
        .list_outputs()
        .into_iter()
        .filter(|d| d.is_connected)
        .collect();

    if outputs.is_empty() {
        eprintln!("Aucune sortie audio active détectée.");
        std::process::exit(1);
    }

    println!("Sorties actives disponibles :");
    for (idx, d) in outputs.iter().enumerate() {
        let def = if d.is_default { " [DEFAUT]" } else { "" };
        println!("  [{idx}] {} ({} ch){}", d.name, d.channels, def);
    }

    let selected_idx = std::env::args()
        .nth(1)
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&i| i < outputs.len())
        .unwrap_or_else(|| {
            outputs
                .iter()
                .position(|d| d.is_default)
                .unwrap_or(0)
        });

    let target = &outputs[selected_idx];
    println!(
        "\nLecture du signal de test sur [{}] {}...",
        selected_idx, target.name
    );

    let presets = builtin_presets();
    let flat = presets[0].clone();
    let bass = presets[1].clone();
    let gaming = presets[3].clone();

    let engine = Engine::start(platform);
    let handle = engine.handle();

    if let Err(e) = handle.start_test_tone(target.id.clone(), flat) {
        eprintln!("Impossible de démarrer le flux : {e}");
        engine.stop();
        std::process::exit(1);
    }

    println!("  -> Preset : Plat (1 s)");
    thread::sleep(Duration::from_secs(1));

    println!("  -> Preset : Basses renforcées (1 s)");
    let _ = handle.update_profile(bass);
    thread::sleep(Duration::from_secs(1));

    println!("  -> Bypass activé (1 s)");
    let _ = handle.set_bypass(true);
    thread::sleep(Duration::from_secs(1));

    println!("  -> Bypass désactivé + Preset : Gaming (Pas) (1 s)");
    let _ = handle.set_bypass(false);
    let _ = handle.update_profile(gaming);
    thread::sleep(Duration::from_secs(1));

    println!("Arrêt propre du flux.");
    let _ = handle.stop_output();
    engine.stop();
}
