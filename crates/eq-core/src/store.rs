//! Persistance JSON atomique, versionnée et résiliente (Section 12, 15.4, 17 & 19.2).
//!
//! Fichiers gérés dans `config_dir` (fourni par Tauri `app_config_dir`) :
//! - `settings.json`
//! - `profiles.json`
//! - `assignments.json`
//! - `routing.json`

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::platform::DeviceId;
use crate::profile::{Profile, ProfileId, builtin_presets};
use crate::routing::{ActiveOutput, Bus, BusId, MixerChannel, PriorityList};
use crate::{Error, Result};

/// Version actuelle du schéma de stockage JSON.
pub const STORE_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSetting {
    Auto,
    Fr,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSetting {
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    Tray,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisconnectBehavior {
    FallbackNext,
    Pause,
}

/// Règle d'auto-switch de preset selon une application / un jeu en cours d'exécution.
/// L'ordre dans `Settings.app_preset_rules` définit la priorité (indice 0 = plus prioritaire).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppPresetRule {
    pub exe: String,
    pub label: String,
    pub profile_id: ProfileId,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Application audio épinglée par l'utilisateur sur une sortie (persistée dans `settings.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub exe: String,
    pub name: String,
    pub device_id: DeviceId,
    /// Icône réelle mise en cache (data URL) pour l'afficher même quand l'app est en pause ou fermée.
    #[serde(default)]
    pub icon_data_url: Option<String>,
}

/// Tous les réglages typés de l'application (`settings.json`, Section 15.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: LanguageSetting,
    pub theme: ThemeSetting,
    pub theme_preset: String,
    pub custom_bg: String,
    pub custom_surface: String,
    pub global_accent: String,
    pub device_accents: HashMap<DeviceId, String>,
    pub ui_scale_percent: u8,
    pub compact_mode: bool,
    pub spectrum_style: String,
    pub reduced_motion: bool,
    pub autostart: bool,
    pub start_minimized: bool,
    pub close_action: CloseAction,
    pub notifications_enabled: bool,
    pub sample_rate_hz: u32,
    pub buffer_size_frames: u32,
    pub limiter_enabled: bool,
    pub auto_headroom: bool,
    pub max_band_gain_db: f32,
    pub disconnect_behavior: DisconnectBehavior,
    pub source_device_id: Option<DeviceId>,
    pub shortcuts: HashMap<String, Option<String>>,
    pub hide_offline_devices: bool,
    pub show_priority_panel: bool,
    pub eq_mode: String,
    pub advanced_eq_mode: bool,
    pub pinned_apps: Vec<PinnedApp>,
    pub auto_preset_enabled: bool,
    pub app_preset_rules: Vec<AppPresetRule>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut shortcuts = HashMap::new();
        shortcuts.insert("bypass".into(), Some("Ctrl+Alt+E".into()));
        shortcuts.insert("next_preset".into(), Some("Ctrl+Alt+Right".into()));
        shortcuts.insert("prev_preset".into(), Some("Ctrl+Alt+Left".into()));
        shortcuts.insert("next_output".into(), Some("Ctrl+Alt+S".into()));
        shortcuts.insert("volume_up".into(), None);
        shortcuts.insert("volume_down".into(), None);

        Self {
            language: LanguageSetting::Auto,
            theme: ThemeSetting::Dark,
            theme_preset: "dark".into(),
            custom_bg: "#0f1218".into(),
            custom_surface: "#171b24".into(),
            global_accent: "#FF5E1A".into(),
            device_accents: HashMap::new(),
            ui_scale_percent: 100,
            compact_mode: false,
            spectrum_style: "bars".into(),
            reduced_motion: false,
            autostart: false,
            start_minimized: true,
            close_action: CloseAction::Tray,
            notifications_enabled: true,
            sample_rate_hz: 48_000,
            buffer_size_frames: 256,
            limiter_enabled: true,
            auto_headroom: true,
            max_band_gain_db: 15.0,
            disconnect_behavior: DisconnectBehavior::FallbackNext,
            source_device_id: None,
            shortcuts,
            hide_offline_devices: false,
            show_priority_panel: true,
            eq_mode: "graphic".into(),
            advanced_eq_mode: false,
            pinned_apps: Vec::new(),
            auto_preset_enabled: false,
            app_preset_rules: Vec::new(),
        }
    }
}

