//! Routage audio : liste de priorité, assignations/aperçus par appareil, sorties actives,
//! sources et bus (Section 5, 6 & 19.2).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::platform::{DeviceId, DeviceInfo};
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveOutput {
    pub device_id: DeviceId,
    pub profile_id: ProfileId,
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    pub delay_ms: f32,
}

fn default_ducking_amount() -> f32 {
    0.5
}

/// Tranche indépendante du mixeur V2 : plusieurs tranches peuvent cibler le même
/// périphérique physique (ex. Principal + canal Spotify sur le même casque), chacune avec
/// son propre EQ, son volume, son mute, son ducking et ses applications isolées (`app_exes`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerChannel {
    pub id: String,
    pub device_id: DeviceId,
    pub label: String,
    pub is_primary: bool,
    pub profile_id: ProfileId,
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    pub delay_ms: f32,
    #[serde(default)]
    pub app_exes: Vec<String>,
    /// Active le ducking automatique : dès que cette tranche dépasse le seuil vocal,
    /// les autres tranches (ex. Principal / musique / jeu) sont doucement atténuées.
    #[serde(default)]
    pub ducking_enabled: bool,
    /// Intensité d'atténuation appliquée aux autres tranches (`0.1..=0.9`, ex. `0.5` = -50 %).
    #[serde(default = "default_ducking_amount")]
    pub ducking_amount: f32,
}

/// Liste ordonnée de priorité des périphériques de sortie (Section 6).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityList {
    pub order: Vec<DeviceId>,
}

impl PriorityList {
    /// Synchronise la liste avec les appareils actuellement connus de l'OS.
    /// Les nouveaux appareils sont **toujours ajoutés tout en bas** (jamais au-dessus des existants).
    /// Les appareils débranchés restent dans la liste.
    /// Retourne les IDs nouvellement ajoutés.
    pub fn sync_devices(&mut self, devices: &[DeviceInfo]) -> Vec<DeviceId> {
        let existing: HashSet<&DeviceId> = self.order.iter().collect();
        let mut newly_added = Vec::new();
        for d in devices {
            if !existing.contains(&d.id) {
                newly_added.push(d.id.clone());
            }
        }
        self.order.extend(newly_added.iter().cloned());
        newly_added
    }

    /// Choisit le premier appareil de la liste actuellement branché et actif (Section 6).
    pub fn pick(&self, devices: &[DeviceInfo]) -> Option<DeviceId> {
        let connected: HashSet<&DeviceId> = devices
            .iter()
            .filter(|d| d.is_connected)
            .map(|d| &d.id)
            .collect();

        self.order
            .iter()
            .find(|id| connected.contains(id))
            .cloned()
    }

    /// Remplace l'ordre de priorité (conserve en fin de liste les éventuels IDs déjà connus
    /// non présents dans `new_order`).
    pub fn set_order(&mut self, new_order: Vec<DeviceId>) {
        let mut seen = HashSet::new();
        let mut merged = Vec::with_capacity(self.order.len().max(new_order.len()));
        for id in new_order {
            if seen.insert(id.clone()) {
                merged.push(id);
            }
        }
        for id in &self.order {
            if seen.insert(id.clone()) {
                merged.push(id.clone());
            }
        }
        self.order = merged;
    }

    /// Retire un appareil débranché de la liste (« Oublier »).
    pub fn forget(&mut self, id: &DeviceId) -> bool {
        let before = self.order.len();
        self.order.retain(|x| x != id);
        self.order.len() != before
    }
}

/// Gestion séparée des profils **enregistrés** et des profils en **aperçu** par sortie (Section 5).
#[derive(Clone, Debug, Default)]
pub struct AssignmentState {
    pub saved: HashMap<DeviceId, ProfileId>,
    pub previews: HashMap<DeviceId, ProfileId>,
}

impl AssignmentState {
    pub fn from_saved(saved: HashMap<DeviceId, ProfileId>) -> Self {
        Self {
            saved,
            previews: HashMap::new(),
        }
    }

    pub fn saved_for(&self, device_id: &DeviceId) -> Option<&ProfileId> {
        self.saved.get(device_id)
    }

    /// Profil effectivement appliqué : aperçu en cours, sinon enregistré, sinon `fallback`.
    pub fn applied_for(&self, device_id: &DeviceId, fallback: &ProfileId) -> ProfileId {
        self.previews
            .get(device_id)
            .or_else(|| self.saved.get(device_id))
            .cloned()
            .unwrap_or_else(|| fallback.clone())
    }

