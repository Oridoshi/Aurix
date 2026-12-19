//! Modèle de données des profils d'égalisation, presets intégrés, validation et import/export JSON.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::dsp::biquad_chain::{MAX_BAND_GAIN_DB, MAX_BANDS};
use crate::{Error, Result};

/// Fréquences fixes du mode graphique 10 bandes (Section 4.4).
pub const GRAPHIC_10_FREQS_HZ: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Version actuelle du format JSON d'import/export de presets (Section 11).
pub const PRESET_FORMAT_VERSION: u32 = 1;

/// Identifiant unique d'un profil EQ.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProfileId(pub String);

/// Mode d'affichage / d'édition d'un profil.
/// Le mode graphique est un paramétrique à 10 bandes verrouillées.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqMode {
    Graphic,
    Parametric,
}

/// Type de filtre biquad d'une bande.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandKind {
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
    Notch,
}

/// Une bande d'égalisation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub kind: BandKind,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
    pub enabled: bool,
}

impl Band {
    /// Valide les bornes physiques d'une bande (Section 11).
    pub fn validate(&self) -> Result<()> {
        if !self.freq_hz.is_finite() || !(20.0..=20_000.0).contains(&self.freq_hz) {
            return Err(Error::Config(format!(
                "fréquence hors bornes (20..20000 Hz) : {}",
                self.freq_hz
            )));
        }
        if !self.gain_db.is_finite() || !(-MAX_BAND_GAIN_DB..=MAX_BAND_GAIN_DB).contains(&self.gain_db)
        {
            return Err(Error::Config(format!(
                "gain hors bornes (-{MAX_BAND_GAIN_DB}..+{MAX_BAND_GAIN_DB} dB) : {}",
                self.gain_db
            )));
        }
        if !self.q.is_finite() || !(0.1..=20.0).contains(&self.q) {
            return Err(Error::Config(format!(
                "facteur Q hors bornes (0.1..20.0) : {}",
                self.q
            )));
        }
        Ok(())
    }
}

/// Effets audio inspirés de FxSound (valeurs normalisées 0.0..=10.0, 0 = désactivé).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FxEffects {
    /// Clarté (0..10) : présence et brillance des hautes fréquences.
    pub clarity: f32,
    /// Ambiance (0..10) : élargissement stéréo et spatialisation douce.
    pub ambience: f32,
    /// Boost dynamique (0..10) : compression douce ascendante + gain de rattrapage.
    pub dynamic_boost: f32,
    /// Amplification des basses (0..10) : renforcement profond des graves.
    pub bass_boost: f32,
}