/// État persistant du routage (`routing.json`, Section 12 & 19.2).
/// Contient déjà `buses` avec un seul bus « Principal » pour accueillir la V2 sans casse.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingState {
    pub priority_list: PriorityList,
    pub buses: Vec<Bus>,
    pub active_outputs: Vec<ActiveOutput>,
    pub mixer_channels: Vec<MixerChannel>,
}

impl Default for RoutingState {
    fn default() -> Self {
        Self {
            priority_list: PriorityList::default(),
            buses: vec![Bus {
                id: BusId("main".into()),
                name: "Principal".into(),
                volume: 1.0,
                muted: false,
                profile_id: None,
            }],
            active_outputs: Vec::new(),
            mixer_channels: Vec::new(),
        }
    }
}

/// Enveloppe versionnée commune à tous les fichiers JSON du store.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct VersionedEnvelope<T> {
    version: u32,
    data: T,
}

/// Gestionnaire des fichiers de configuration JSON atomiques.
#[derive(Clone, Debug)]
pub struct Store {
    config_dir: PathBuf,
}

impl Store {
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    fn settings_path(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    fn profiles_path(&self) -> PathBuf {
        self.config_dir.join("profiles.json")
    }

    fn assignments_path(&self) -> PathBuf {
        self.config_dir.join("assignments.json")
    }

    fn routing_path(&self) -> PathBuf {
        self.config_dir.join("routing.json")
    }

    pub fn load_settings(&self) -> Settings {
        self.load_or_default(&self.settings_path(), Settings::default)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.save_atomic(&self.settings_path(), settings)
    }

    pub fn load_profiles(&self) -> Vec<Profile> {
        let profiles: Vec<Profile> = self.load_or_default(&self.profiles_path(), builtin_presets);
        if profiles.is_empty() {
            builtin_presets()
        } else {
            profiles
        }
    }

    pub fn save_profiles(&self, profiles: &[Profile]) -> Result<()> {
        for p in profiles {
            p.validate()?;
        }
        self.save_atomic(&self.profiles_path(), &profiles)
    }

    pub fn load_assignments(&self) -> HashMap<DeviceId, ProfileId> {
        self.load_or_default(&self.assignments_path(), HashMap::new)
    }

    pub fn save_assignments(&self, assignments: &HashMap<DeviceId, ProfileId>) -> Result<()> {
        self.save_atomic(&self.assignments_path(), assignments)
    }

    pub fn load_routing(&self) -> RoutingState {
        let mut routing: RoutingState =
            self.load_or_default(&self.routing_path(), RoutingState::default);
        // Garantit la présence d'au moins le bus « Principal » (Section 19.2).
        if routing.buses.is_empty() {
            routing.buses = RoutingState::default().buses;
        }
        routing
    }

    pub fn save_routing(&self, routing: &RoutingState) -> Result<()> {
        self.save_atomic(&self.routing_path(), routing)
    }

    /// Écriture atomique : crée le dossier si besoin, écrit dans `<fichier>.tmp`,
    /// synchronise sur disque puis renomme vers le fichier cible (Section 12).
    fn save_atomic<T: Serialize>(&self, path: &Path, data: &T) -> Result<()> {
        fs::create_dir_all(&self.config_dir)?;
        let envelope = VersionedEnvelope {
            version: STORE_SCHEMA_VERSION,
            data,
        };
        let bytes = serde_json::to_vec_pretty(&envelope)?;

        let tmp_path = path.with_extension("json.tmp");
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        }
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    /// Charge et migre un fichier JSON versionné.
    /// Si le fichier n'existe pas, retourne `default_fn()`.
    /// S'il est corrompu ou illisible, sauvegarde une copie `.corrupt.<ts>.bak`
    /// et repart des valeurs par défaut sans planter (Section 17).
    fn load_or_default<T, F>(&self, path: &Path, default_fn: F) -> T
    where
        T: DeserializeOwned,
        F: FnOnce() -> T,
    {
        if !path.exists() {
            return default_fn();
        }

        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "Lecture impossible, repli sur défaut");
                return default_fn();
            }
        };

        match parse_and_migrate::<T>(&raw) {
            Ok(value) => value,
            Err(e) => {
                warn!(
                    path = %path.display(),
                    error = %e,
                    "Fichier de configuration corrompu : sauvegarde .bak et retour aux valeurs par défaut"
                );
                let _ = backup_corrupt_file(path);
                default_fn()
            }
        }
    }
}

