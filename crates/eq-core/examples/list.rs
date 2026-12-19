//! Exemple `list` (Étape 2) : compare les périphériques de sortie WASAPI et cpal,
//! vérifie la correspondance `find_cpal_device` et affiche la liste filtrée `Platform::list_outputs()`.

#[cfg(windows)]
fn main() {
    use cpal::traits::{DeviceTrait, HostTrait};
    use eq_core::platform::windows::{find_cpal_device, is_virtual_cable_name, list_outputs_wasapi};
    use eq_core::{CurrentPlatform, Platform};

    println!("=== 1. Endpoints WASAPI (eRender : ACTIVE | UNPLUGGED | DISABLED) ===");
    let wasapi = match list_outputs_wasapi() {
        Ok(list) => list,
        Err(e) => {
            eprintln!("Erreur list_outputs_wasapi() : {e}");
            std::process::exit(1);
        }
    };

    for (idx, d) in wasapi.iter().enumerate() {
        let cable_tag = if is_virtual_cable_name(&d.name) {
            " [CABLE VIRTUEL - exclu des sorties]"
        } else {
            ""
        };
        let default_tag = if d.is_default { " [DEFAUT]" } else { "" };
        let cpal_match = if d.is_active() {
            match find_cpal_device(&wasapi, &d.id) {
                Some(dev) => match dev.default_output_config() {
                    Ok(cfg) => format!(
                        "cpal OK ({} ch, {} Hz, {:?})",
                        cfg.channels(),
                        cfg.sample_rate().0,
                        cfg.sample_format()
                    ),
                    Err(e) => format!("cpal OK (config indisponible : {e})"),
                },
                None => "cpal NON TROUVE".to_string(),
            }
        } else {
            "inactif".to_string()
        };

        println!(
            "  [{idx}] {:9} | {}{}{} -> {}",
            d.state.as_str(),
            d.name,
            default_tag,
            cable_tag,
            cpal_match
        );
        println!("      ID: {}", d.id);
    }

    println!("\n=== 2. Sorties brutes cpal (default_host) ===");
    match cpal::default_host().output_devices() {
        Ok(devices) => {
            for (idx, dev) in devices.enumerate() {
                let name = dev.name().unwrap_or_else(|_| "<nom inconnu>".into());
                let cfg_str = match dev.default_output_config() {
                    Ok(cfg) => format!(
                        "{} ch, {} Hz, {:?}",
                        cfg.channels(),
                        cfg.sample_rate().0,
                        cfg.sample_format()
                    ),
                    Err(e) => format!("erreur config : {e}"),
                };
                println!("  [{idx}] {name} ({cfg_str})");
            }
        }
        Err(e) => eprintln!("Erreur cpal output_devices() : {e}"),
    }

    println!("\n=== 3. Platform::list_outputs() (filtré, prêt pour Aurix) ===");
    let platform = CurrentPlatform::new();
    let outputs = platform.list_outputs();
    for (idx, info) in outputs.iter().enumerate() {
        println!(
            "  [{idx}] {} | connected={} | default={} | {} ch ({:?}) | id={}",
            info.name, info.is_connected, info.is_default, info.channels, info.layout, info.id.0
        );
    }
}

#[cfg(not(windows))]
fn main() {
    println!("L'exemple `list` WASAPI est spécifique à Windows.");
}