impl FxEffects {
    pub fn validate(&self) -> Result<()> {
        for (label, v) in [
            ("clarity", self.clarity),
            ("ambience", self.ambience),
            ("dynamic_boost", self.dynamic_boost),
            ("bass_boost", self.bass_boost),
        ] {
            if !v.is_finite() || !(0.0..=10.0).contains(&v) {
                return Err(Error::Config(format!(
                    "effet {label} hors bornes (0..10) : {v}"
                )));
            }
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

/// Profil complet d'égalisation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    pub preamp_db: f32,
    pub mode: EqMode,
    pub bands: Vec<Band>,
    /// Effets audio façon FxSound (clarté, ambiance, boost dynamique, basses).
    #[serde(default)]
    pub effects: FxEffects,
    /// Inverse les canaux gauche et droit (utile pour certains casques audio inversés).
    #[serde(default)]
    pub swap_lr: bool,
    /// Balance stéréo gauche/droite (`-1.0` = 100 % gauche, `0.0` = centré, `+1.0` = 100 % droite).
    #[serde(default)]
    pub balance: f32,
    /// Limiteur anti-saturation transparent activé pour ce preset (activé par défaut).
    #[serde(default = "default_true")]
    pub limiter_enabled: bool,
    /// Mode Nuit : compression douce qui remonte les dialogues faibles et adoucit les explosions.
    #[serde(default)]
    pub night_mode: bool,
    /// Réglages optionnels par index de canal (Section 19.1, non exposé en V1).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub channel_overrides: HashMap<u16, Vec<Band>>,
}

impl Profile {
    /// Valide le profil complet avant sauvegarde ou import (Section 11).
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Config("le nom du profil ne peut pas être vide".into()));
        }
        if !self.preamp_db.is_finite()
            || !(-MAX_BAND_GAIN_DB..=MAX_BAND_GAIN_DB).contains(&self.preamp_db)
        {
            return Err(Error::Config(format!(
                "pré-ampli hors bornes (-{MAX_BAND_GAIN_DB}..+{MAX_BAND_GAIN_DB} dB) : {}",
                self.preamp_db
            )));
        }
        if self.bands.is_empty() || self.bands.len() > MAX_BANDS {
            return Err(Error::Config(format!(
                "nombre de bandes invalide (1..={MAX_BANDS}) : {}",
                self.bands.len()
            )));
        }
        for band in &self.bands {
            band.validate()?;
        }
        self.effects.validate()?;
        if !self.balance.is_finite() || !(-1.0..=1.0).contains(&self.balance) {
            return Err(Error::Config(format!(
                "balance hors bornes (-1.0..+1.0) : {}",
                self.balance
            )));
        }
        for bands in self.channel_overrides.values() {
            if bands.len() > MAX_BANDS {
                return Err(Error::Config(format!(
                    "trop de bandes dans channel_overrides (max {MAX_BANDS})"
                )));
            }
            for band in bands {
                band.validate()?;
            }
        }
        Ok(())
    }
}

fn make_10_band_profile(id: &str, name: &str, preamp_db: f32, gains: [f32; 10]) -> Profile {
    let bands = GRAPHIC_10_FREQS_HZ
        .iter()
        .zip(gains)
        .enumerate()
        .map(|(i, (&freq_hz, gain_db))| Band {
            kind: match i {
                0 => BandKind::LowShelf,
                9 => BandKind::HighShelf,
                _ => BandKind::Peaking,
            },
            freq_hz,
            gain_db,
            q: 1.4,
            enabled: true,
        })
        .collect();

    Profile {
        id: ProfileId(id.to_string()),
        name: name.to_string(),
        preamp_db,
        mode: EqMode::Graphic,
        bands,
        effects: FxEffects::default(),
        swap_lr: false,
        balance: 0.0,
        limiter_enabled: true,
        night_mode: false,
        channel_overrides: HashMap::new(),
    }
}

/// Retourne les 6 presets intégrés d'Aurix (Section 11).
pub fn builtin_presets() -> Vec<Profile> {
    vec![
        make_10_band_profile("builtin-flat", "Plat", 0.0, [0.0; 10]),
        make_10_band_profile(
            "builtin-bass",
            "Basses renforcées",
            -2.0,
            [7.5, 6.0, 4.0, 1.5, 0.0, 0.0, 0.5, 1.0, 1.5, 1.0],
        ),
        make_10_band_profile(
            "builtin-voice",
            "Voix",
            0.0,
            [-3.0, -2.0, -1.0, 1.5, 3.5, 4.5, 4.0, 2.0, 0.0, -1.0],
        ),
        make_10_band_profile(
            "builtin-gaming",
            "Gaming (Pas)",
            1.0,
            [-3.5, -2.5, -1.0, 0.0, 1.5, 3.0, 5.5, 6.0, 3.5, 1.0],
        ),
        make_10_band_profile(
            "builtin-music",
            "Musique",
            -1.0,
            [4.0, 3.0, 1.5, 0.0, -0.5, 0.5, 2.0, 3.0, 3.5, 2.5],
        ),
        make_10_band_profile(
            "builtin-movie",
            "Film",
            -1.5,
            [6.0, 4.5, 2.0, 0.5, 2.0, 3.0, 2.5, 1.5, 2.5, 3.0],
        ),
    ]
}