/// Parse un JSON versionné et applique les migrations de schéma nécessaires.
fn parse_and_migrate<T: DeserializeOwned>(raw: &str) -> Result<T> {
    let val: serde_json::Value = serde_json::from_str(raw)?;

    // Format versionné standard `{ "version": N, "data": ... }`
    if let Some(version) = val.get("version").and_then(|v| v.as_u64()) {
        match version as u32 {
            // Migration v0 -> v1 : même structure de `data` complétée par `#[serde(default)]`.
            0 | STORE_SCHEMA_VERSION => {
                let data_val = val
                    .get("data")
                    .cloned()
                    .ok_or_else(|| Error::Config("champ `data` manquant".into()))?;
                Ok(serde_json::from_value(data_val)?)
            }
            other => Err(Error::Config(format!(
                "version de schéma future ou inconnue : {other}"
            ))),
        }
    } else {
        // Migration héritée : fichier brut sans enveloppe `version` -> tente un chargement direct.
        Ok(serde_json::from_value(val)?)
    }
}

/// Déplace un fichier corrompu vers `<nom>.corrupt.<timestamp>.bak`.
fn backup_corrupt_file(path: &Path) -> Result<PathBuf> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let backup_path = path.with_file_name(format!("{file_name}.corrupt.{ts}.bak"));
    fs::rename(path, &backup_path)?;
    Ok(backup_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aurix-store-test-{name}-{ts}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_settings_profiles_assignments_routing() {
        let dir = temp_dir("roundtrip");
        let store = Store::new(dir.clone());

        // Settings
        let mut settings = Settings::default();
        settings.language = LanguageSetting::En;
        settings.theme = ThemeSetting::Light;
        settings.buffer_size_frames = 128;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings(), settings);

        // Profiles
        let presets = builtin_presets();
        store.save_profiles(&presets).unwrap();
        assert_eq!(store.load_profiles().len(), 6);

        // Assignments
        let mut assignments = HashMap::new();
        assignments.insert(DeviceId("dev-1".into()), ProfileId("builtin-gaming".into()));
        store.save_assignments(&assignments).unwrap();
        assert_eq!(store.load_assignments(), assignments);

        // Routing (inclut le bus Principal par défaut)
        let mut routing = RoutingState::default();
        routing.priority_list.order.push(DeviceId("dev-1".into()));
        store.save_routing(&routing).unwrap();
        let loaded_routing = store.load_routing();
        assert_eq!(loaded_routing.priority_list.order.len(), 1);
        assert_eq!(loaded_routing.buses.len(), 1);
        assert_eq!(loaded_routing.buses[0].name, "Principal");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_config_is_backed_up_and_falls_back_to_default() {
        let dir = temp_dir("corrupt");
        let store = Store::new(dir.clone());

        fs::write(dir.join("settings.json"), "{ invalid json !!!").unwrap();
        let loaded = store.load_settings();
        assert_eq!(loaded, Settings::default());

        // Vérifie qu'une sauvegarde .bak a été créée.
        let has_bak = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_bak, "une sauvegarde .corrupt.*.bak doit exister");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_v0_and_unversioned_settings() {
        let dir = temp_dir("migrate");
        let store = Store::new(dir.clone());

        // Cas 1 : enveloppe v0 avec seulement un champ (les autres prennent Default)
        fs::write(
            dir.join("settings.json"),
            r#"{ "version": 0, "data": { "autostart": true } }"#,
        )
        .unwrap();
        let s = store.load_settings();
        assert!(s.autostart);
        assert_eq!(s.sample_rate_hz, 48_000);

        // Cas 2 : fichier brut sans enveloppe version
        fs::write(dir.join("settings.json"), r#"{ "ui_scale_percent": 115 }"#).unwrap();
        let s2 = store.load_settings();
        assert_eq!(s2.ui_scale_percent, 115);

        let _ = fs::remove_dir_all(&dir);
    }
}
