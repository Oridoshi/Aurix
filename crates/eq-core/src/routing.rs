//! Routage audio : liste de priorité, sorties actives, sources et bus (Section 6 & 19.2).

use serde::{Deserialize, Serialize};

use crate::platform::DeviceId;
use crate::profile::ProfileId;

/// Identifiant d'une source audio (en V1 : uniquement le câble virtuel).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceId(pub String);

/// Source audio d'entrée.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: SourceId,
    pub name: String,
}

/// Identifiant d'un bus de mixage (en V1 : un seul bus « Principal »).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BusId(pub String);

/// Bus de mixage (prévu dès la V1 pour accueillir le mixeur par application en V2).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bus {
    pub id: BusId,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub profile_id: Option<ProfileId>,
}

/// Configuration d'une sortie audio active (mono-sortie ou multi-sortie).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveOutput {
    pub device_id: DeviceId,
    pub profile_id: ProfileId,
    pub volume: f32,
    pub delay_ms: f32,
}

/// Liste ordonnée de priorité des périphériques de sortie.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PriorityList {
    pub order: Vec<DeviceId>,
}