/// Format JSON versionné pour l'export et l'import d'un ou plusieurs presets (Section 11).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresetExportFile {
    pub version: u32,
    pub presets: Vec<Profile>,
}

/// Sérialise un ou plusieurs profils au format JSON versionné (`"version": 1`).
pub fn export_presets_json(profiles: &[Profile]) -> Result<String> {
    for p in profiles {
        p.validate()?;
    }
    let payload = PresetExportFile {
        version: PRESET_FORMAT_VERSION,
        presets: profiles.to_vec(),
    };
    Ok(serde_json::to_string_pretty(&payload)?)
}

/// Parse un fichier preset **FxSound** (`.fac`) en [`Profile`] Aurix.
///
/// Format FxSound `.fac` :
/// - Ligne 3 : nom du preset (ex. `Casquou`, `General`)
/// - `<0|1>: On/Off Flag`
/// - Blocs `Band N` contenant `<freq>: CF` et `<gain>: Boost/Cut`
pub fn parse_fxsound_fac(content: &str) -> Result<Profile> {
    let lines: Vec<&str> = content.lines().map(str::trim).collect();

    // Ligne 3 (index 2) contient le nom du preset dans le format FxSound.
    let name = lines
        .get(2)
        .copied()
        .filter(|l| !l.is_empty() && !l.contains(':'))
        .unwrap_or("FxSound Preset")
        .to_string();

    let mut eq_enabled = true;
    let mut effects = FxEffects::default();
    let mut bands: Vec<Band> = Vec::new();
    let mut cur_cf: Option<f32> = None;
    let mut cur_gain: Option<f32> = None;

    let flush_band = |cf: &mut Option<f32>, gain: &mut Option<f32>, out: &mut Vec<Band>, en: bool| {
        if let (Some(f), Some(g)) = (cf.take(), gain.take()) {
            if f.is_finite() && g.is_finite() && out.len() < MAX_BANDS {
                out.push(Band {
                    kind: BandKind::Peaking,
                    freq_hz: f.clamp(20.0, 20_000.0),
                    gain_db: g.clamp(-15.0, 15.0),
                    q: 1.4,
                    enabled: en,
                });
            }
        }
    };

    for line in &lines {
        if line.is_empty() {
            continue;
        }
        if let Some((val, key)) = line.split_once(':') {
            let key_clean = key.trim();
            let val_clean = val.trim();
            if key_clean.eq_ignore_ascii_case("Main 0") {
                if let Ok(v) = val_clean.parse::<f32>() {
                    effects.clarity = (v / 10.0).clamp(0.0, 10.0);
                }
            } else if key_clean.eq_ignore_ascii_case("Main 1") {
                if let Ok(v) = val_clean.parse::<f32>() {
                    effects.ambience = (v / 10.0).clamp(0.0, 10.0);
                }
            } else if key_clean.eq_ignore_ascii_case("Main 4") {
                if let Ok(v) = val_clean.parse::<f32>() {
                    effects.dynamic_boost = (v / 10.0).clamp(0.0, 10.0);
                }
            } else if key_clean.eq_ignore_ascii_case("Main 5") {
                if let Ok(v) = val_clean.parse::<f32>() {
                    effects.bass_boost = (v / 10.0).clamp(0.0, 10.0);
                }
            } else if key_clean.eq_ignore_ascii_case("On/Off Flag") {
                if let Ok(flag) = val_clean.parse::<i32>() {
                    eq_enabled = flag != 0;
                }
            } else if key_clean.eq_ignore_ascii_case("CF") {
                if let Ok(freq) = val_clean.parse::<f32>() {
                    cur_cf = Some(freq);
                }
            } else if key_clean.eq_ignore_ascii_case("Boost/Cut") {
                if let Ok(gain) = val_clean.parse::<f32>() {
                    cur_gain = Some(gain);
                    flush_band(&mut cur_cf, &mut cur_gain, &mut bands, eq_enabled);
                }
            }
        } else if line.len() >= 5 && line[..5].eq_ignore_ascii_case("Band ") {
            flush_band(&mut cur_cf, &mut cur_gain, &mut bands, eq_enabled);
        }
    }
    flush_band(&mut cur_cf, &mut cur_gain, &mut bands, eq_enabled);

    if bands.is_empty() {
        return Err(Error::Config(
            "fichier FxSound (.fac) invalide : aucune bande EQ trouvée".into(),
        ));
    }

    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let id = ProfileId(format!(
        "fxsound-{}",
        if slug.is_empty() { "preset" } else { slug }
    ));

    let profile = Profile {
        id,
        name,
        preamp_db: 0.0,
        mode: EqMode::Graphic,
        bands,
        effects,
        swap_lr: false,
        balance: 0.0,
        limiter_enabled: true,
        night_mode: false,
        channel_overrides: HashMap::new(),
    };
    profile.validate()?;
    Ok(profile)
}

