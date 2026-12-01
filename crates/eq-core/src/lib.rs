//! `eq-core` — Moteur audio système d'Aurix (DSP, routage, profils, plateforme).

pub mod dsp;
pub mod engine;
pub mod platform;
pub mod profile;
pub mod resample;
pub mod routing;
pub mod store;

pub use engine::{Command, Engine, EngineHandle, Event};
pub use platform::{CaptureSource, ChannelLayout, CurrentPlatform, DeviceId, DeviceInfo, Platform};
pub use profile::{Band, BandKind, EqMode, Profile, ProfileId};
pub use routing::{ActiveOutput, Bus, BusId, PriorityList, Source, SourceId};

/// Erreurs principales du moteur audio.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("appareil introuvable : {0}")]
    DeviceNotFound(String),

    #[error("câble virtuel introuvable ou indisponible")]
    VirtualCableUnavailable,

    #[error("erreur audio : {0}")]
    Audio(String),

    #[error("erreur de configuration : {0}")]
    Config(String),

    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] std::io::Error),

    #[error("erreur de sérialisation JSON : {0}")]
    Json(#[from] serde_json::Error),

    #[error("le moteur audio est arrêté")]
    EngineStopped,
}

pub type Result<T> = std::result::Result<T, Error>;
