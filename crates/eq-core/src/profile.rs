//! Modèle de données des profils d'égalisation (graphique et paramétrique).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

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

/// Profil complet d'égalisation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    pub preamp_db: f32,
    pub mode: EqMode,
    pub bands: Vec<Band>,
    /// Réglages optionnels par index de canal (Section 19.1, non exposé en V1).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub channel_overrides: HashMap<u16, Vec<Band>>,
}