/// Parse un fichier texte **AutoEQ / EqualizerAPO** (`.txt`) au format standard :
/// ```text
/// Preamp: -6.2 dB
/// Filter 1: ON PK Fc 105 Hz Gain 4.5 dB Q 0.70
/// Filter 2: ON LSC Fc 105 Hz Gain 2.0 dB Q 0.71
/// ```
pub fn parse_autoeq_txt(content: &str) -> Result<Profile> {
    let mut preamp_db = 0.0_f32;
    let mut bands: Vec<Band> = Vec::new();
    let mut name = String::from("AutoEQ");

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            let clean = comment.trim();
            if name == "AutoEQ" && !clean.is_empty() && clean.len() <= 60 {
                name = clean.to_string();
            }
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("preamp:") {
            if let Some(rest) = line.split_once(':').map(|(_, r)| r) {
                if let Some(num_tok) = rest.split_whitespace().next() {
                    if let Ok(v) = num_tok.replace(',', ".").parse::<f32>() {
                        preamp_db = v.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB);
                    }
                }
            }
            continue;
        }
        if lower.starts_with("filter") {
            let Some((_, body)) = line.split_once(':') else {
                continue;
            };
            let tokens: Vec<&str> = body.split_whitespace().collect();
            if tokens.len() < 4 {
                continue;
            }
            let enabled = !tokens[0].eq_ignore_ascii_case("off");
            let kind = match tokens[1].to_ascii_uppercase().as_str() {
                "PK" | "PEQ" => BandKind::Peaking,
                "LS" | "LSC" | "LSQ" => BandKind::LowShelf,
                "HS" | "HSC" | "HSQ" => BandKind::HighShelf,
                "LP" | "LPQ" => BandKind::LowPass,
                "HP" | "HPQ" => BandKind::HighPass,
                "NO" | "NOTCH" => BandKind::Notch,
                _ => continue,
            };

            let mut freq_hz: Option<f32> = None;
            let mut gain_db: f32 = 0.0;
            let mut q: f32 = 1.4;

            let mut i = 2;
            while i < tokens.len() {
                let tok = tokens[i];
                if tok.eq_ignore_ascii_case("fc") && i + 1 < tokens.len() {
                    if let Ok(v) = tokens[i + 1].replace(',', ".").parse::<f32>() {
                        freq_hz = Some(v.clamp(20.0, 20_000.0));
                    }
                    i += 2;
                } else if tok.eq_ignore_ascii_case("gain") && i + 1 < tokens.len() {
                    if let Ok(v) = tokens[i + 1].replace(',', ".").parse::<f32>() {
                        gain_db = v.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB);
                    }
                    i += 2;
                } else if tok.eq_ignore_ascii_case("q") && i + 1 < tokens.len() {
                    if let Ok(v) = tokens[i + 1].replace(',', ".").parse::<f32>() {
                        q = v.clamp(0.1, 20.0);
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }

            if let Some(fc) = freq_hz {
                if bands.len() < MAX_BANDS {
                    bands.push(Band {
                        kind,
                        freq_hz: fc,
                        gain_db,
                        q,
                        enabled,
                    });
                }
            }
        }
    }

    if bands.is_empty() {
        return Err(Error::Config(
            "fichier AutoEQ / EqualizerAPO invalide : aucun filtre trouvé".into(),
        ));
    }

    bands.sort_by(|a, b| a.freq_hz.total_cmp(&b.freq_hz));

    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let id = ProfileId(format!(
        "autoeq-{}",
        if slug.is_empty() { "preset" } else { slug }
    ));

    let profile = Profile {
        id,
        name,
        preamp_db,
        mode: EqMode::Parametric,
        bands,
        effects: FxEffects::default(),
        swap_lr: false,
        balance: 0.0,
        limiter_enabled: true,
        night_mode: false,
        channel_overrides: HashMap::new(),
    };
    profile.validate()?;
    Ok(profile)
}

