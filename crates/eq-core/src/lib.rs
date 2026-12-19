//! `eq-core` — Moteur audio système d'Aurix (DSP, routage, profils, plateforme).

pub mod dsp;
pub mod engine;
pub mod platform;
pub mod profile;
pub mod resample;
pub mod routing;
pub mod store;

pub use engine::{
    AudioHealth, BandPatch, CapturedAppEntry, Command, Engine, EngineHandle, Event, OutputStatus,
};
pub use platform::{
    AudioAppInfo, CableStatus, CaptureSource, ChannelLayout, CurrentPlatform, DeviceId, DeviceInfo,
    LoopbackGuard, Platform, ProcessLoopbackMode,
};
pub use profile::{
    Band, BandKind, EqMode, FxEffects, GRAPHIC_10_FREQS_HZ, PRESET_FORMAT_VERSION,
    PresetExportFile, Profile, ProfileId, builtin_presets, export_presets_json,
    import_presets_json,
};
pub use resample::{AdaptiveResampler, ClockDriftController};
pub use routing::{
    ActiveOutput, AssignmentState, Bus, BusId, MixerChannel, PriorityList, Source, SourceId,
};
pub use store::{
    AppPresetRule, CloseAction, DisconnectBehavior, LanguageSetting, RoutingState,
    STORE_SCHEMA_VERSION, Settings, Store, ThemeSetting,
};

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