    pub fn is_previewing(&self, device_id: &DeviceId) -> bool {
        match self.previews.get(device_id) {
            Some(preview) => self.saved.get(device_id) != Some(preview),
            None => false,
        }
    }

    /// Applique temporairement `profile_id` sur `device_id` sans modifier l'assignation enregistrée.
    pub fn preview(&mut self, device_id: DeviceId, profile_id: ProfileId) {
        self.previews.insert(device_id, profile_id);
    }

    /// Annule l'aperçu en cours pour `device_id` (retour au profil enregistré).
    pub fn cancel_preview(&mut self, device_id: &DeviceId) {
        self.previews.remove(device_id);
    }

    /// Annule tous les aperçus (ex. au changement de sortie principale).
    pub fn clear_all_previews(&mut self) {
        self.previews.clear();
    }

    /// Enregistre définitivement `profile_id` pour `device_id` et clôt l'aperçu.
    pub fn save_assignment(&mut self, device_id: DeviceId, profile_id: ProfileId) {
        self.previews.remove(&device_id);
        self.saved.insert(device_id, profile_id);
    }

    /// Supprime l'assignation enregistrée de `device_id`.
    pub fn clear_assignment(&mut self, device_id: &DeviceId) {
        self.previews.remove(device_id);
        self.saved.remove(device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::ChannelLayout;

    fn dev(id: &str, connected: bool) -> DeviceInfo {
        DeviceInfo {
            id: DeviceId(id.into()),
            name: id.into(),
            is_default: false,
            is_connected: connected,
            channels: if connected { 2 } else { 0 },
            layout: ChannelLayout::from_channels(if connected { 2 } else { 0 }),
        }
    }

    #[test]
    fn priority_list_appends_new_devices_at_bottom_and_picks_first_connected() {
        let mut prio = PriorityList {
            order: vec![DeviceId("headset".into()), DeviceId("speakers".into())],
        };

        // Un nouvel appareil branché ("hdmi") est ajouté tout en bas, jamais au-dessus.
        let devices = vec![
            dev("headset", false),
            dev("speakers", true),
            dev("hdmi", true),
        ];
        let added = prio.sync_devices(&devices);
        assert_eq!(added, vec![DeviceId("hdmi".into())]);
        assert_eq!(
            prio.order,
            vec![
                DeviceId("headset".into()),
                DeviceId("speakers".into()),
                DeviceId("hdmi".into()),
            ]
        );

        // headset est débranché -> speakers gagne (jamais hdmi qui est en bas).
        assert_eq!(prio.pick(&devices), Some(DeviceId("speakers".into())));

        // headset revient -> headset reprend la main car il est #1.
        let devices_back = vec![
            dev("headset", true),
            dev("speakers", true),
            dev("hdmi", true),
        ];
        assert_eq!(prio.pick(&devices_back), Some(DeviceId("headset".into())));
    }

    #[test]
    fn assignment_preview_does_not_overwrite_saved_until_committed() {
        let mut state = AssignmentState::default();
        let dev_b = DeviceId("b".into());
        let prof_a = ProfileId("a".into());
        let prof_b = ProfileId("b".into());
        let flat = ProfileId("flat".into());

        state.save_assignment(dev_b.clone(), prof_b.clone());
        assert_eq!(state.applied_for(&dev_b, &flat), prof_b);
        assert!(!state.is_previewing(&dev_b));

        // Aperçu du profil A sur B
        state.preview(dev_b.clone(), prof_a.clone());
        assert!(state.is_previewing(&dev_b));
        assert_eq!(state.applied_for(&dev_b, &flat), prof_a);
        assert_eq!(state.saved_for(&dev_b), Some(&prof_b));

        // Annulation -> retour au profil B
        state.cancel_preview(&dev_b);
        assert!(!state.is_previewing(&dev_b));
        assert_eq!(state.applied_for(&dev_b, &flat), prof_b);

        // Aperçu puis enregistrement définitif
        state.preview(dev_b.clone(), prof_a.clone());
        state.save_assignment(dev_b.clone(), prof_a.clone());
        assert!(!state.is_previewing(&dev_b));
        assert_eq!(state.saved_for(&dev_b), Some(&prof_a));
    }
}