/// Importe et valide des presets depuis un JSON versionné Aurix, un `.fac` FxSound ou un `.txt` AutoEQ.
/// Résout automatiquement les conflits de noms et d'identifiants par rapport à `existing`.
pub fn import_presets_json(content: &str, existing: &[Profile]) -> Result<Vec<Profile>> {
    #[derive(Deserialize)]
    struct SinglePresetFile {
        version: u32,
        preset: Profile,
    }

    let trimmed = content.trim_start();
    let raw_presets = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let (version, presets) =
            if let Ok(multi) = serde_json::from_str::<PresetExportFile>(content) {
                (multi.version, multi.presets)
            } else if let Ok(single) = serde_json::from_str::<SinglePresetFile>(content) {
                (single.version, vec![single.preset])
            } else {
                return Err(Error::Config("format JSON de preset invalide".into()));
            };

        if version != PRESET_FORMAT_VERSION {
            return Err(Error::Config(format!(
                "version de preset non supportée : {version} (attendu {PRESET_FORMAT_VERSION})"
            )));
        }
        presets
    } else if content.contains(": CF") && content.contains(": Boost/Cut") {
        vec![parse_fxsound_fac(content)?]
    } else if content.lines().any(|l| {
        let t = l.trim().to_ascii_lowercase();
        t.starts_with("filter") && t.contains("fc")
    }) {
        vec![parse_autoeq_txt(content)?]
    } else {
        return Err(Error::Config(
            "format de preset non reconnu (attendu JSON Aurix, .fac FxSound ou .txt AutoEQ)".into(),
        ));
    };

    if raw_presets.is_empty() {
        return Err(Error::Config("le fichier ne contient aucun preset".into()));
    }

    let mut used_names: HashSet<String> = existing
        .iter()
        .map(|p| p.name.to_lowercase())
        .collect();
    let mut used_ids: HashSet<String> = existing.iter().map(|p| p.id.0.clone()).collect();

    let mut imported = Vec::with_capacity(raw_presets.len());
    for mut profile in raw_presets {
        profile.validate()?;

        // Résolution des conflits de nom : "Musique" -> "Musique (2)", etc.
        let base_name = profile.name.trim().to_string();
        let mut candidate_name = base_name.clone();
        let mut suffix = 2u32;
        while used_names.contains(&candidate_name.to_lowercase()) {
            candidate_name = format!("{base_name} ({suffix})");
            suffix += 1;
        }
        profile.name = candidate_name.clone();
        used_names.insert(candidate_name.to_lowercase());

        // Résolution des conflits d'ID.
        let base_id = if profile.id.0.trim().is_empty() {
            "imported".to_string()
        } else {
            profile.id.0.clone()
        };
        let mut candidate_id = base_id.clone();
        let mut id_suffix = 2u32;
        while used_ids.contains(&candidate_id) {
            candidate_id = format!("{base_id}-{id_suffix}");
            id_suffix += 1;
        }
        profile.id = ProfileId(candidate_id.clone());
        used_ids.insert(candidate_id);

        imported.push(profile);
    }

    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_presets_are_valid() {
        let presets = builtin_presets();
        assert_eq!(presets.len(), 6);
        for p in &presets {
            p.validate().expect("preset intégré invalide");
            assert_eq!(p.bands.len(), 10);
        }
    }

    #[test]
    fn export_and_import_resolves_name_and_id_conflicts() {
        let existing = builtin_presets();
        let json = export_presets_json(&existing[..2]).unwrap();
        let imported = import_presets_json(&json, &existing).unwrap();

        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].name, "Plat (2)");
        assert_eq!(imported[0].id.0, "builtin-flat-2");
        assert_eq!(imported[1].name, "Basses renforcées (2)");
    }

    #[test]
    fn imports_fxsound_fac_preset_with_custom_frequencies() {
        let fac = "\
CLASS1 : Effect Type
9: Version
Casquou
0: Double Params Flag
10: Number of EQ Bands
1: On/Off Flag
Band 1
   62.5: CF
   5.98425: Boost/Cut
Band 2
   100.2: CF
   9: Boost/Cut
Band 3
   386.86: CF
   -1: Boost/Cut
";
        let existing = builtin_presets();
        let imported = import_presets_json(fac, &existing).unwrap();
        assert_eq!(imported.len(), 1);
        let p = &imported[0];
        assert_eq!(p.name, "Casquou");
        assert_eq!(p.id.0, "fxsound-casquou");
        assert_eq!(p.bands.len(), 3);
        assert!((p.bands[0].freq_hz - 62.5).abs() < 0.01);
        assert!((p.bands[0].gain_db - 5.98425).abs() < 0.001);
        assert!((p.bands[1].freq_hz - 100.2).abs() < 0.01);
        assert!((p.bands[2].gain_db - (-1.0)).abs() < 0.001);
    }

    #[test]
    fn import_rejects_out_of_bounds_values() {
        let mut bad = builtin_presets().remove(0);
        bad.bands[0].gain_db = 25.0; // > 15 dB
        let payload = serde_json::to_string(&PresetExportFile {
            version: 1,
            presets: vec![bad],
        })
        .unwrap();
        assert!(import_presets_json(&payload, &[]).is_err());

        let mut bad_freq = builtin_presets().remove(0);
        bad_freq.bands[0].freq_hz = 5.0; // < 20 Hz
        let payload = serde_json::to_string(&PresetExportFile {
            version: 1,
            presets: vec![bad_freq],
        })
        .unwrap();
        assert!(import_presets_json(&payload, &[]).is_err());
    }

    #[test]
    fn imports_autoeq_equalizer_apo_txt_preset() {
        let txt = "\
# Sennheiser HD 650
Preamp: -6.2 dB
Filter 1: ON LSC Fc 105 Hz Gain 4.5 dB Q 0.70
Filter 2: ON PK Fc 240 Hz Gain -2.1 dB Q 1.15
Filter 3: OFF HSC Fc 10000 Hz Gain 1.5 dB Q 0.71
";
        let imported = import_presets_json(txt, &builtin_presets()).unwrap();
        assert_eq!(imported.len(), 1);
        let p = &imported[0];
        assert_eq!(p.name, "Sennheiser HD 650");
        assert_eq!(p.mode, EqMode::Parametric);
        assert!((p.preamp_db - (-6.2)).abs() < 0.01);
        assert_eq!(p.bands.len(), 3);
        assert_eq!(p.bands[0].kind, BandKind::LowShelf);
        assert!((p.bands[0].freq_hz - 105.0).abs() < 0.01);
        assert_eq!(p.bands[1].kind, BandKind::Peaking);
        assert!(!p.bands[2].enabled);
    }
}
