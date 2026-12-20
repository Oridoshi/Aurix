//! Thread moteur (`engine`) : possède tous les flux audio (`cpal::Stream`, non `Send`),
//! gère la liste de priorité, les profils, les assignations/aperçus, le multi-sortie,
//! la capture du câble virtuel, le watcher d'appareils et le thread spectre FFT.
//!
//! Règles temps réel strictes (Section 4.2 & 17) :
//! - Aucun `cpal::Stream` ni `cpal::Device` n'est jamais stocké dans l'état Tauri.
//! - Dans un callback audio `cpal` : aucune allocation, aucun `Mutex`, aucun log, aucun I/O.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{Receiver, Sender, bounded, select, unbounded};
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::dsp::{
    CompiledProfile, DelayLine, EqProcessor, FFT_SIZE, MixMatrix, SharedProfile, SpectrumAnalyzer,
    shared_profile,
};
use crate::platform::{
    AudioAppInfo, CableStatus, DeviceId, DeviceInfo, DeviceNotif, LoopbackGuard, Platform,
    ProcessLoopbackMode,
};
use crate::profile::{
    BandKind, EqMode, Profile, ProfileId, builtin_presets, export_presets_json,
    import_presets_json,
};
use crate::routing::{ActiveOutput, AssignmentState, MixerChannel, PriorityList};
use crate::store::{RoutingState, Settings, Store};
use crate::{Error, Result};

/// État complet d'une sortie exposé à l'interface (Section 14).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputStatus {
    pub info: DeviceInfo,
    pub is_primary: bool,
    pub is_active: bool,
    pub saved_profile_id: Option<ProfileId>,
    pub applied_profile_id: ProfileId,
    pub is_preview: bool,
    pub volume: f32,
    pub muted: bool,
    pub delay_ms: f32,
}

/// Patch temps réel d'une bande d'égalisation (Section 14 : `set_band`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BandPatch {
    pub freq_hz: Option<f32>,
    pub gain_db: Option<f32>,
    pub q: Option<f32>,
    pub kind: Option<BandKind>,
    pub enabled: Option<bool>,
}

/// Application actuellement capturée par le moteur audio (pour la carte Activité en direct).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapturedAppEntry {
    pub exe: String,
    pub name: String,
    pub strip_id: String,
    pub strip_label: String,
    #[serde(default)]
    pub icon_data_url: Option<String>,
}

/// Instantané lisible de l'état du moteur audio (page d'Accueil & diagnostic).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioHealth {
    /// `"v2_process"` | `"v1_cable"` | `"idle"`
    pub mode: String,
    pub active_output_name: Option<String>,
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub buffer_cushion_ms: u32,
    pub cable_default: bool,
    pub captured_apps: Vec<CapturedAppEntry>,
}

/// Commandes envoyées vers le thread engine.
#[derive(Debug)]
pub enum Command {
    ListOutputs(Sender<Vec<OutputStatus>>),
    ListProfiles(Sender<Vec<Profile>>),
    SaveProfile {
        profile: Profile,
        reply: Sender<Result<()>>,
    },
    DeleteProfile {
        id: ProfileId,
        reply: Sender<Result<()>>,
    },
    DuplicateProfile {
        id: ProfileId,
        reply: Sender<Result<Profile>>,
    },
    ReorderProfiles {
        order: Vec<ProfileId>,
        reply: Sender<Result<()>>,
    },
    GetAssignments(Sender<HashMap<DeviceId, ProfileId>>),
    SaveAssignment {
        device_id: DeviceId,
        profile_id: ProfileId,
        reply: Sender<Result<()>>,
    },
    ClearAssignment {
        device_id: DeviceId,
        reply: Sender<Result<()>>,
    },
    PreviewProfile {
        device_id: DeviceId,
        profile_id: ProfileId,
        reply: Sender<Result<()>>,
    },
    CancelPreview {
        device_id: DeviceId,
        reply: Sender<Result<()>>,
    },
    GetPriorityList(Sender<PriorityList>),
    SetPriorityList {
        order: Vec<DeviceId>,
        reply: Sender<Result<()>>,
    },
    ForgetDevice {
        device_id: DeviceId,
        reply: Sender<Result<()>>,
    },
    SetActiveOutputs {
        outputs: Vec<ActiveOutput>,
        reply: Sender<Result<()>>,
    },
    /// V2 : met à jour la liste complète des tranches du mixeur (plusieurs tranches
    /// peuvent partager le même appareil physique avec des apps isolées et des EQ indépendants).
    SetMixerChannels {
        channels: Vec<MixerChannel>,
        reply: Sender<Result<()>>,
    },
    /// V2 : retourne les tranches sauvegardées du mixeur.
    GetMixerChannels(Sender<Vec<MixerChannel>>),
    /// V2 : modifie une bande uniquement sur la tranche `strip_id` (sans toucher les autres tranches).
    SetStripBand {
        strip_id: String,
        band_index: usize,
        patch: BandPatch,
    },
    /// V2 : modifie le pré-ampli uniquement sur la tranche `strip_id`.
    SetStripPreamp {
        strip_id: String,
        preamp_db: f32,
    },
    /// V2 : applique un profil complet sur la tranche `strip_id`.
    SetStripProfile {
        strip_id: String,
        profile: Profile,
    },
    SetBand {
        device_id: DeviceId,
        band_index: usize,
        patch: BandPatch,
    },
    SetPreamp {
        device_id: DeviceId,
        preamp_db: f32,
    },
    SetEqMode {
        profile_id: ProfileId,
        mode: EqMode,
        reply: Sender<Result<()>>,
    },
    SetBypass(bool),
    GetBypass(Sender<bool>),
    ImportPresets {
        json: String,
        reply: Sender<Result<Vec<Profile>>>,
    },
    ExportPresets {
        ids: Vec<ProfileId>,
        reply: Sender<Result<String>>,
    },
    GetSettings(Sender<Settings>),
    SetSettings {
        settings: Settings,
        reply: Sender<Result<()>>,
    },
    CableStatus(Sender<CableStatus>),
    GetAudioHealth(Sender<AudioHealth>),
    ListAudioApps(Sender<Vec<AudioAppInfo>>),
    SetAudioAppVolume {
        exe: String,
        volume: f32,
    },
    SetSpectrumActive(bool),
    PlayLrTest {
        strip_id: String,
    },
    StartTestTone {
        device_id: DeviceId,
        profile: Profile,
        reply: Sender<Result<()>>,
    },
    StartCapture {
        output_device_id: DeviceId,
        profile: Profile,
        reply: Sender<Result<()>>,
    },
    UpdateProfile(Profile),
    StopOutput,
    Shutdown(Option<Sender<()>>),
}

/// Événements émis par le thread engine vers l'interface (Section 14).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    DevicesChanged {
        outputs: Vec<OutputStatus>,
    },
    OutputSwitched {
        from: Option<DeviceId>,
        to: Option<DeviceId>,
        reason: String,
    },
    CableStatusChanged {
        status: CableStatus,
    },
    SettingsChanged {
        settings: Settings,
    },
    Spectrum {
        bins: Vec<f32>,
    },
    Levels {
        levels: HashMap<String, f32>,
    },
    Error {
        message: String,
    },
}

/// Poignée légère et clonable pour envoyer des commandes à l'[`Engine`].
/// C'est le seul objet stocké dans l'état Tauri (`src-tauri/src/state.rs`).
#[derive(Clone)]
pub struct EngineHandle {
    cmd_tx: Sender<Command>,
}

impl EngineHandle {
    pub fn send(&self, cmd: Command) -> Result<()> {
        self.cmd_tx.send(cmd).map_err(|_| Error::EngineStopped)
    }

    pub fn list_outputs(&self) -> Result<Vec<OutputStatus>> {
        let (tx, rx) = bounded(1);
        self.send(Command::ListOutputs(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        let (tx, rx) = bounded(1);
        self.send(Command::ListProfiles(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn save_profile(&self, profile: Profile) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SaveProfile { profile, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn delete_profile(&self, id: ProfileId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::DeleteProfile { id, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn duplicate_profile(&self, id: ProfileId) -> Result<Profile> {
        let (tx, rx) = bounded(1);
        self.send(Command::DuplicateProfile { id, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn reorder_profiles(&self, order: Vec<ProfileId>) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::ReorderProfiles { order, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn get_assignments(&self) -> Result<HashMap<DeviceId, ProfileId>> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetAssignments(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn save_assignment(&self, device_id: DeviceId, profile_id: ProfileId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SaveAssignment {
            device_id,
            profile_id,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn clear_assignment(&self, device_id: DeviceId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::ClearAssignment {
            device_id,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn preview_profile(&self, device_id: DeviceId, profile_id: ProfileId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::PreviewProfile {
            device_id,
            profile_id,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn cancel_preview(&self, device_id: DeviceId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::CancelPreview {
            device_id,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn get_priority_list(&self) -> Result<PriorityList> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetPriorityList(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn set_priority_list(&self, order: Vec<DeviceId>) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SetPriorityList { order, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn forget_device(&self, device_id: DeviceId) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::ForgetDevice {
            device_id,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn set_active_outputs(&self, outputs: Vec<ActiveOutput>) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SetActiveOutputs { outputs, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn set_mixer_channels(&self, channels: Vec<MixerChannel>) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SetMixerChannels {
            channels,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn set_strip_band(
        &self,
        strip_id: String,
        band_index: usize,
        patch: BandPatch,
    ) -> Result<()> {
        self.send(Command::SetStripBand {
            strip_id,
            band_index,
            patch,
        })
    }

    pub fn get_mixer_channels(&self) -> Result<Vec<MixerChannel>> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetMixerChannels(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn set_strip_preamp(&self, strip_id: String, preamp_db: f32) -> Result<()> {
        self.send(Command::SetStripPreamp {
            strip_id,
            preamp_db,
        })
    }

    pub fn set_strip_profile(&self, strip_id: String, profile: Profile) -> Result<()> {
        self.send(Command::SetStripProfile { strip_id, profile })
    }

    pub fn set_band(&self, device_id: DeviceId, band_index: usize, patch: BandPatch) -> Result<()> {
        self.send(Command::SetBand {
            device_id,
            band_index,
            patch,
        })
    }

    pub fn set_preamp(&self, device_id: DeviceId, preamp_db: f32) -> Result<()> {
        self.send(Command::SetPreamp {
            device_id,
            preamp_db,
        })
    }

    pub fn set_eq_mode(&self, profile_id: ProfileId, mode: EqMode) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SetEqMode {
            profile_id,
            mode,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn set_bypass(&self, enabled: bool) -> Result<()> {
        self.send(Command::SetBypass(enabled))
    }

    pub fn get_bypass(&self) -> Result<bool> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetBypass(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn import_presets(&self, json: String) -> Result<Vec<Profile>> {
        let (tx, rx) = bounded(1);
        self.send(Command::ImportPresets { json, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn export_presets(&self, ids: Vec<ProfileId>) -> Result<String> {
        let (tx, rx) = bounded(1);
        self.send(Command::ExportPresets { ids, reply: tx })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn get_settings(&self) -> Result<Settings> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetSettings(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::SetSettings {
            settings,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn cable_status(&self) -> Result<CableStatus> {
        let (tx, rx) = bounded(1);
        self.send(Command::CableStatus(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn get_audio_health(&self) -> Result<AudioHealth> {
        let (tx, rx) = bounded(1);
        self.send(Command::GetAudioHealth(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn list_audio_apps(&self) -> Result<Vec<AudioAppInfo>> {
        let (tx, rx) = bounded(1);
        self.send(Command::ListAudioApps(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn set_audio_app_volume(&self, exe: String, volume: f32) -> Result<()> {
        self.send(Command::SetAudioAppVolume { exe, volume })
    }

    pub fn set_spectrum_active(&self, active: bool) -> Result<()> {
        self.send(Command::SetSpectrumActive(active))
    }

    pub fn play_lr_test(&self, strip_id: String) -> Result<()> {
        self.send(Command::PlayLrTest { strip_id })
    }

    pub fn start_test_tone(&self, device_id: DeviceId, profile: Profile) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::StartTestTone {
            device_id,
            profile,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn start_capture(&self, output_device_id: DeviceId, profile: Profile) -> Result<()> {
        let (tx, rx) = bounded(1);
        self.send(Command::StartCapture {
            output_device_id,
            profile,
            reply: tx,
        })?;
        rx.recv().map_err(|_| Error::EngineStopped)?
    }

    pub fn update_profile(&self, profile: Profile) -> Result<()> {
        self.send(Command::UpdateProfile(profile))
    }

    pub fn stop_output(&self) -> Result<()> {
        self.send(Command::StopOutput)
    }

    pub fn shutdown(&self) -> Result<()> {
        self.send(Command::Shutdown(None))
    }

    /// Arrête le moteur et attend la restauration du périphérique Windows par défaut (max 600 ms).
    pub fn shutdown_sync(&self) {
        let (tx, rx) = bounded(1);
        if self.send(Command::Shutdown(Some(tx))).is_ok() {
            let _ = rx.recv_timeout(Duration::from_millis(600));
        }
    }
}

/// Moteur audio exécuté sur un thread dédié.
pub struct Engine {
    handle: EngineHandle,
    event_rx: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Démarre le thread moteur sans persistance disque (pratique pour les tests).
    pub fn start(platform: Arc<dyn Platform>) -> Self {
        Self::start_inner(platform, None)
    }

    /// Démarre le thread moteur avec persistance JSON atomique via [`Store`].
    pub fn start_with_store(platform: Arc<dyn Platform>, store: Store) -> Self {
        Self::start_inner(platform, Some(store))
    }

    fn start_inner(platform: Arc<dyn Platform>, store: Option<Store>) -> Self {
        let (cmd_tx, cmd_rx) = unbounded::<Command>();
        let (event_tx, event_rx) = unbounded::<Event>();

        let thread = thread::Builder::new()
            .name("aurix-engine".into())
            .spawn(move || {
                run_engine_loop(platform, store, cmd_rx, event_tx);
            })
            .expect("impossible de démarrer le thread aurix-engine");

        Self {
            handle: EngineHandle { cmd_tx },
            event_rx,
            thread: Some(thread),
        }
    }

    pub fn handle(&self) -> EngineHandle {
        self.handle.clone()
    }

    pub fn events(&self) -> &Receiver<Event> {
        &self.event_rx
    }

    pub fn stop(mut self) {
        let _ = self.handle.shutdown();
        if let Some(join) = self.thread.take() {
            let _ = join.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.handle.shutdown();
        if let Some(join) = self.thread.take() {
            let _ = join.join();
        }
    }
}

/// Capacité maximale de flux processus simultanés dans une tranche V2 (tableau fixe, zéro alloc).
const MAX_SLOT_CONSUMERS: usize = 32;

/// Consommateur `ringbuf` branchable à chaud dans le callback audio V2, avec rééchantillonnage
/// linéaire fractionnaire ultra-doux (±0.15 % max) pour absorber la dérive d'horloge sans clic.
struct HotConsumer {
    cons: ringbuf::HeapCons<f32>,
    dead: Arc<AtomicBool>,
    prev_frame: [f32; 2],
    curr_frame: [f32; 2],
    has_curr: bool,
    frac: f64,
    rate: f64,
}

impl HotConsumer {
    fn new(cons: ringbuf::HeapCons<f32>, dead: Arc<AtomicBool>) -> Self {
        Self {
            cons,
            dead,
            prev_frame: [0.0, 0.0],
            curr_frame: [0.0, 0.0],
            has_curr: false,
            frac: 0.0,
            rate: 1.0,
        }
    }

    /// Ajuste doucement la vitesse de lecture UNE fois par callback audio (zéro saut brutal).
    #[inline]
    fn update_drift_rate(&mut self, target_frames: usize, in_ch: usize) {
        let ch = in_ch.max(1);
        let occ_frames = self.cons.occupied_len() / ch;
        // Seuil d'urgence large (~375 ms, dans un tampon de 500 ms) : réservé aux réveils de veille.
        let emergency_frames = (target_frames * 6).max(6144);
        if occ_frames > emergency_frames {
            self.cons.skip((occ_frames - target_frames) * ch);
            crate::platform::audio_telemetry()
                .emergency_skips
                .fetch_add(1, Ordering::Relaxed);
            self.rate = 1.0;
            self.frac = 0.0;
            self.has_curr = false;
            return;
        }
        // Zone morte ±15 ms autour de la cible : laisse la vitesse converger doucement vers 1.0.
        let deadband = (target_frames / 4).max(480) as isize;
        let err = (occ_frames as isize) - (target_frames as isize);
        if err.abs() <= deadband {
            self.rate += (1.0 - self.rate) * 0.06;
            if (self.rate - 1.0).abs() < 1e-6 {
                self.rate = 1.0;
            }
        } else {
            let excess = if err > 0 { err - deadband } else { err + deadband };
            let target_rate = (1.0 + (excess as f64) * 0.000_000_5).clamp(0.9985, 1.0015);
            self.rate += (target_rate - self.rate) * 0.08;
        }
    }

    /// Lit `frames` frames directement depuis les slices du ringbuffer (`as_slices` + 1 seul `skip`
    /// à la fin) : zéro copie intermédiaire, zéro perte d'échantillon par arrondi flottant,
    /// zéro clic de transition entre `rate == 1.0` et `rate != 1.0`, 256× moins d'accès atomiques.
    #[inline]
    fn mix_resampled_into(&mut self, dst: &mut [f32], frames: usize, in_ch: usize) {
        let ch = in_ch.clamp(1, 2);
        let (s1, s2) = self.cons.as_slices();
        let total_samples = s1.len() + s2.len();
        let avail_frames = total_samples / ch;
        let mut read_frame = 0usize;

        // Lit la frame `idx` directement dans la paire de slices `(s1, s2)` du ringbuffer.
        let read_at = |idx: usize| -> [f32; 2] {
            let sample_idx = idx * ch;
            let sample_at = |si: usize| -> f32 {
                if si < s1.len() {
                    s1[si]
                } else {
                    s2[si - s1.len()]
                }
            };
            let l = sample_at(sample_idx);
            let r = if ch > 1 { sample_at(sample_idx + 1) } else { l };
            [l, r]
        };

        if !self.has_curr && read_frame < avail_frames {
            self.curr_frame = read_at(read_frame);
            self.prev_frame = self.curr_frame;
            self.has_curr = true;
            read_frame += 1;
        }

        let mut audible_underrun_frames = 0u64;
        for f in 0..frames {
            let base = f * in_ch;
            if self.has_curr {
                let t = self.frac as f32;
                let omt = 1.0 - t;
                dst[base] += self.prev_frame[0] * omt + self.curr_frame[0] * t;
                if in_ch > 1 {
                    dst[base + 1] += self.prev_frame[1] * omt + self.curr_frame[1] * t;
                }
            }

            self.frac += self.rate;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                self.prev_frame = self.curr_frame;
                if read_frame < avail_frames {
                    self.curr_frame = read_at(read_frame);
                    self.has_curr = true;
                    read_frame += 1;
                } else {
                    // Compte uniquement les vrais manques audibles (signal non silencieux) pour ne pas
                    // générer de faux positifs sur les apps muettes/en pause.
                    if self.curr_frame[0].abs() > 1e-4 || self.curr_frame[1].abs() > 1e-4 {
                        audible_underrun_frames += 1;
                    }
                    // Manque réel (buffer vide) : fondu exponentiel doux vers 0 (zéro craquement, zéro dénormalisé).
                    self.curr_frame[0] *= 0.92;
                    self.curr_frame[1] *= 0.92;
                    if self.curr_frame[0].abs() < 1e-12 {
                        self.curr_frame[0] = 0.0;
                    }
                    if self.curr_frame[1].abs() < 1e-12 {
                        self.curr_frame[1] = 0.0;
                    }
                }
            }
        }

        if audible_underrun_frames > 0 {
            crate::platform::audio_telemetry()
                .underrun_frames
                .fetch_add(audible_underrun_frames, Ordering::Relaxed);
        }

        if read_frame > 0 {
            self.cons.skip(read_frame * ch);
        }
    }
}

/// Contrôles temps réel atomiques d'une tranche active (zéro verrou).
struct OutputControl {
    strip_id: String,
    device_id: DeviceId,
    sample_rate: u32,
    shared_profile: SharedProfile,
    volume_bits: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    delay_ms_bits: Arc<AtomicU32>,
    peak_bits: Arc<AtomicU32>,
    ducking_enabled: Arc<AtomicBool>,
    ducking_amount_bits: Arc<AtomicU32>,
    lr_test_pos: Arc<AtomicU32>,
    /// Canal sans verrou pour brancher à chaud une nouvelle app dans cette tranche V2.
    add_cons_tx: Option<Sender<HotConsumer>>,
    /// Canal de récupération des consommateurs terminés (libérés hors callback audio).
    reclaim_rx: Option<Receiver<HotConsumer>>,
    _stream: Option<Stream>,
    _stream_failed: Arc<AtomicBool>,
}

/// Ensemble des flux actifs (capture câble ou captures loopback par processus + N sorties).
struct PipelineState {
    _input_stream: Option<Stream>,
    /// V2 : captures loopback actives `(pid, garde_raii, drapeau_dead)` gérées à chaud.
    loopback_entries: Vec<(u32, LoopbackGuard, Arc<AtomicBool>)>,
    _output_streams: Vec<Stream>,
    outputs: Vec<OutputControl>,
}

/// État complet géré exclusivement dans le thread engine.
struct EngineState {
    platform: Arc<dyn Platform>,
    store: Option<Store>,
    event_tx: Sender<Event>,
    settings: Settings,
    profiles: Vec<Profile>,
    assignments: AssignmentState,
    routing: RoutingState,
    /// V2 : tranches indépendantes du mixeur (peuvent partager un même `DeviceId`).
    mixer_channels: Vec<MixerChannel>,
    /// V2 : copie de travail du profil par `strip_id` (édition temps réel isolée par tranche).
    strip_profiles: HashMap<String, Profile>,
    /// V2 : dernier instantané des sessions audio `(pid, exe)` capturées en loopback.
    v2_session_pids: Vec<(u32, String)>,
    /// V2 : `true` uniquement si le pipeline V2 par processus est réellement actif (empêche
    /// toute boucle de reconstruction si un repli V1 a eu lieu).
    v2_active: bool,
    /// V2 : volume maître Windows (`CABLE Input`) synchronisé sans verrou pour le callback audio.
    master_volume_bits: Arc<AtomicU32>,
    /// Auto-preset par jeu/app : règle actuellement active (`exe_lower`) + profil mémorisé avant bascule.
    auto_preset_active_rule: Option<String>,
    auto_preset_saved_profile: Option<ProfileId>,
    devices: Vec<DeviceInfo>,
    primary_device: Option<DeviceId>,
    bypassed: bool,
    cable_status: CableStatus,
    pipeline: Option<PipelineState>,
    spectrum_enabled: Arc<AtomicBool>,
    spectrum_thread: Option<JoinHandle<()>>,
    spectrum_stop: Option<Sender<()>>,
}

impl EngineState {
    fn new(platform: Arc<dyn Platform>, store: Option<Store>, event_tx: Sender<Event>) -> Self {
        let settings = store.as_ref().map(|s| s.load_settings()).unwrap_or_default();
        let profiles = store
            .as_ref()
            .map(|s| s.load_profiles())
            .unwrap_or_else(builtin_presets);
        let saved_assignments = store
            .as_ref()
            .map(|s| s.load_assignments())
            .unwrap_or_default();
        let mut routing = store.as_ref().map(|s| s.load_routing()).unwrap_or_default();

        let devices = platform.list_outputs();
        let _ = routing.priority_list.sync_devices(&devices);
        let primary_device = routing.priority_list.pick(&devices);
        let cable_status = platform.cable_status();

        let mixer_channels = routing.mixer_channels.clone();
        let mut strip_profiles = HashMap::new();
        for ch in &mixer_channels {
            let prof = profiles
                .iter()
                .find(|p| p.id == ch.profile_id)
                .cloned()
                .unwrap_or_else(|| {
                    profiles
                        .first()
                        .cloned()
                        .unwrap_or_else(|| builtin_presets().remove(0))
                });
            strip_profiles.insert(ch.id.clone(), prof);
        }

        Self {
            platform,
            store,
            event_tx,
            settings,
            profiles,
            assignments: AssignmentState::from_saved(saved_assignments),
            routing,
            mixer_channels,
            strip_profiles,
            v2_session_pids: Vec::new(),
            v2_active: false,
            master_volume_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            auto_preset_active_rule: None,
            auto_preset_saved_profile: None,
            devices,
            primary_device,
            bypassed: false,
            cable_status,
            pipeline: None,
            spectrum_enabled: Arc::new(AtomicBool::new(false)),
            spectrum_thread: None,
            spectrum_stop: None,
        }
    }

    fn default_profile_id(&self) -> ProfileId {
        self.profiles
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| ProfileId("builtin-flat".into()))
    }

    fn find_profile(&self, id: &ProfileId) -> Profile {
        self.profiles
            .iter()
            .find(|p| &p.id == id)
            .cloned()
            .unwrap_or_else(|| {
                self.profiles
                    .first()
                    .cloned()
                    .unwrap_or_else(|| builtin_presets().remove(0))
            })
    }

    fn build_output_statuses(&self) -> Vec<OutputStatus> {
        let fallback = self.default_profile_id();
        let mut by_id: HashMap<&DeviceId, &DeviceInfo> =
            self.devices.iter().map(|d| (&d.id, d)).collect();

        let mut statuses = Vec::with_capacity(self.routing.priority_list.order.len());
        for id in &self.routing.priority_list.order {
            if let Some(info) = by_id.remove(id) {
                let is_primary = self.primary_device.as_ref() == Some(id);
                let active_cfg = self
                    .routing
                    .active_outputs
                    .iter()
                    .find(|o| &o.device_id == id);
                let is_active = is_primary || active_cfg.is_some();
                statuses.push(OutputStatus {
                    info: info.clone(),
                    is_primary,
                    is_active,
                    saved_profile_id: self.assignments.saved_for(id).cloned(),
                    applied_profile_id: self.assignments.applied_for(id, &fallback),
                    is_preview: self.assignments.is_previewing(id),
                    volume: active_cfg.map(|o| o.volume).unwrap_or(1.0),
                    muted: active_cfg.map(|o| o.muted).unwrap_or(false),
                    delay_ms: active_cfg.map(|o| o.delay_ms).unwrap_or(0.0),
                });
            }
        }
        statuses
    }

    fn persist_profiles(&self) {
        if let Some(store) = &self.store {
            if let Err(e) = store.save_profiles(&self.profiles) {
                warn!(error = %e, "Échec de sauvegarde profiles.json");
            }
        }
    }

    fn persist_assignments(&self) {
        if let Some(store) = &self.store {
            if let Err(e) = store.save_assignments(&self.assignments.saved) {
                warn!(error = %e, "Échec de sauvegarde assignments.json");
            }
        }
    }

    fn persist_routing(&self) {
        if let Some(store) = &self.store {
            if let Err(e) = store.save_routing(&self.routing) {
                warn!(error = %e, "Échec de sauvegarde routing.json");
            }
        }
    }

    fn persist_settings(&self) {
        if let Some(store) = &self.store {
            if let Err(e) = store.save_settings(&self.settings) {
                warn!(error = %e, "Échec de sauvegarde settings.json");
            }
        }
    }

    /// Recompile et publie les coefficients `ArcSwap` de toutes les tranches actives.
    fn refresh_live_profiles(&self) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let fallback = self.default_profile_id();
        for out in &pipeline.outputs {
            let prof = self
                .strip_profiles
                .get(&out.strip_id)
                .cloned()
                .unwrap_or_else(|| {
                    let prof_id = self.assignments.applied_for(&out.device_id, &fallback);
                    self.find_profile(&prof_id)
                });
            let compiled = CompiledProfile::compile_with_options(
                &prof,
                out.sample_rate as f32,
                0.0,
                self.bypassed,
                prof.limiter_enabled,
                self.settings.auto_headroom,
            );
            out.shared_profile.store(Arc::new(compiled));
        }
    }

    /// Recompile uniquement la tranche `strip_id` (V2 : zéro impact sur les autres tranches).
    fn refresh_single_strip(&self, strip_id: &str) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let Some(prof) = self.strip_profiles.get(strip_id) else {
            return;
        };
        for out in &pipeline.outputs {
            if out.strip_id == strip_id {
                let compiled = CompiledProfile::compile_with_options(
                    prof,
                    out.sample_rate as f32,
                    0.0,
                    self.bypassed,
                    prof.limiter_enabled,
                    self.settings.auto_headroom,
                );
                out.shared_profile.store(Arc::new(compiled));
            }
        }
    }

    /// Retourne `true` si le pipeline V2 par processus doit être utilisé
    /// (dès que des tranches `mixer_channels` sont configurées, même si un canal secondaire est vide).
    fn needs_v2_process_isolation(&self) -> bool {
        !self.mixer_channels.is_empty()
    }

    /// Reconstruit le pipeline audio :
    /// - Si des applications sont isolées sur des tranches dédiées : mode **V2 Process Loopback**
    ///   (chaque tranche a son propre flux isolé + son propre `EqProcessor`, mixés sans clic).
    /// - Sinon : mode **V1 Câble virtuel** (`CABLE Output` → multi-sortie).
    fn rebuild_capture_pipeline(&mut self) {
        if self.needs_v2_process_isolation() {
            if self.rebuild_v2_loopback_pipeline() {
                return;
            }
            warn!("Échec du pipeline V2 par processus, repli sur le pipeline câble virtuel V1");
        }
        self.rebuild_v1_cable_pipeline();
    }

    /// Pipeline V2 : capture WASAPI par processus (`IncludeTree` pour chaque canal isolé,
    /// `ExcludeTree` pour le canal principal afin d'éviter tout double son) puis mixage
    /// multi-tranches par appareil physique avec EQ indépendant par tranche.
    fn rebuild_v2_loopback_pipeline(&mut self) -> bool {
        self.stop_spectrum_thread();
        self.pipeline = None;
        self.v2_active = false;

        // Regroupe les tranches par appareil physique connecté.
        let mut by_device: Vec<(DeviceId, Vec<MixerChannel>)> = Vec::new();
        for ch in &self.mixer_channels {
            if !self
                .devices
                .iter()
                .any(|d| d.id == ch.device_id && d.is_connected)
            {
                continue;
            }
            if let Some((_, list)) = by_device.iter_mut().find(|(id, _)| id == &ch.device_id) {
                list.push(ch.clone());
            } else {
                by_device.push((ch.device_id.clone(), vec![ch.clone()]));
            }
        }

        if by_device.is_empty() {
            return false;
        }

        // Collecte TOUTES les sessions audio actives (hors Aurix) afin d'utiliser uniquement
        // `IncludeTree(pid)` : zéro capture d'Aurix -> zéro réverbération / boucle de retour,
        // et chaque PID est assigné à UNE SEULE tranche -> zéro double son !
        let active_sessions = self.platform.list_audio_session_pids();
        self.v2_session_pids = active_sessions.clone();

        // Attribue d'abord chaque PID aux tranches secondaires CONNECTÉES qui réclament son exécutable.
        // Si l'appareil d'une tranche secondaire est débranché, ses apps retombent proprement
        // dans la tranche principale jusqu'à la reconnexion de l'appareil.
        let mut claimed_pids: Vec<u32> = Vec::new();
        let mut pids_by_strip: HashMap<String, Vec<u32>> = HashMap::new();
        for ch in &self.mixer_channels {
            let dev_connected = self
                .devices
                .iter()
                .any(|d| d.id == ch.device_id && d.is_connected);
            if !ch.is_primary && dev_connected && !ch.app_exes.is_empty() {
                let wanted: Vec<String> = ch
                    .app_exes
                    .iter()
                    .map(|e| e.to_ascii_lowercase())
                    .collect();
                let mut strip_pids = Vec::new();
                for (pid, exe) in &active_sessions {
                    if wanted.contains(exe) && !claimed_pids.contains(pid) {
                        claimed_pids.push(*pid);
                        strip_pids.push(*pid);
                    }
                }
                let disjoint = self
                    .platform
                    .filter_disjoint_loopback_pids(&strip_pids, &[]);
                pids_by_strip.insert(ch.id.clone(), disjoint);
            }
        }

        // Tous les PIDs audio restants (non isolés, hors Aurix, et sans ancêtre d'une app isolée)
        // vont dans la tranche principale, ainsi que dans les sorties multi-sorties sur un AUTRE
        // appareil physique qui n'ont pas d'apps spécifiques assignées.
        // Un canal secondaire vide sur le MÊME appareil que Principal reste silencieux (zéro doublon).
        let raw_remaining: Vec<u32> = active_sessions
            .iter()
            .filter_map(|(pid, _)| (!claimed_pids.contains(pid)).then_some(*pid))
            .collect();
        let remaining_pids = self
            .platform
            .filter_disjoint_loopback_pids(&raw_remaining, &claimed_pids);
        let primary_dev_id = self
            .mixer_channels
            .iter()
            .find(|c| c.is_primary)
            .map(|c| c.device_id.clone());
        for ch in &self.mixer_channels {
            if ch.is_primary {
                pids_by_strip.insert(ch.id.clone(), remaining_pids.clone());
            } else if ch.app_exes.is_empty() && Some(&ch.device_id) != primary_dev_id.as_ref() {
                pids_by_strip.insert(ch.id.clone(), remaining_pids.clone());
            }
        }

        let mut loopback_entries: Vec<(u32, LoopbackGuard, Arc<AtomicBool>)> = Vec::new();
        let mut output_streams: Vec<Stream> = Vec::new();
        let mut output_controls: Vec<OutputControl> = Vec::new();

        let (spec_prod, spec_cons) = HeapRb::<f32>::new(FFT_SIZE * 4).split();
        let mut spec_prod_opt = Some(spec_prod);

        for (device_id, channels_for_dev) in by_device {
            let Some(dev) = self.platform.open_output(&device_id) else {
                continue;
            };
            let Ok(out_cfg) = dev.default_output_config() else {
                continue;
            };

            let out_channels = out_cfg.channels();
            let out_sr = out_cfg.sample_rate().0;
            let out_format = out_cfg.sample_format();
            let out_stream_cfg: StreamConfig = out_cfg.into();
            let dev_delay_ms = channels_for_dev
                .first()
                .map(|c| c.delay_ms)
                .unwrap_or(0.0);
            let dev_delay_bits = Arc::new(AtomicU32::new(dev_delay_ms.to_bits()));

            let mut slots: Vec<MixedChannelSlot> = Vec::with_capacity(channels_for_dev.len());

            for ch in channels_for_dev {
                let assigned_pids = pids_by_strip.get(&ch.id).cloned().unwrap_or_default();
                let mut consumers: [Option<HotConsumer>; MAX_SLOT_CONSUMERS] =
                    std::array::from_fn(|_| None);
                let mut next_slot = 0usize;

                for pid in assigned_pids {
                    if next_slot >= MAX_SLOT_CONSUMERS {
                        break;
                    }
                    // Capture process loopback à la fréquence native `out_sr` (stéréo), tampon ~500 ms.
                    let rb_samples = ((out_sr as usize) / 2).max(24_000) * 2;
                    let (prod, cons) = HeapRb::<f32>::new(rb_samples).split();
                    let mode = ProcessLoopbackMode::IncludeTree(pid);
                    match self.platform.start_process_loopback(mode, out_sr, prod) {
                        Ok(guard) => {
                            let dead = Arc::new(AtomicBool::new(false));
                            loopback_entries.push((pid, guard, Arc::clone(&dead)));
                            consumers[next_slot] = Some(HotConsumer::new(cons, dead));
                            next_slot += 1;
                        }
                        Err(e) => {
                            warn!(strip = %ch.id, pid, error = %e, "Capture loopback impossible pour le PID");
                        }
                    }
                }

                let (add_cons_tx, add_cons_rx) = bounded::<HotConsumer>(MAX_SLOT_CONSUMERS);
                let (reclaim_tx, reclaim_rx) = bounded::<HotConsumer>(MAX_SLOT_CONSUMERS);

                let prof = self
                    .strip_profiles
                    .get(&ch.id)
                    .cloned()
                    .unwrap_or_else(|| self.find_profile(&ch.profile_id));
                self.strip_profiles.insert(ch.id.clone(), prof.clone());

                let compiled = CompiledProfile::compile_with_options(
                    &prof,
                    out_sr as f32,
                    0.0,
                    self.bypassed,
                    prof.limiter_enabled,
                    self.settings.auto_headroom,
                );
                let shared = shared_profile(compiled);
                let processor = EqProcessor::new(out_channels, out_sr, Arc::clone(&shared));
                let matrix = MixMatrix::new(2, out_channels);
                let volume_bits = Arc::new(AtomicU32::new(ch.volume.clamp(0.0, 2.0).to_bits()));
                let muted = Arc::new(AtomicBool::new(ch.muted));
                let peak_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
                let ducking_enabled = Arc::new(AtomicBool::new(ch.ducking_enabled && !ch.is_primary));
                let ducking_amount_bits =
                    Arc::new(AtomicU32::new(ch.ducking_amount.clamp(0.1, 0.9).to_bits()));
                let lr_test_pos = Arc::new(AtomicU32::new(u32::MAX));

                slots.push(MixedChannelSlot {
                    consumers,
                    add_cons_rx,
                    reclaim_tx,
                    matrix,
                    processor,
                    volume_bits: Arc::clone(&volume_bits),
                    muted: Arc::clone(&muted),
                    peak_bits: Arc::clone(&peak_bits),
                    ducking_enabled: Arc::clone(&ducking_enabled),
                    ducking_amount_bits: Arc::clone(&ducking_amount_bits),
                    lr_test_pos: Arc::clone(&lr_test_pos),
                });

                output_controls.push(OutputControl {
                    strip_id: ch.id.clone(),
                    device_id: device_id.clone(),
                    sample_rate: out_sr,
                    shared_profile: shared,
                    volume_bits,
                    muted,
                    delay_ms_bits: Arc::clone(&dev_delay_bits),
                    peak_bits,
                    ducking_enabled,
                    ducking_amount_bits,
                    lr_test_pos,
                    add_cons_tx: Some(add_cons_tx),
                    reclaim_rx: Some(reclaim_rx),
                    _stream: None,
                    _stream_failed: Arc::new(AtomicBool::new(false)),
                });
            }

            if slots.is_empty() {
                continue;
            }

            let delay_line = DelayLine::new(out_channels, out_sr, dev_delay_ms);
            let stream_failed = Arc::new(AtomicBool::new(false));
            match build_mixed_channels_output_stream(
                &dev,
                out_format,
                &out_stream_cfg,
                slots,
                delay_line,
                dev_delay_bits,
                Arc::clone(&self.master_volume_bits),
                spec_prod_opt.take(),
                Arc::clone(&self.spectrum_enabled),
                stream_failed,
            ) {
                Ok(stream) if stream.play().is_ok() => {
                    output_streams.push(stream);
                }
                Ok(_) | Err(_) => {
                    warn!(device = %device_id.0, "Impossible de démarrer le flux mixé V2");
                }
            }
        }

        if output_streams.is_empty() {
            return false;
        }

        let peak_handles: Vec<(String, Arc<AtomicU32>)> = output_controls
            .iter()
            .map(|c| (c.strip_id.clone(), Arc::clone(&c.peak_bits)))
            .collect();
        self.start_spectrum_thread(spec_cons, 48_000, peak_handles);

        self.pipeline = Some(PipelineState {
            _input_stream: None,
            loopback_entries,
            _output_streams: output_streams,
            outputs: output_controls,
        });
        self.v2_active = true;
        // Remet les compteurs à zéro pour la nouvelle session pipeline et logue un résumé compact.
        let _ = crate::platform::audio_telemetry().take_snapshot();
        let strips_summary: Vec<String> = self
            .mixer_channels
            .iter()
            .map(|ch| {
                let prof = self.strip_profiles.get(&ch.id);
                let pname = prof.map(|p| p.name.as_str()).unwrap_or("?");
                let lim = prof.map(|p| p.limiter_enabled).unwrap_or(false);
                let preamp = prof.map(|p| p.preamp_db).unwrap_or(0.0);
                format!("{}:{}(pre={:+.1}dB,lim={})", ch.label, pname, preamp, lim)
            })
            .collect();
        info!(
            strips = %strips_summary.join(" | "),
            loopbacks = self.pipeline.as_ref().map(|p| p.loopback_entries.len()).unwrap_or(0),
            auto_headroom = self.settings.auto_headroom,
            "Pipeline audio V2 (isolation par processus) actif"
        );
        true
    }

    /// Branche à chaud les nouvelles applications audio détectées dans les tranches V2
    /// déjà actives, et libère celles qui se sont fermées — **sans jamais interrompre ni
    /// rouvrir les flux de sortie audio** (zéro coupure / zéro effet jack débranché).
    fn hot_sync_v2_sessions(&mut self) {
        if !self.v2_active {
            return;
        }
        let current = self.platform.list_audio_session_pids();
        if current == self.v2_session_pids {
            // Draine tout de même d'éventuels consommateurs recyclés.
            if let Some(pipe) = &mut self.pipeline {
                for out in &pipe.outputs {
                    if let Some(rx) = &out.reclaim_rx {
                        while rx.try_recv().is_ok() {}
                    }
                }
            }
            return;
        }
        self.v2_session_pids = current.clone();

        let current_pids: Vec<u32> = current.iter().map(|(pid, _)| *pid).collect();

        // 1. Marque comme terminés et libère les PIDs qui n'existent plus.
        let existing_pids: Vec<u32> = if let Some(pipe) = &mut self.pipeline {
            pipe.loopback_entries.retain(|(pid, _guard, dead)| {
                if current_pids.contains(pid) {
                    true
                } else {
                    dead.store(true, Ordering::Relaxed);
                    false
                }
            });
            for out in &pipe.outputs {
                if let Some(rx) = &out.reclaim_rx {
                    while rx.try_recv().is_ok() {}
                }
            }
            pipe.loopback_entries.iter().map(|(pid, _, _)| *pid).collect()
        } else {
            return;
        };

        // 2. Identifie uniquement les nouveaux PIDs non encore capturés.
        let new_sessions: Vec<(u32, String)> = current
            .into_iter()
            .filter(|(pid, _)| !existing_pids.contains(pid))
            .collect();
        if new_sessions.is_empty() {
            return;
        }

        // Détermine quels nouveaux PIDs vont sur quelles tranches (avec déduplication d'arbres).
        let primary_dev_id = self
            .mixer_channels
            .iter()
            .find(|c| c.is_primary)
            .map(|c| c.device_id.clone());

        let mut claimed_new: Vec<u32> = Vec::new();
        let mut to_attach: Vec<(String, Vec<u32>)> = Vec::new();

        for ch in &self.mixer_channels {
            let dev_connected = self
                .devices
                .iter()
                .any(|d| d.id == ch.device_id && d.is_connected);
            if !ch.is_primary && dev_connected && !ch.app_exes.is_empty() {
                let wanted: Vec<String> = ch
                    .app_exes
                    .iter()
                    .map(|e| e.to_ascii_lowercase())
                    .collect();
                let mut strip_pids = Vec::new();
                for (pid, exe) in &new_sessions {
                    if wanted.contains(exe) && !claimed_new.contains(pid) {
                        claimed_new.push(*pid);
                        strip_pids.push(*pid);
                    }
                }
                if !strip_pids.is_empty() {
                    let disjoint = self
                        .platform
                        .filter_disjoint_loopback_pids(&strip_pids, &existing_pids);
                    if !disjoint.is_empty() {
                        to_attach.push((ch.id.clone(), disjoint));
                    }
                }
            }
        }

        let raw_remaining: Vec<u32> = new_sessions
            .iter()
            .filter_map(|(pid, _)| (!claimed_new.contains(pid)).then_some(*pid))
            .collect();
        if !raw_remaining.is_empty() {
            let mut excluded = existing_pids.clone();
            excluded.extend_from_slice(&claimed_new);
            // Déduplique aussi contre les arbres déjà capturés.
            let mut combined = existing_pids.clone();
            combined.extend_from_slice(&raw_remaining);
            let filtered_all = self
                .platform
                .filter_disjoint_loopback_pids(&combined, &claimed_new);
            let remaining_new: Vec<u32> = filtered_all
                .into_iter()
                .filter(|pid| raw_remaining.contains(pid))
                .collect();

            if !remaining_new.is_empty() {
                for ch in &self.mixer_channels {
                    if ch.is_primary
                        || (ch.app_exes.is_empty()
                            && Some(&ch.device_id) != primary_dev_id.as_ref())
                    {
                        to_attach.push((ch.id.clone(), remaining_new.clone()));
                    }
                }
            }
        }

        // 3. Ouvre uniquement la capture loopback des nouveaux PIDs et les branche à chaud.
        let Some(pipe) = &mut self.pipeline else {
            return;
        };
        for (strip_id, pids) in to_attach {
            let Some(out) = pipe.outputs.iter().find(|o| o.strip_id == strip_id) else {
                continue;
            };
            let Some(tx) = &out.add_cons_tx else {
                continue;
            };
            let rb_samples = ((out.sample_rate as usize) / 2).max(24_000) * 2;
            for pid in pids {
                let (prod, cons) = HeapRb::<f32>::new(rb_samples).split();
                let mode = ProcessLoopbackMode::IncludeTree(pid);
                match self.platform.start_process_loopback(mode, out.sample_rate, prod) {
                    Ok(guard) => {
                        let dead = Arc::new(AtomicBool::new(false));
                        if tx
                            .try_send(HotConsumer::new(cons, Arc::clone(&dead)))
                            .is_ok()
                        {
                            pipe.loopback_entries.push((pid, guard, dead));
                        }
                    }
                    Err(e) => {
                        warn!(strip = %strip_id, pid, error = %e, "Hot-plug loopback impossible");
                    }
                }
            }
        }
    }

    /// Reconstruit le pipeline V1 depuis le câble virtuel vers toutes les sorties actives.
    fn rebuild_v1_cable_pipeline(&mut self) {
        // Arrête d'abord l'ancien pipeline + thread spectre.
        self.stop_spectrum_thread();
        self.pipeline = None;
        self.v2_active = false;

        // Liste des sorties à ouvrir : principale + sorties supplémentaires actives connectées.
        let mut target_outputs: Vec<ActiveOutput> = Vec::new();
        let fallback = self.default_profile_id();

        if let Some(primary_id) = &self.primary_device {
            let existing = self
                .routing
                .active_outputs
                .iter()
                .find(|o| &o.device_id == primary_id);
            target_outputs.push(ActiveOutput {
                device_id: primary_id.clone(),
                profile_id: self.assignments.applied_for(primary_id, &fallback),
                volume: existing.map(|o| o.volume).unwrap_or(1.0),
                muted: existing.map(|o| o.muted).unwrap_or(false),
                delay_ms: existing.map(|o| o.delay_ms).unwrap_or(0.0),
            });
        }

        for extra in &self.routing.active_outputs {
            if Some(&extra.device_id) == self.primary_device.as_ref() {
                continue;
            }
            if self
                .devices
                .iter()
                .any(|d| d.id == extra.device_id && d.is_connected)
            {
                let mut cloned = extra.clone();
                cloned.profile_id = self.assignments.applied_for(&extra.device_id, &fallback);
                target_outputs.push(cloned);
            }
        }

        if target_outputs.is_empty() {
            return;
        }

        let capture = match self.platform.open_virtual_cable_capture() {
            Ok(c) => c,
            Err(_) => return, // VB-Cable absent : mode veille propre sans erreur bloquante.
        };

        let in_cfg = match capture.device.default_input_config() {
            Ok(c) => c,
            Err(e) => {
                warn!(error = %e, "default_input_config câble virtuel impossible");
                return;
            }
        };

        let in_channels = in_cfg.channels();
        let in_sr = in_cfg.sample_rate().0;
        let in_format = in_cfg.sample_format();
        let in_stream_cfg: StreamConfig = in_cfg.into();

        let mut producers: Vec<ringbuf::HeapProd<f32>> = Vec::with_capacity(target_outputs.len());
        let mut output_controls: Vec<OutputControl> = Vec::with_capacity(target_outputs.len());

        for out_spec in &target_outputs {
            let Some(dev) = self.platform.open_output(&out_spec.device_id) else {
                continue;
            };
            let Ok(out_cfg) = dev.default_output_config() else {
                continue;
            };

            let out_channels = out_cfg.channels();
            let out_sr = out_cfg.sample_rate().0;
            let out_format = out_cfg.sample_format();
            let out_stream_cfg: StreamConfig = out_cfg.into();

            let rb_samples = ((out_sr as usize) / 10).max(2048) * usize::from(in_channels.max(1));
            let (prod, cons) = HeapRb::<f32>::new(rb_samples).split();

            let profile = self.find_profile(&out_spec.profile_id);
            let compiled = CompiledProfile::compile_with_options(
                &profile,
                out_sr as f32,
                0.0,
                self.bypassed,
                profile.limiter_enabled,
                self.settings.auto_headroom,
            );
            let shared = shared_profile(compiled);
            let processor = EqProcessor::new(out_channels, out_sr, Arc::clone(&shared));
            let matrix = MixMatrix::new(in_channels, out_channels);
            let delay_line = DelayLine::new(out_channels, out_sr, out_spec.delay_ms);

            let volume_bits = Arc::new(AtomicU32::new(out_spec.volume.clamp(0.0, 2.0).to_bits()));
            let muted = Arc::new(AtomicBool::new(out_spec.muted));
            let delay_ms_bits = Arc::new(AtomicU32::new(out_spec.delay_ms.to_bits()));
            let peak_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
            let stream_failed = Arc::new(AtomicBool::new(false));

            let built = build_multi_output_stream(
                &dev,
                out_format,
                &out_stream_cfg,
                cons,
                matrix,
                processor,
                delay_line,
                Arc::clone(&volume_bits),
                Arc::clone(&muted),
                Arc::clone(&delay_ms_bits),
                Arc::clone(&peak_bits),
                Arc::clone(&stream_failed),
            );

            match built {
                Ok(stream) => {
                    if stream.play().is_ok() {
                        producers.push(prod);
                        output_controls.push(OutputControl {
                            strip_id: if Some(&out_spec.device_id) == self.primary_device.as_ref() {
                                "strip-main".into()
                            } else {
                                out_spec.device_id.0.clone()
                            },
                            device_id: out_spec.device_id.clone(),
                            sample_rate: out_sr,
                            shared_profile: shared,
                            volume_bits,
                            muted,
                            delay_ms_bits,
                            peak_bits,
                            ducking_enabled: Arc::new(AtomicBool::new(false)),
                            ducking_amount_bits: Arc::new(AtomicU32::new(0.5_f32.to_bits())),
                            lr_test_pos: Arc::new(AtomicU32::new(u32::MAX)),
                            add_cons_tx: None,
                            reclaim_rx: None,
                            _stream: Some(stream),
                            _stream_failed: stream_failed,
                        });
                    }
                }
                Err(e) => {
                    warn!(device = %out_spec.device_id.0, error = %e, "Impossible d'ouvrir une sortie");
                }
            }
        }

        if output_controls.is_empty() {
            return;
        }

        // Tampon circulaire dédié au thread spectre (mono, 4 * FFT_SIZE).
        let (spec_prod, spec_cons) = HeapRb::<f32>::new(FFT_SIZE * 4).split();
        let spec_enabled = Arc::clone(&self.spectrum_enabled);
        let input_failed = Arc::new(AtomicBool::new(false));

        let input_stream = build_fanout_input_stream(
            &capture.device,
            in_format,
            &in_stream_cfg,
            producers,
            spec_prod,
            spec_enabled,
            input_failed,
        );

        match input_stream {
            Ok(stream) if stream.play().is_ok() => {
                let peak_handles: Vec<(String, Arc<AtomicU32>)> = output_controls
                    .iter()
                    .map(|c| (c.strip_id.clone(), Arc::clone(&c.peak_bits)))
                    .collect();
                self.start_spectrum_thread(spec_cons, in_sr, peak_handles);
                self.pipeline = Some(PipelineState {
                    _input_stream: Some(stream),
                    loopback_entries: Vec::new(),
                    _output_streams: Vec::new(),
                    outputs: output_controls,
                });
            }
            Ok(_) | Err(_) => {
                warn!("Impossible de démarrer le flux de capture du câble virtuel");
            }
        }
    }

    fn start_spectrum_thread(
        &mut self,
        mut cons: ringbuf::HeapCons<f32>,
        sample_rate: u32,
        peak_handles: Vec<(String, Arc<AtomicU32>)>,
    ) {
        self.stop_spectrum_thread();
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let enabled = Arc::clone(&self.spectrum_enabled);
        let event_tx = self.event_tx.clone();

        let handle = thread::Builder::new()
            .name("aurix-spectrum".into())
            .spawn(move || {
                let mut analyzer = SpectrumAnalyzer::new();
                let mut ring = vec![0.0_f32; FFT_SIZE];
                let mut scratch = vec![0.0_f32; FFT_SIZE];
                let tick = Duration::from_millis(33); // ~30 FPS

                loop {
                    if stop_rx.recv_timeout(tick).is_ok() {
                        break;
                    }
                    if !enabled.load(Ordering::Relaxed) {
                        // Fenêtre fermée : vider silencieusement sans calculer de FFT (0% CPU).
                        let avail = cons.occupied_len();
                        if avail > 0 {
                            cons.skip(avail);
                        }
                        continue;
                    }

                    // Niveaux VU réels par sortie
                    if !peak_handles.is_empty() {
                        let mut levels = HashMap::with_capacity(peak_handles.len());
                        for (id, atom) in &peak_handles {
                            let peak = f32::from_bits(atom.swap(0.0_f32.to_bits(), Ordering::Relaxed));
                            levels.insert(id.clone(), peak.clamp(0.0, 1.0));
                        }
                        if event_tx.send(Event::Levels { levels }).is_err() {
                            break;
                        }
                    }

                    let popped = cons.pop_slice(&mut scratch);
                    if popped == 0 {
                        continue;
                    }
                    if popped >= FFT_SIZE {
                        ring.copy_from_slice(&scratch[popped - FFT_SIZE..popped]);
                    } else {
                        ring.copy_within(popped..FFT_SIZE, 0);
                        ring[FFT_SIZE - popped..].copy_from_slice(&scratch[..popped]);
                    }

                    let bins = analyzer.analyze(&ring, sample_rate);
                    if event_tx
                        .send(Event::Spectrum {
                            bins: bins.to_vec(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .ok();

        self.spectrum_stop = Some(stop_tx);
        self.spectrum_thread = handle;
    }

    fn stop_spectrum_thread(&mut self) {
        if let Some(tx) = self.spectrum_stop.take() {
            let _ = tx.try_send(());
        }
        if let Some(join) = self.spectrum_thread.take() {
            let _ = join.join();
        }
    }

    /// Si VB-Cable est installé mais n'est plus la sortie par défaut Windows (ex. au démarrage
    /// d'Aurix ou après branchement d'une manette / écran HDMI), remet automatiquement
    /// `CABLE Input` en sortie par défaut sans changer la priorité Aurix.
    fn ensure_virtual_cable_default(&mut self) {
        if let Some(cable_id) = self.platform.virtual_cable_render_id() {
            if !self.cable_status.is_default_output {
                if let Err(e) = self.platform.set_default_output(&cable_id) {
                    warn!(error = %e, "Impossible de définir CABLE Input comme sortie par défaut Windows");
                } else {
                    self.cable_status = self.platform.cable_status();
                }
            }
        }
    }

    /// Met à jour la tranche principale dans `mixer_channels` quand `primary_device` change
    /// afin que `rebuild_capture_pipeline()` bascule immédiatement sur le nouvel appareil
    /// avec son profil EQ enregistré.
    fn sync_primary_channel_to_device(&mut self) {
        let Some(primary_id) = self.primary_device.clone() else {
            return;
        };
        let fallback = self.default_profile_id();
        let prof_id = self.assignments.applied_for(&primary_id, &fallback);
        let prof = self.find_profile(&prof_id);
        let mut updated = false;
        for ch in &mut self.mixer_channels {
            if ch.is_primary {
                ch.device_id = primary_id.clone();
                ch.profile_id = prof_id.clone();
                self.strip_profiles.insert(ch.id.clone(), prof.clone());
                updated = true;
            }
        }
        if updated {
            self.routing.mixer_channels = self.mixer_channels.clone();
            self.persist_routing();
        }
    }

    /// Vérifie les règles d'auto-preset (par ordre de priorité) selon les processus actifs.
    fn sync_auto_preset(&mut self) {
        let primary_strip_id = self
            .mixer_channels
            .iter()
            .find(|c| c.is_primary)
            .map(|c| c.id.clone());

        if !self.settings.auto_preset_enabled || self.settings.app_preset_rules.is_empty() {
            if self.auto_preset_active_rule.take().is_some() {
                if let (Some(saved_id), Some(strip_id)) =
                    (self.auto_preset_saved_profile.take(), primary_strip_id)
                {
                    let prof = self.find_profile(&saved_id);
                    self.strip_profiles.insert(strip_id.clone(), prof);
                    self.refresh_single_strip(&strip_id);
                }
            }
            return;
        }

        let running = self.platform.list_running_exes();
        let matched = self.settings.app_preset_rules.iter().find(|r| {
            r.enabled && running.iter().any(|exe| exe.eq_ignore_ascii_case(&r.exe))
        });

        match matched {
            Some(rule) => {
                let rule_exe = rule.exe.to_ascii_lowercase();
                if self.auto_preset_active_rule.as_deref() == Some(rule_exe.as_str()) {
                    return;
                }
                let Some(strip_id) = primary_strip_id else {
                    return;
                };
                // Mémorise le profil courant uniquement lors de l'entrée en mode auto-preset.
                if self.auto_preset_active_rule.is_none() {
                    let current_id = self
                        .strip_profiles
                        .get(&strip_id)
                        .map(|p| p.id.clone())
                        .or_else(|| {
                            self.mixer_channels
                                .iter()
                                .find(|c| c.id == strip_id)
                                .map(|c| c.profile_id.clone())
                        })
                        .unwrap_or_else(|| self.default_profile_id());
                    self.auto_preset_saved_profile = Some(current_id);
                }
                let target_prof = self.find_profile(&rule.profile_id);
                info!(exe = %rule_exe, preset = %target_prof.name, "Auto-preset activé");
                self.strip_profiles.insert(strip_id.clone(), target_prof);
                self.refresh_single_strip(&strip_id);
                self.auto_preset_active_rule = Some(rule_exe);
            }
            None => {
                if self.auto_preset_active_rule.take().is_some() {
                    if let (Some(saved_id), Some(strip_id)) =
                        (self.auto_preset_saved_profile.take(), primary_strip_id)
                    {
                        let prof = self.find_profile(&saved_id);
                        info!(preset = %prof.name, "Auto-preset terminé, restauration du profil");
                        self.strip_profiles.insert(strip_id.clone(), prof);
                        self.refresh_single_strip(&strip_id);
                    }
                }
            }
        }
    }

    /// Traite une notification du watcher OS (branchement / débranchement).
    fn handle_devices_changed(&mut self) {
        let prev_connected_channels: Vec<bool> = self
            .mixer_channels
            .iter()
            .map(|ch| {
                self.devices
                    .iter()
                    .any(|d| d.id == ch.device_id && d.is_connected)
            })
            .collect();

        self.devices = self.platform.list_outputs();
        let newly_added = self.routing.priority_list.sync_devices(&self.devices);
        if !newly_added.is_empty() {
            self.persist_routing();
        }

        let new_primary = self.routing.priority_list.pick(&self.devices);
        let mut rebuilt = false;
        if new_primary != self.primary_device {
            let old = self.primary_device.clone();
            self.primary_device = new_primary.clone();
            // Section 5 : retour au profil enregistré automatiquement au changement de sortie.
            self.assignments.clear_all_previews();
            self.sync_primary_channel_to_device();
            self.rebuild_capture_pipeline();
            rebuilt = true;
            let _ = self.event_tx.send(Event::OutputSwitched {
                from: old,
                to: new_primary,
                reason: "priority_pick".into(),
            });
        }

        if !rebuilt {
            let next_connected_channels: Vec<bool> = self
                .mixer_channels
                .iter()
                .map(|ch| {
                    self.devices
                        .iter()
                        .any(|d| d.id == ch.device_id && d.is_connected)
                })
                .collect();
            if next_connected_channels != prev_connected_channels {
                self.rebuild_capture_pipeline();
            }
        }

        // Si Windows a basculé le périphérique par défaut (ex. branchement d'un nouvel appareil),
        // on remet immédiatement CABLE Input en défaut tout en gardant notre priorité #1 intacte.
        let mut new_cable = self.platform.cable_status();
        if new_cable.installed && !new_cable.is_default_output {
            self.cable_status = new_cable;
            self.ensure_virtual_cable_default();
            new_cable = self.cable_status.clone();
        }
        if new_cable != self.cable_status {
            self.cable_status = new_cable.clone();
            let _ = self
                .event_tx
                .send(Event::CableStatusChanged { status: new_cable });
        }

        let _ = self.event_tx.send(Event::DevicesChanged {
            outputs: self.build_output_statuses(),
        });
    }
}

fn run_engine_loop(
    platform: Arc<dyn Platform>,
    store: Option<Store>,
    cmd_rx: Receiver<Command>,
    event_tx: Sender<Event>,
) {
    let (notif_tx, notif_rx) = bounded::<DeviceNotif>(16);
    let _watcher_guard = platform.watch_devices(notif_tx);

    let mut state = EngineState::new(platform, store, event_tx);
    info!("Thread aurix-engine démarré");

    // Au démarrage (y compris `--minimized` au boot Windows) : synchronise d'abord le canal
    // principal avec l'appareil réellement connecté, passe Windows sur `CABLE Input` puis démarre.
    state.sync_primary_channel_to_device();
    if state.cable_status.installed {
        state.ensure_virtual_cable_default();
        state.rebuild_capture_pipeline();
    }

    let session_poll = crossbeam_channel::tick(Duration::from_secs(1));
    let vol_poll = crossbeam_channel::tick(Duration::from_millis(150));
    let diag_poll = crossbeam_channel::tick(Duration::from_secs(30));
    let mut shutdown_ack: Option<Sender<()>> = None;

    loop {
        select! {
            recv(notif_rx) -> notif => {
                if notif.is_ok() {
                    state.handle_devices_changed();
                }
            }
            recv(vol_poll) -> _ => {
                // Synchronise le curseur de volume Windows (et la touche Mute) en mode V2.
                if state.v2_active {
                    if let Some((vol, muted)) = state.platform.default_output_master_volume() {
                        let eff = if muted { 0.0_f32 } else { vol.clamp(0.0, 1.0) };
                        state.master_volume_bits.store(eff.to_bits(), Ordering::Relaxed);
                    }
                }
            }
            recv(session_poll) -> _ => {
                // En mode V2 actif : branche à chaud toute nouvelle app sans couper le son.
                if state.v2_active {
                    state.hot_sync_v2_sessions();
                }
                state.sync_auto_preset();
            }
            recv(diag_poll) -> _ => {
                let snap = crate::platform::audio_telemetry().take_snapshot();
                if snap.has_anomaly() {
                    warn!(
                        callbacks = snap.callbacks,
                        underrun_frames = snap.underrun_frames,
                        emergency_skips = snap.emergency_skips,
                        ringbuf_overflows = snap.ringbuf_overflows,
                        wasapi_discontinuities = snap.wasapi_discontinuities,
                        slow_callbacks = snap.slow_callbacks,
                        max_cb_us = snap.max_callback_us,
                        callback_gaps = snap.callback_gaps,
                        max_gap_ms = snap.max_gap_ms,
                        clip_samples = snap.clip_samples,
                        stream_errors = snap.stream_errors,
                        "Diagnostic audio (30s) : anomalies détectées"
                    );
                }
            }
            recv(cmd_rx) -> msg => {
                let Ok(cmd) = msg else { break; };
                if let Command::Shutdown(ack) = cmd {
                    shutdown_ack = ack;
                    break;
                }
                handle_command(&mut state, cmd);
            }
        }
    }

    state.stop_spectrum_thread();
    drop(state.pipeline);

    // À la fermeture d'Aurix : restaure la vraie sortie physique prioritaire #1 comme sortie
    // par défaut Windows afin de ne jamais laisser l'utilisateur sans son.
    if let Some(primary_id) = &state.primary_device {
        if let Err(e) = state.platform.set_default_output(primary_id) {
            warn!(error = %e, "Impossible de restaurer la sortie par défaut Windows à la fermeture");
        }
    }
    if let Some(ack) = shutdown_ack {
        let _ = ack.send(());
    }
    info!("Thread aurix-engine arrêté");
}

fn handle_command(state: &mut EngineState, cmd: Command) {
    match cmd {
        Command::ListOutputs(reply) => {
            let _ = reply.send(state.build_output_statuses());
        }
        Command::ListProfiles(reply) => {
            let _ = reply.send(state.profiles.clone());
        }
        Command::SaveProfile { profile, reply } => {
            let res = profile.validate().map(|()| {
                if let Some(existing) = state.profiles.iter_mut().find(|p| p.id == profile.id) {
                    *existing = profile;
                } else {
                    state.profiles.push(profile);
                }
                state.persist_profiles();
                state.refresh_live_profiles();
            });
            let _ = reply.send(res);
        }
        Command::DeleteProfile { id, reply } => {
            if state.profiles.len() <= 1 {
                let _ = reply.send(Err(Error::Config(
                    "impossible de supprimer le dernier profil".into(),
                )));
            } else {
                state.profiles.retain(|p| p.id != id);
                state.persist_profiles();
                state.refresh_live_profiles();
                let _ = reply.send(Ok(()));
            }
        }
        Command::DuplicateProfile { id, reply } => {
            let res = state
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .ok_or_else(|| Error::Config(format!("profil introuvable : {}", id.0)))
                .map(|mut copy| {
                    let suffix = state.profiles.len() + 1;
                    copy.id = ProfileId(format!("{}-copy-{}", copy.id.0, suffix));
                    copy.name = format!("{} (copie)", copy.name);
                    state.profiles.push(copy.clone());
                    state.persist_profiles();
                    copy
                });
            let _ = reply.send(res);
        }
        Command::ReorderProfiles { order, reply } => {
            let mut reordered = Vec::with_capacity(state.profiles.len());
            for id in order {
                if let Some(pos) = state.profiles.iter().position(|p| p.id == id) {
                    reordered.push(state.profiles.remove(pos));
                }
            }
            reordered.append(&mut state.profiles);
            state.profiles = reordered;
            state.persist_profiles();
            let _ = reply.send(Ok(()));
        }
        Command::GetAssignments(reply) => {
            let _ = reply.send(state.assignments.saved.clone());
        }
        Command::SaveAssignment {
            device_id,
            profile_id,
            reply,
        } => {
            state.assignments.save_assignment(device_id, profile_id);
            state.persist_assignments();
            state.refresh_live_profiles();
            let _ = reply.send(Ok(()));
        }
        Command::ClearAssignment { device_id, reply } => {
            state.assignments.clear_assignment(&device_id);
            state.persist_assignments();
            state.refresh_live_profiles();
            let _ = reply.send(Ok(()));
        }
        Command::PreviewProfile {
            device_id,
            profile_id,
            reply,
        } => {
            state.assignments.preview(device_id, profile_id);
            state.refresh_live_profiles();
            let _ = reply.send(Ok(()));
        }
        Command::CancelPreview { device_id, reply } => {
            state.assignments.cancel_preview(&device_id);
            state.refresh_live_profiles();
            let _ = reply.send(Ok(()));
        }
        Command::GetPriorityList(reply) => {
            let _ = reply.send(state.routing.priority_list.clone());
        }
        Command::SetPriorityList { order, reply } => {
            state.routing.priority_list.set_order(order);
            state.persist_routing();
            let new_primary = state.routing.priority_list.pick(&state.devices);
            if new_primary != state.primary_device {
                let old = state.primary_device.clone();
                state.primary_device = new_primary.clone();
                state.assignments.clear_all_previews();
                state.sync_primary_channel_to_device();
                state.rebuild_capture_pipeline();
                let _ = state.event_tx.send(Event::OutputSwitched {
                    from: old,
                    to: new_primary,
                    reason: "priority_reordered".into(),
                });
            }
            let _ = reply.send(Ok(()));
        }
        Command::ForgetDevice { device_id, reply } => {
            state.routing.priority_list.forget(&device_id);
            state.persist_routing();
            let _ = reply.send(Ok(()));
        }
        Command::SetActiveOutputs { outputs, reply } => {
            // Met à jour à chaud volume/mute/délai si les mêmes sorties sont déjà ouvertes,
            // sinon reconstruit le pipeline multi-sortie.
            let same_devices = state.pipeline.as_ref().is_some_and(|p| {
                p.outputs.len() == outputs.len()
                    && p.outputs
                        .iter()
                        .zip(&outputs)
                        .all(|(a, b)| a.device_id == b.device_id)
            });

            state.routing.active_outputs = outputs.clone();
            state.persist_routing();

            if same_devices {
                if let Some(pipe) = &state.pipeline {
                    for (ctrl, spec) in pipe.outputs.iter().zip(&outputs) {
                        ctrl.volume_bits
                            .store(spec.volume.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
                        ctrl.muted.store(spec.muted, Ordering::Relaxed);
                        ctrl.delay_ms_bits
                            .store(spec.delay_ms.to_bits(), Ordering::Relaxed);
                    }
                }
                state.refresh_live_profiles();
            } else {
                state.rebuild_capture_pipeline();
            }
            let _ = reply.send(Ok(()));
        }
        Command::SetMixerChannels { channels, reply } => {
            // Vérifie si la topologie (tranches, appareils, apps isolées) a changé.
            let topology_same = state.mixer_channels.len() == channels.len()
                && state
                    .mixer_channels
                    .iter()
                    .zip(&channels)
                    .all(|(a, b)| {
                        a.id == b.id
                            && a.device_id == b.device_id
                            && a.is_primary == b.is_primary
                            && a.app_exes == b.app_exes
                    });

            // Synchronise les copies de profil par tranche : si le profile_id a changé,
            // recharge le profil correspondant ; sinon conserve la copie en cours d'édition.
            for ch in &channels {
                let prev_profile_id = state
                    .mixer_channels
                    .iter()
                    .find(|old| old.id == ch.id)
                    .map(|old| &old.profile_id);
                if prev_profile_id != Some(&ch.profile_id)
                    || !state.strip_profiles.contains_key(&ch.id)
                {
                    let prof = state.find_profile(&ch.profile_id);
                    state.strip_profiles.insert(ch.id.clone(), prof);
                }
            }
            let active_ids: Vec<&str> = channels.iter().map(|c| c.id.as_str()).collect();
            state
                .strip_profiles
                .retain(|k, _| active_ids.contains(&k.as_str()));

            // Maintient routing.active_outputs cohérent pour la persistance et le mode V1.
            let mut active_outputs: Vec<ActiveOutput> = Vec::new();
            for ch in &channels {
                if !active_outputs.iter().any(|o| o.device_id == ch.device_id) {
                    active_outputs.push(ActiveOutput {
                        device_id: ch.device_id.clone(),
                        profile_id: ch.profile_id.clone(),
                        volume: ch.volume,
                        muted: ch.muted,
                        delay_ms: ch.delay_ms,
                    });
                }
            }
            state.routing.active_outputs = active_outputs;
            state.routing.mixer_channels = channels.clone();
            state.mixer_channels = channels.clone();
            state.persist_routing();

            if topology_same && state.pipeline.is_some() {
                if let Some(pipe) = &state.pipeline {
                    for ch in &channels {
                        for ctrl in &pipe.outputs {
                            if ctrl.strip_id == ch.id {
                                ctrl.volume_bits
                                    .store(ch.volume.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
                                ctrl.muted.store(ch.muted, Ordering::Relaxed);
                                ctrl.delay_ms_bits
                                    .store(ch.delay_ms.to_bits(), Ordering::Relaxed);
                                ctrl.ducking_enabled
                                    .store(ch.ducking_enabled && !ch.is_primary, Ordering::Relaxed);
                                ctrl.ducking_amount_bits.store(
                                    ch.ducking_amount.clamp(0.1, 0.9).to_bits(),
                                    Ordering::Relaxed,
                                );
                            }
                        }
                    }
                }
                state.refresh_live_profiles();
            } else {
                state.rebuild_capture_pipeline();
            }
            let _ = reply.send(Ok(()));
        }
        Command::GetMixerChannels(reply) => {
            let _ = reply.send(state.mixer_channels.clone());
        }
        Command::SetStripBand {
            strip_id,
            band_index,
            patch,
        } => {
            if let Some(prof) = state.strip_profiles.get_mut(&strip_id) {
                if let Some(band) = prof.bands.get_mut(band_index) {
                    if let Some(f) = patch.freq_hz {
                        band.freq_hz = f.clamp(20.0, 20_000.0);
                    }
                    if let Some(g) = patch.gain_db {
                        band.gain_db = g.clamp(-15.0, 15.0);
                    }
                    if let Some(q) = patch.q {
                        band.q = q.clamp(0.1, 20.0);
                    }
                    if let Some(k) = patch.kind {
                        band.kind = k;
                    }
                    if let Some(en) = patch.enabled {
                        band.enabled = en;
                    }
                }
            }
            state.refresh_single_strip(&strip_id);
        }
        Command::SetStripPreamp {
            strip_id,
            preamp_db,
        } => {
            if let Some(prof) = state.strip_profiles.get_mut(&strip_id) {
                prof.preamp_db = preamp_db.clamp(-15.0, 15.0);
            }
            state.refresh_single_strip(&strip_id);
        }
        Command::SetStripProfile { strip_id, profile } => {
            state.strip_profiles.insert(strip_id.clone(), profile);
            state.refresh_single_strip(&strip_id);
        }
        Command::SetBand {
            device_id,
            band_index,
            patch,
        } => {
            let fallback = state.default_profile_id();
            let profile_id = state.assignments.applied_for(&device_id, &fallback);
            if let Some(prof) = state.profiles.iter_mut().find(|p| p.id == profile_id) {
                if let Some(band) = prof.bands.get_mut(band_index) {
                    if let Some(f) = patch.freq_hz {
                        band.freq_hz = f.clamp(20.0, 20_000.0);
                    }
                    if let Some(g) = patch.gain_db {
                        band.gain_db = g.clamp(-15.0, 15.0);
                    }
                    if let Some(q) = patch.q {
                        band.q = q.clamp(0.1, 20.0);
                    }
                    if let Some(k) = patch.kind {
                        band.kind = k;
                    }
                    if let Some(en) = patch.enabled {
                        band.enabled = en;
                    }
                }
            }
            state.refresh_live_profiles();
        }
        Command::SetPreamp {
            device_id,
            preamp_db,
        } => {
            let fallback = state.default_profile_id();
            let profile_id = state.assignments.applied_for(&device_id, &fallback);
            if let Some(prof) = state.profiles.iter_mut().find(|p| p.id == profile_id) {
                prof.preamp_db = preamp_db.clamp(-15.0, 15.0);
            }
            state.refresh_live_profiles();
        }
        Command::SetEqMode {
            profile_id,
            mode,
            reply,
        } => {
            if let Some(prof) = state.profiles.iter_mut().find(|p| p.id == profile_id) {
                prof.mode = mode;
                state.persist_profiles();
                let _ = reply.send(Ok(()));
            } else {
                let _ = reply.send(Err(Error::Config(format!(
                    "profil introuvable : {}",
                    profile_id.0
                ))));
            }
        }
        Command::SetBypass(enabled) => {
            state.bypassed = enabled;
            state.refresh_live_profiles();
            info!(bypassed = enabled, "État bypass mis à jour");
        }
        Command::GetBypass(reply) => {
            let _ = reply.send(state.bypassed);
        }
        Command::ImportPresets { json, reply } => {
            let res = import_presets_json(&json, &state.profiles).map(|imported| {
                state.profiles.extend(imported.clone());
                state.persist_profiles();
                imported
            });
            let _ = reply.send(res);
        }
        Command::ExportPresets { ids, reply } => {
            let selected: Vec<Profile> = if ids.is_empty() {
                state.profiles.clone()
            } else {
                state
                    .profiles
                    .iter()
                    .filter(|p| ids.contains(&p.id))
                    .cloned()
                    .collect()
            };
            let _ = reply.send(export_presets_json(&selected));
        }
        Command::GetSettings(reply) => {
            let _ = reply.send(state.settings.clone());
        }
        Command::SetSettings { settings, reply } => {
            state.settings = settings.clone();
            state.persist_settings();
            state.refresh_live_profiles();
            state.sync_auto_preset();
            let _ = state.event_tx.send(Event::SettingsChanged { settings });
            let _ = reply.send(Ok(()));
        }
        Command::CableStatus(reply) => {
            state.cable_status = state.platform.cable_status();
            let _ = reply.send(state.cable_status.clone());
        }
        Command::GetAudioHealth(reply) => {
            let mode = if state.v2_active && state.pipeline.is_some() {
                "v2_process".to_string()
            } else if state.pipeline.is_some() {
                "v1_cable".to_string()
            } else {
                "idle".to_string()
            };

            let primary_info = state
                .primary_device
                .as_ref()
                .and_then(|id| state.devices.iter().find(|d| &d.id == id));

            let sample_rate_hz = state
                .pipeline
                .as_ref()
                .and_then(|p| p.outputs.first().map(|o| o.sample_rate))
                .unwrap_or(48_000);
            let channels = primary_info.map(|d| d.channels).unwrap_or(2);
            let active_output_name = primary_info.map(|d| d.name.clone());

            let primary_strip = state.mixer_channels.iter().find(|c| c.is_primary);
            let mut seen_exes: HashMap<String, CapturedAppEntry> = HashMap::new();
            let sessions = if state.v2_active {
                state.platform.list_audio_session_pids()
            } else {
                Vec::new()
            };

            for (_pid, exe_lower) in sessions {
                if seen_exes.contains_key(&exe_lower) {
                    continue;
                }
                let matched_strip = state
                    .mixer_channels
                    .iter()
                    .find(|ch| {
                        !ch.is_primary
                            && ch
                                .app_exes
                                .iter()
                                .any(|a| a.eq_ignore_ascii_case(&exe_lower))
                    })
                    .or(primary_strip);

                let (strip_id, strip_label) = match matched_strip {
                    Some(ch) => (
                        ch.id.clone(),
                        if ch.is_primary {
                            "Principal".to_string()
                        } else {
                            ch.label.clone()
                        },
                    ),
                    None => ("strip-main".to_string(), "Principal".to_string()),
                };

                let stem = std::path::Path::new(&exe_lower)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| exe_lower.clone());
                let mut chars = stem.chars();
                let name = match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => stem,
                };
                let icon_data_url = state.platform.app_icon_data_url(&exe_lower);

                seen_exes.insert(
                    exe_lower.clone(),
                    CapturedAppEntry {
                        exe: exe_lower,
                        name,
                        strip_id,
                        strip_label,
                        icon_data_url,
                    },
                );
            }

            let mut captured_apps: Vec<CapturedAppEntry> = seen_exes.into_values().collect();
            captured_apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

            let health = AudioHealth {
                mode,
                active_output_name,
                sample_rate_hz,
                channels,
                buffer_cushion_ms: if state.v2_active { 50 } else { 20 },
                cable_default: state.cable_status.is_default_output,
                captured_apps,
            };
            let _ = reply.send(health);
        }
        Command::ListAudioApps(reply) => {
            let _ = reply.send(state.platform.list_audio_apps());
        }
        Command::SetAudioAppVolume { exe, volume } => {
            let _ = state.platform.set_audio_app_volume(&exe, volume);
        }
        Command::SetSpectrumActive(active) => {
            state.spectrum_enabled.store(active, Ordering::Relaxed);
        }
        Command::PlayLrTest { strip_id } => {
            if let Some(pipe) = &state.pipeline {
                for out in &pipe.outputs {
                    if out.strip_id == strip_id {
                        out.lr_test_pos.store(0, Ordering::Relaxed);
                    }
                }
            }
        }
        Command::StartTestTone {
            device_id,
            profile,
            reply,
        } => {
            state.stop_spectrum_thread();
            state.pipeline = None;

            let result = match state.platform.open_output(&device_id) {
                Some(device) => open_test_tone_output(&device, device_id.clone(), &profile, state.bypassed),
                None => Err(Error::DeviceNotFound(device_id.0.clone())),
            };

            match result {
                Ok(ctrl) => {
                    state.pipeline = Some(PipelineState {
                        _input_stream: None,
                        loopback_entries: Vec::new(),
                        _output_streams: Vec::new(),
                        outputs: vec![ctrl],
                    });
                    let _ = state.event_tx.send(Event::OutputSwitched {
                        from: None,
                        to: Some(device_id),
                        reason: "test_tone".into(),
                    });
                    let _ = reply.send(Ok(()));
                }
                Err(e) => {
                    let _ = reply.send(Err(e));
                }
            }
        }
        Command::StartCapture {
            output_device_id,
            profile,
            reply,
        } => {
            state.assignments.preview(output_device_id.clone(), profile.id.clone());
            if !state.profiles.iter().any(|p| p.id == profile.id) {
                state.profiles.push(profile);
            }
            state.primary_device = Some(output_device_id);
            if state.platform.open_virtual_cable_capture().is_err() {
                let _ = reply.send(Err(Error::VirtualCableUnavailable));
            } else {
                state.rebuild_capture_pipeline();
                let _ = reply.send(Ok(()));
            }
        }
        Command::UpdateProfile(profile) => {
            if let Some(existing) = state.profiles.iter_mut().find(|p| p.id == profile.id) {
                *existing = profile.clone();
            } else {
                state.profiles.push(profile.clone());
            }
            if let Some(pipe) = &state.pipeline {
                for out in &pipe.outputs {
                    let compiled = CompiledProfile::compile_with_options(
                        &profile,
                        out.sample_rate as f32,
                        0.0,
                        state.bypassed,
                        profile.limiter_enabled,
                        state.settings.auto_headroom,
                    );
                    out.shared_profile.store(Arc::new(compiled));
                }
            }
        }
        Command::StopOutput => {
            state.stop_spectrum_thread();
            state.pipeline = None;
        }
        Command::Shutdown(_) => {}
    }
}

/// Générateur de signal de test multi-fréquences (110 Hz + 440 Hz + 3520 Hz).
struct TestToneGen {
    phases: [f32; 3],
    increments: [f32; 3],
    amplitude: f32,
}

impl TestToneGen {
    fn new(sample_rate: u32, amplitude: f32) -> Self {
        let sr = sample_rate.max(1) as f32;
        Self {
            phases: [0.0; 3],
            increments: [TAU * 110.0 / sr, TAU * 440.0 / sr, TAU * 3520.0 / sr],
            amplitude,
        }
    }

    #[inline]
    fn next_sample(&mut self) -> f32 {
        let s = 0.45 * self.phases[0].sin()
            + 0.35 * self.phases[1].sin()
            + 0.20 * self.phases[2].sin();
        for (p, inc) in self.phases.iter_mut().zip(self.increments) {
            *p += inc;
            if *p >= TAU {
                *p -= TAU;
            }
        }
        s * self.amplitude
    }
}

fn open_test_tone_output(
    device: &cpal::Device,
    device_id: DeviceId,
    profile: &Profile,
    bypassed: bool,
) -> Result<OutputControl> {
    let supported = device
        .default_output_config()
        .map_err(|e| Error::Audio(format!("default_output_config : {e}")))?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels();
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();

    let compiled = CompiledProfile::compile(profile, sample_rate as f32, 0.0, bypassed, true);
    let shared = shared_profile(compiled);
    let processor = EqProcessor::new(channels, sample_rate, Arc::clone(&shared));
    let stream_failed = Arc::new(AtomicBool::new(false));

    let stream = match sample_format {
        SampleFormat::F32 => {
            build_test_stream::<f32>(device, &config, processor, Arc::clone(&stream_failed))?
        }
        SampleFormat::I16 => {
            build_test_stream::<i16>(device, &config, processor, Arc::clone(&stream_failed))?
        }
        SampleFormat::U16 => {
            build_test_stream::<u16>(device, &config, processor, Arc::clone(&stream_failed))?
        }
        SampleFormat::I32 => {
            build_test_stream::<i32>(device, &config, processor, Arc::clone(&stream_failed))?
        }
        other => {
            return Err(Error::Audio(format!(
                "format d'échantillon non supporté : {other:?}"
            )));
        }
    };

    stream
        .play()
        .map_err(|e| Error::Audio(format!("stream.play() : {e}")))?;

    Ok(OutputControl {
        strip_id: "strip-test".into(),
        device_id,
        sample_rate,
        shared_profile: shared,
        volume_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
        muted: Arc::new(AtomicBool::new(false)),
        delay_ms_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        peak_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        ducking_enabled: Arc::new(AtomicBool::new(false)),
        ducking_amount_bits: Arc::new(AtomicU32::new(0.5_f32.to_bits())),
        lr_test_pos: Arc::new(AtomicU32::new(u32::MAX)),
        add_cons_tx: None,
        reclaim_rx: None,
        _stream: Some(stream),
        _stream_failed: stream_failed,
    })
}

fn build_test_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut processor: EqProcessor,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream>
where
    T: Sample + cpal::SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels.max(1));
    let mut tone = TestToneGen::new(config.sample_rate.0, 0.14);
    let err_flag = Arc::clone(&stream_failed);

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                const SCRATCH_CAP: usize = 2048;
                let max_frames = (SCRATCH_CAP / channels).max(1);
                let chunk_samples = max_frames * channels;
                let mut scratch = [0.0_f32; SCRATCH_CAP];

                let mut offset = 0;
                while offset < data.len() {
                    let len = (data.len() - offset).min(chunk_samples);
                    let frames = len / channels;
                    let aligned_len = frames * channels;
                    if aligned_len == 0 {
                        for out in &mut data[offset..] {
                            *out = T::from_sample(0.0_f32);
                        }
                        break;
                    }

                    let buf = &mut scratch[..aligned_len];
                    for f in 0..frames {
                        let sample = tone.next_sample();
                        let base = f * channels;
                        for c in 0..channels {
                            buf[base + c] = sample;
                        }
                    }

                    processor.process_interleaved(buf);
                    for (dst, &src) in data[offset..offset + aligned_len].iter_mut().zip(buf.iter())
                    {
                        *dst = T::from_sample(src);
                    }
                    offset += aligned_len;
                }
            },
            move |_err| {
                err_flag.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| Error::Audio(format!("build_output_stream : {e}")))
}

fn build_fanout_input_stream(
    device: &cpal::Device,
    format: SampleFormat,
    config: &StreamConfig,
    producers: Vec<ringbuf::HeapProd<f32>>,
    spec_prod: ringbuf::HeapProd<f32>,
    spec_enabled: Arc<AtomicBool>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream> {
    match format {
        SampleFormat::F32 => build_fanout_input_typed::<f32>(
            device,
            config,
            producers,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::I16 => build_fanout_input_typed::<i16>(
            device,
            config,
            producers,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::U16 => build_fanout_input_typed::<u16>(
            device,
            config,
            producers,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::I32 => build_fanout_input_typed::<i32>(
            device,
            config,
            producers,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        other => Err(Error::Audio(format!(
            "format de capture non supporté : {other:?}"
        ))),
    }
}

fn build_fanout_input_typed<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut producers: Vec<ringbuf::HeapProd<f32>>,
    mut spec_prod: ringbuf::HeapProd<f32>,
    spec_enabled: Arc<AtomicBool>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream>
where
    T: Sample + cpal::SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let err_flag = Arc::clone(&stream_failed);
    let mut thread_boosted = false;

    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                if !thread_boosted {
                    thread_boosted = true;
                    crate::platform::boost_current_audio_thread();
                }
                const SCRATCH_CAP: usize = 2048;
                let mut scratch = [0.0_f32; SCRATCH_CAP];
                let mut mono = [0.0_f32; SCRATCH_CAP];
                let want_spec = spec_enabled.load(Ordering::Relaxed);

                let mut offset = 0;
                while offset < data.len() {
                    let max_len = (SCRATCH_CAP / channels).max(1) * channels;
                    let len = (data.len() - offset).min(max_len);
                    for (dst, &src) in scratch[..len].iter_mut().zip(&data[offset..offset + len]) {
                        *dst = f32::from_sample(src);
                    }
                    for prod in &mut producers {
                        let _ = prod.push_slice(&scratch[..len]);
                    }
                    if want_spec {
                        let frames = len / channels;
                        for f in 0..frames {
                            let mut sum = 0.0_f32;
                            for c in 0..channels {
                                sum += scratch[f * channels + c];
                            }
                            mono[f] = sum / (channels as f32);
                        }
                        let _ = spec_prod.push_slice(&mono[..frames]);
                    }
                    offset += len;
                }
            },
            move |_err| {
                err_flag.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| Error::Audio(format!("build_input_stream : {e}")))
}

#[allow(clippy::too_many_arguments)]
fn build_multi_output_stream(
    device: &cpal::Device,
    format: SampleFormat,
    config: &StreamConfig,
    cons: ringbuf::HeapCons<f32>,
    matrix: MixMatrix,
    processor: EqProcessor,
    delay_line: DelayLine,
    volume_bits: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    delay_ms_bits: Arc<AtomicU32>,
    peak_bits: Arc<AtomicU32>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream> {
    match format {
        SampleFormat::F32 => build_multi_output_typed::<f32>(
            device,
            config,
            cons,
            matrix,
            processor,
            delay_line,
            volume_bits,
            muted,
            delay_ms_bits,
            peak_bits,
            stream_failed,
        ),
        SampleFormat::I16 => build_multi_output_typed::<i16>(
            device,
            config,
            cons,
            matrix,
            processor,
            delay_line,
            volume_bits,
            muted,
            delay_ms_bits,
            peak_bits,
            stream_failed,
        ),
        SampleFormat::U16 => build_multi_output_typed::<u16>(
            device,
            config,
            cons,
            matrix,
            processor,
            delay_line,
            volume_bits,
            muted,
            delay_ms_bits,
            peak_bits,
            stream_failed,
        ),
        SampleFormat::I32 => build_multi_output_typed::<i32>(
            device,
            config,
            cons,
            matrix,
            processor,
            delay_line,
            volume_bits,
            muted,
            delay_ms_bits,
            peak_bits,
            stream_failed,
        ),
        other => Err(Error::Audio(format!(
            "format de sortie non supporté : {other:?}"
        ))),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_multi_output_typed<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cons: ringbuf::HeapCons<f32>,
    matrix: MixMatrix,
    mut processor: EqProcessor,
    mut delay_line: DelayLine,
    volume_bits: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    delay_ms_bits: Arc<AtomicU32>,
    peak_bits: Arc<AtomicU32>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream>
where
    T: Sample + cpal::SizedSample + FromSample<f32>,
{
    let in_ch = usize::from(matrix.in_channels().max(1));
    let out_ch = usize::from(matrix.out_channels().max(1));
    let err_flag = Arc::clone(&stream_failed);
    let mut thread_boosted = false;

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                if !thread_boosted {
                    thread_boosted = true;
                    crate::platform::boost_current_audio_thread();
                }
                const MAX_FRAMES: usize = 256;
                const MAX_CH: usize = 8;
                let mut in_buf = [0.0_f32; MAX_FRAMES * MAX_CH];
                let mut out_buf = [0.0_f32; MAX_FRAMES * MAX_CH];

                let vol = if muted.load(Ordering::Relaxed) {
                    0.0_f32
                } else {
                    f32::from_bits(volume_bits.load(Ordering::Relaxed))
                };
                delay_line.set_delay_ms(f32::from_bits(delay_ms_bits.load(Ordering::Relaxed)));

                let frames_per_chunk = MAX_FRAMES
                    .min((MAX_FRAMES * MAX_CH) / in_ch)
                    .min((MAX_FRAMES * MAX_CH) / out_ch)
                    .max(1);

                let mut peak = 0.0_f32;
                let mut offset = 0;
                while offset < data.len() {
                    let remaining_frames = (data.len() - offset) / out_ch;
                    if remaining_frames == 0 {
                        for s in &mut data[offset..] {
                            *s = T::from_sample(0.0_f32);
                        }
                        break;
                    }

                    let frames = remaining_frames.min(frames_per_chunk);
                    let in_samples = frames * in_ch;
                    let out_samples = frames * out_ch;

                    let popped = cons.pop_slice(&mut in_buf[..in_samples]);
                    if popped < in_samples {
                        in_buf[popped..in_samples].fill(0.0);
                    }

                    matrix.mix_buffer(&in_buf[..in_samples], &mut out_buf[..out_samples]);
                    processor.process_interleaved(&mut out_buf[..out_samples]);
                    delay_line.process_interleaved(&mut out_buf[..out_samples]);

                    for (dst, &src) in data[offset..offset + out_samples]
                        .iter_mut()
                        .zip(&out_buf[..out_samples])
                    {
                        let final_sample = src * vol;
                        let a = final_sample.abs();
                        if a > peak {
                            peak = a;
                        }
                        *dst = T::from_sample(final_sample);
                    }

                    offset += out_samples;
                }

                // Publie le pic réel sans verrou pour le vumètre UI.
                let prev = f32::from_bits(peak_bits.load(Ordering::Relaxed));
                if peak > prev {
                    peak_bits.store(peak.to_bits(), Ordering::Relaxed);
                }
            },
            move |_err| {
                err_flag.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| Error::Audio(format!("build_output_stream : {e}")))
}

/// Une tranche audio indépendante alimentant un flux de sortie mixé V2.
struct MixedChannelSlot {
    consumers: [Option<HotConsumer>; MAX_SLOT_CONSUMERS],
    add_cons_rx: Receiver<HotConsumer>,
    reclaim_tx: Sender<HotConsumer>,
    matrix: MixMatrix,
    processor: EqProcessor,
    volume_bits: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    peak_bits: Arc<AtomicU32>,
    ducking_enabled: Arc<AtomicBool>,
    ducking_amount_bits: Arc<AtomicU32>,
    lr_test_pos: Arc<AtomicU32>,
}

#[allow(clippy::too_many_arguments)]
fn build_mixed_channels_output_stream(
    device: &cpal::Device,
    format: SampleFormat,
    config: &StreamConfig,
    slots: Vec<MixedChannelSlot>,
    delay_line: DelayLine,
    delay_ms_bits: Arc<AtomicU32>,
    master_volume_bits: Arc<AtomicU32>,
    spec_prod: Option<ringbuf::HeapProd<f32>>,
    spec_enabled: Arc<AtomicBool>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream> {
    match format {
        SampleFormat::F32 => build_mixed_channels_output_typed::<f32>(
            device,
            config,
            slots,
            delay_line,
            delay_ms_bits,
            master_volume_bits,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::I16 => build_mixed_channels_output_typed::<i16>(
            device,
            config,
            slots,
            delay_line,
            delay_ms_bits,
            master_volume_bits,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::U16 => build_mixed_channels_output_typed::<u16>(
            device,
            config,
            slots,
            delay_line,
            delay_ms_bits,
            master_volume_bits,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        SampleFormat::I32 => build_mixed_channels_output_typed::<i32>(
            device,
            config,
            slots,
            delay_line,
            delay_ms_bits,
            master_volume_bits,
            spec_prod,
            spec_enabled,
            stream_failed,
        ),
        other => Err(Error::Audio(format!(
            "format de sortie V2 non supporté : {other:?}"
        ))),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_mixed_channels_output_typed<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut slots: Vec<MixedChannelSlot>,
    mut delay_line: DelayLine,
    delay_ms_bits: Arc<AtomicU32>,
    master_volume_bits: Arc<AtomicU32>,
    mut spec_prod: Option<ringbuf::HeapProd<f32>>,
    spec_enabled: Arc<AtomicBool>,
    stream_failed: Arc<AtomicBool>,
) -> Result<Stream>
where
    T: Sample + cpal::SizedSample + FromSample<f32>,
{
    let out_ch = usize::from(config.channels.max(1));
    let out_sr = config.sample_rate.0.max(8_000) as f32;
    let target_frames = ((config.sample_rate.0 as usize) / 16).max(512);
    let err_flag = Arc::clone(&stream_failed);
    let mut thread_boosted = false;
    let mut last_cb_end: Option<Instant> = None;
    // État temps réel du Ducking automatique (zéro allocation, zéro verrou).
    let mut duck_gain: f32 = 1.0;
    let mut duck_hold_frames: usize = 0;
    let mut duck_held_target: f32 = 1.0;
    let duck_hold_max: usize = ((out_sr * 0.70) as usize).max(1);

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let cb_start = Instant::now();
                if let Some(prev) = last_cb_end {
                    let gap_ms = cb_start.saturating_duration_since(prev).as_millis().min(u32::MAX as u128) as u32;
                    crate::platform::audio_telemetry().record_callback_gap_ms(gap_ms);
                }
                if !thread_boosted {
                    thread_boosted = true;
                    crate::platform::boost_current_audio_thread();
                }
                // Zéro allocation, zéro verrou, zéro log : tout est sur la pile.
                const MAX_FRAMES: usize = 256;
                const MAX_CH: usize = 8;
                let mut in_buf = [0.0_f32; MAX_FRAMES * MAX_CH];
                let mut slot_buf = [0.0_f32; MAX_FRAMES * MAX_CH];
                let mut mix_buf = [0.0_f32; MAX_FRAMES * MAX_CH];
                let mut mono_buf = [0.0_f32; MAX_FRAMES];

                delay_line.set_delay_ms(f32::from_bits(delay_ms_bits.load(Ordering::Relaxed)));
                let master_vol = f32::from_bits(master_volume_bits.load(Ordering::Relaxed));
                let want_spec = spec_prod.is_some() && spec_enabled.load(Ordering::Relaxed);

                // Branchement / retrait à chaud des flux processus + régulation de dérive
                // évaluée UNE fois par callback audio (zéro allocation, zéro verrou, zéro clic).
                for slot in &mut slots {
                    let in_ch = usize::from(slot.matrix.in_channels().max(1));
                    for entry in &mut slot.consumers {
                        let is_dead = entry
                            .as_ref()
                            .is_some_and(|c| c.dead.load(Ordering::Relaxed));
                        if is_dead {
                            if let Some(c) = entry.take() {
                                let _ = slot.reclaim_tx.try_send(c);
                            }
                        } else if let Some(hc) = entry.as_mut() {
                            hc.update_drift_rate(target_frames, in_ch);
                        }
                    }
                    while let Ok(new_c) = slot.add_cons_rx.try_recv() {
                        if let Some(free) = slot.consumers.iter_mut().find(|e| e.is_none()) {
                            *free = Some(new_c);
                        } else {
                            let _ = slot.reclaim_tx.try_send(new_c);
                        }
                    }
                }

                let frames_per_chunk = MAX_FRAMES
                    .min((MAX_FRAMES * MAX_CH) / out_ch)
                    .min((MAX_FRAMES * MAX_CH) / 2)
                    .max(1);

                let mut offset = 0;
                while offset < data.len() {
                    let remaining_frames = (data.len() - offset) / out_ch;
                    if remaining_frames == 0 {
                        for s in &mut data[offset..] {
                            *s = T::from_sample(0.0_f32);
                        }
                        break;
                    }

                    let frames = remaining_frames.min(frames_per_chunk);
                    let out_samples = frames * out_ch;
                    mix_buf[..out_samples].fill(0.0);

                    let mut any_duck_enabled = false;
                    let mut duck_triggered = false;
                    let mut duck_amount_max = 0.0_f32;

                    for slot in &mut slots {
                        let in_ch = usize::from(slot.matrix.in_channels().max(1));
                        let in_samples = frames * in_ch;
                        in_buf[..in_samples].fill(0.0);

                        for entry in &mut slot.consumers {
                            if let Some(hc) = entry.as_mut() {
                                hc.mix_resampled_into(&mut in_buf[..in_samples], frames, in_ch);
                            }
                        }

                        // Test G / D temps réel (0.35 s gauche 440 Hz -> 0.15 s pause -> 0.35 s droite 554 Hz),
                        // injecté avant `slot.processor` pour valider réellement la Balance et l'Inversion G/D.
                        let test_pos = slot.lr_test_pos.load(Ordering::Relaxed);
                        let left_end = (out_sr * 0.35) as u32;
                        let gap_end = (out_sr * 0.50) as u32;
                        let right_end = (out_sr * 0.85) as u32;
                        let fade_len = (out_sr * 0.015).max(1.0);
                        if test_pos < right_end {
                            let mut pos = test_pos;
                            for f in 0..frames {
                                if pos >= right_end {
                                    break;
                                }
                                let base = f * in_ch;
                                if pos < left_end {
                                    let env = ((pos as f32) / fade_len)
                                        .min(((left_end - pos) as f32) / fade_len)
                                        .clamp(0.0, 1.0);
                                    let s = (TAU * 440.0 * (pos as f32) / out_sr).sin() * 0.22 * env;
                                    in_buf[base] += s;
                                } else if pos >= gap_end {
                                    let rpos = pos - gap_end;
                                    let rlen = right_end - gap_end;
                                    let env = ((rpos as f32) / fade_len)
                                        .min(((rlen - rpos) as f32) / fade_len)
                                        .clamp(0.0, 1.0);
                                    let s = (TAU * 554.37 * (rpos as f32) / out_sr).sin() * 0.22 * env;
                                    if in_ch > 1 {
                                        in_buf[base + 1] += s;
                                    } else {
                                        in_buf[base] += s;
                                    }
                                }
                                pos += 1;
                            }
                            slot.lr_test_pos.store(
                                if pos >= right_end { u32::MAX } else { pos },
                                Ordering::Relaxed,
                            );
                        }

                        slot.matrix
                            .mix_buffer(&in_buf[..in_samples], &mut slot_buf[..out_samples]);
                        slot.processor
                            .process_interleaved(&mut slot_buf[..out_samples]);

                        let is_muted = slot.muted.load(Ordering::Relaxed);
                        let vol = if is_muted {
                            0.0_f32
                        } else {
                            f32::from_bits(slot.volume_bits.load(Ordering::Relaxed))
                        };
                        let is_duck_source = slot.ducking_enabled.load(Ordering::Relaxed);
                        if is_duck_source {
                            any_duck_enabled = true;
                        }
                        // Les tranches NON-source (ex. Principal / musique / jeu) subissent l'atténuation ducking.
                        let effective_vol = if is_duck_source { vol } else { vol * duck_gain };

                        let mut slot_peak = 0.0_f32;
                        let mut slot_sum_sq = 0.0_f32;
                        for (m, &s) in mix_buf[..out_samples]
                            .iter_mut()
                            .zip(&slot_buf[..out_samples])
                        {
                            let v = s * effective_vol;
                            let a = v.abs();
                            if a > slot_peak {
                                slot_peak = a;
                            }
                            slot_sum_sq += v * v;
                            *m += v;
                        }

                        // Seuil vocal (~-36.5 dBFS) sur une tranche Ducking active.
                        if is_duck_source && !is_muted && slot_peak > 0.015 {
                            duck_triggered = true;
                            let amt = f32::from_bits(slot.ducking_amount_bits.load(Ordering::Relaxed))
                                .clamp(0.1, 0.9);
                            if amt > duck_amount_max {
                                duck_amount_max = amt;
                            }
                        }

                        // Publie le niveau RMS perçu (pondéré par le volume maître Windows) pour un
                        // vumètre vivant et naturel qui ne reste pas collé à 100 % sur la musique masterisée.
                        let slot_rms = (slot_sum_sq / (out_samples.max(1) as f32)).sqrt() * master_vol;
                        let prev = f32::from_bits(slot.peak_bits.load(Ordering::Relaxed));
                        if slot_rms > prev {
                            slot.peak_bits.store(slot_rms.to_bits(), Ordering::Relaxed);
                        }
                    }

                    // Met à jour doucement l'enveloppe de ducking (attaque ~30 ms, maintien ~700 ms, retour ~450 ms).
                    if !any_duck_enabled {
                        duck_hold_frames = 0;
                    }
                    let duck_target = if duck_triggered {
                        duck_hold_frames = duck_hold_max;
                        duck_held_target = (1.0 - duck_amount_max).clamp(0.1, 1.0);
                        duck_held_target
                    } else if duck_hold_frames > 0 {
                        duck_hold_frames = duck_hold_frames.saturating_sub(frames);
                        duck_held_target
                    } else {
                        1.0_f32
                    };
                    let dt = (frames as f32) / out_sr;
                    let tau = if duck_target < duck_gain { 0.030 } else { 0.450 };
                    let alpha = 1.0 - (-dt / tau).exp();
                    duck_gain += (duck_target - duck_gain) * alpha;

                    delay_line.process_interleaved(&mut mix_buf[..out_samples]);

                    if want_spec {
                        if let Some(prod) = &mut spec_prod {
                            for f in 0..frames {
                                let mut sum = 0.0_f32;
                                for c in 0..out_ch {
                                    sum += mix_buf[f * out_ch + c];
                                }
                                mono_buf[f] = sum / (out_ch as f32);
                            }
                            let _ = prod.push_slice(&mono_buf[..frames]);
                        }
                    }

                    let mut clipped = 0u64;
                    for (dst, &src) in data[offset..offset + out_samples]
                        .iter_mut()
                        .zip(&mix_buf[..out_samples])
                    {
                        let out_s = src * master_vol;
                        if out_s.abs() > 1.0 {
                            clipped += 1;
                        }
                        *dst = T::from_sample(out_s);
                    }
                    if clipped > 0 {
                        crate::platform::audio_telemetry()
                            .clip_samples
                            .fetch_add(clipped, Ordering::Relaxed);
                    }

                    offset += out_samples;
                }
                let cb_end = Instant::now();
                let cb_us = cb_end
                    .saturating_duration_since(cb_start)
                    .as_micros()
                    .min(u32::MAX as u128) as u32;
                crate::platform::audio_telemetry().record_callback_us(cb_us);
                last_cb_end = Some(cb_end);
            },
            move |_err| {
                err_flag.store(true, Ordering::Relaxed);
                crate::platform::audio_telemetry()
                    .stream_errors
                    .fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| Error::Audio(format!("build_output_stream V2 : {e}")))
}

#[cfg(test)]
mod tests {
    use std::any::Any;
    use std::sync::Mutex;

    use super::*;
    use crate::platform::{CaptureSource, ChannelLayout};

    struct FakePlatform {
        devices: Mutex<Vec<DeviceInfo>>,
        notif_tx: Mutex<Option<Sender<DeviceNotif>>>,
    }

    impl FakePlatform {
        fn new(devices: Vec<DeviceInfo>) -> Self {
            Self {
                devices: Mutex::new(devices),
                notif_tx: Mutex::new(None),
            }
        }

        fn trigger_change(&self, next: Vec<DeviceInfo>) {
            *self.devices.lock().unwrap() = next;
            if let Some(tx) = self.notif_tx.lock().unwrap().as_ref() {
                let _ = tx.send(DeviceNotif::Changed);
            }
        }
    }

    impl Platform for FakePlatform {
        fn list_outputs(&self) -> Vec<DeviceInfo> {
            self.devices.lock().unwrap().clone()
        }

        fn open_output(&self, _id: &DeviceId) -> Option<cpal::Device> {
            None
        }

        fn open_virtual_cable_capture(&self) -> Result<CaptureSource> {
            Err(Error::VirtualCableUnavailable)
        }

        fn watch_devices(&self, tx: Sender<DeviceNotif>) -> Box<dyn Any> {
            *self.notif_tx.lock().unwrap() = Some(tx);
            Box::new(())
        }
    }

    fn fake_dev(id: &str, connected: bool) -> DeviceInfo {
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
    fn engine_handles_assignments_previews_and_priority_switch_via_watcher() {
        let platform = Arc::new(FakePlatform::new(vec![
            fake_dev("headset", true),
            fake_dev("speakers", true),
        ]));
        let engine = Engine::start(Arc::clone(&platform) as Arc<dyn Platform>);
        let handle = engine.handle();

        // Assignation et aperçu
        let dev_a = DeviceId("headset".into());
        let gaming = ProfileId("builtin-gaming".into());
        let music = ProfileId("builtin-music".into());

        handle.save_assignment(dev_a.clone(), gaming.clone()).unwrap();
        handle.preview_profile(dev_a.clone(), music.clone()).unwrap();

        let outputs = handle.list_outputs().unwrap();
        let hs = outputs.iter().find(|o| o.info.id == dev_a).unwrap();
        assert!(hs.is_primary);
        assert!(hs.is_preview);
        assert_eq!(hs.applied_profile_id, music);
        assert_eq!(hs.saved_profile_id, Some(gaming));

        // Débranchement du casque via le watcher -> bascule automatique sur speakers
        platform.trigger_change(vec![
            fake_dev("headset", false),
            fake_dev("speakers", true),
        ]);

        let mut switched_to_speakers = false;
        for _ in 0..5 {
            if let Ok(ev) = engine.events().recv_timeout(Duration::from_millis(200)) {
                if let Event::OutputSwitched { to, .. } = ev {
                    if to == Some(DeviceId("speakers".into())) {
                        switched_to_speakers = true;
                        break;
                    }
                }
            }
        }
        assert!(switched_to_speakers, "la sortie aurait dû basculer sur speakers");

        engine.stop();
    }

    #[test]
    fn v2_mixer_channels_isolate_strip_eq_on_same_device() {
        let platform = Arc::new(FakePlatform::new(vec![fake_dev("headset", true)]));
        let engine = Engine::start(Arc::clone(&platform) as Arc<dyn Platform>);
        let handle = engine.handle();

        let dev = DeviceId("headset".into());
        let flat = ProfileId("builtin-flat".into());
        let music = ProfileId("builtin-music".into());

        // Deux tranches sur le même casque : Principal + Spotify isolé.
        handle
            .set_mixer_channels(vec![
                MixerChannel {
                    id: "strip-main".into(),
                    device_id: dev.clone(),
                    label: "Principal".into(),
                    is_primary: true,
                    profile_id: flat.clone(),
                    volume: 1.0,
                    muted: false,
                    delay_ms: 0.0,
                    app_exes: vec![],
                    ducking_enabled: false,
                    ducking_amount: 0.5,
                },
                MixerChannel {
                    id: "strip-spotify".into(),
                    device_id: dev.clone(),
                    label: "Spotify".into(),
                    is_primary: false,
                    profile_id: music.clone(),
                    volume: 0.85,
                    muted: false,
                    delay_ms: 0.0,
                    app_exes: vec!["spotify.exe".into()],
                    ducking_enabled: false,
                    ducking_amount: 0.5,
                },
            ])
            .unwrap();

        // Modifier une bande sur strip-spotify ne doit pas muter les profils globaux
        // ni perturber strip-main.
        handle
            .set_strip_band(
                "strip-spotify".into(),
                0,
                BandPatch {
                    gain_db: Some(6.0),
                    ..Default::default()
                },
            )
            .unwrap();
        handle.set_strip_preamp("strip-spotify".into(), -2.0).unwrap();

        let profiles = handle.list_profiles().unwrap();
        let saved_music = profiles.iter().find(|p| p.id == music).unwrap();
        // Le profil enregistré ne doit pas avoir été altéré par l'édition isolée de la tranche.
        assert_ne!(saved_music.preamp_db, -2.0);

        engine.stop();
    }

    #[test]
    fn auto_locks_cable_default_and_restores_primary_on_shutdown() {
        struct CableFakePlatform {
            devices: Mutex<Vec<DeviceInfo>>,
            notif_tx: Mutex<Option<Sender<DeviceNotif>>>,
            default_id: Mutex<String>,
            history: Mutex<Vec<String>>,
        }

        impl Platform for CableFakePlatform {
            fn list_outputs(&self) -> Vec<DeviceInfo> {
                self.devices.lock().unwrap().clone()
            }
            fn open_output(&self, _id: &DeviceId) -> Option<cpal::Device> {
                None
            }
            fn open_virtual_cable_capture(&self) -> Result<CaptureSource> {
                Err(Error::VirtualCableUnavailable)
            }
            fn watch_devices(&self, tx: Sender<DeviceNotif>) -> Box<dyn Any> {
                *self.notif_tx.lock().unwrap() = Some(tx);
                Box::new(())
            }
            fn cable_status(&self) -> CableStatus {
                CableStatus {
                    installed: true,
                    is_default_output: *self.default_id.lock().unwrap() == "cable-input",
                    capture_device_name: Some("CABLE Output".into()),
                    render_device_name: Some("CABLE Input".into()),
                }
            }
            fn virtual_cable_render_id(&self) -> Option<DeviceId> {
                Some(DeviceId("cable-input".into()))
            }
            fn set_default_output(&self, id: &DeviceId) -> Result<()> {
                *self.default_id.lock().unwrap() = id.0.clone();
                self.history.lock().unwrap().push(id.0.clone());
                Ok(())
            }
        }

        let plat = Arc::new(CableFakePlatform {
            devices: Mutex::new(vec![fake_dev("headset", true)]),
            notif_tx: Mutex::new(None),
            default_id: Mutex::new("headset".into()),
            history: Mutex::new(Vec::new()),
        });

        let engine = Engine::start(Arc::clone(&plat) as Arc<dyn Platform>);
        let handle = engine.handle();
        // Synchronise le thread moteur
        let _ = handle.list_outputs().unwrap();
        // 1. Au démarrage, Aurix passe Windows sur cable-input
        assert_eq!(*plat.default_id.lock().unwrap(), "cable-input");

        // 2. Un nouvel appareil (manette DualSense) se branche et Windows bascule dessus :
        //    Aurix garde headset en #1 et remet immédiatement Windows sur cable-input.
        *plat.devices.lock().unwrap() = vec![fake_dev("headset", true), fake_dev("dualsense", true)];
        *plat.default_id.lock().unwrap() = "dualsense".into();
        if let Some(tx) = plat.notif_tx.lock().unwrap().as_ref() {
            let _ = tx.send(DeviceNotif::Changed);
        }
        let _ = engine.events().recv_timeout(Duration::from_millis(500));
        let outputs = handle.list_outputs().unwrap();
        assert!(outputs.iter().find(|o| o.info.id.0 == "headset").unwrap().is_primary);
        assert_eq!(*plat.default_id.lock().unwrap(), "cable-input");

        // 3. À la fermeture, Aurix restaure headset comme sortie par défaut Windows.
        handle.shutdown_sync();
        assert_eq!(*plat.default_id.lock().unwrap(), "headset");
        engine.stop();
    }

    #[test]
    fn hot_consumer_resampler_is_click_free_across_rate_transitions() {
        let sr = 48_000.0_f32;
        let freq = 440.0_f32;
        let max_natural_step = TAU * freq / sr; // ~0.0576

        let (mut prod, cons) = HeapRb::<f32>::new(48_000 * 2).split();
        let mut src_idx = 0usize;
        let mut push_frames = |count: usize| {
            let mut buf = Vec::with_capacity(count * 2);
            for _ in 0..count {
                let s = (TAU * freq * (src_idx as f32) / sr).sin();
                buf.push(s);
                buf.push(s);
                src_idx += 1;
            }
            let _ = prod.push_slice(&buf);
        };

        push_frames(4000);
        let mut hc = HotConsumer::new(cons, Arc::new(AtomicBool::new(false)));

        let mut prev_out: Option<f32> = None;
        let mut max_jump = 0.0_f32;
        let rates = [1.0_f64, 1.0012, 1.0005, 1.0, 0.9988, 0.9995, 1.0];

        for &r in &rates {
            hc.rate = r;
            for _ in 0..20 {
                push_frames(256);
                let mut out = [0.0_f32; 256 * 2];
                hc.mix_resampled_into(&mut out, 256, 2);
                for f in 0..256 {
                    let y = out[f * 2];
                    if let Some(p) = prev_out {
                        let jump = (y - p).abs();
                        if jump > max_jump {
                            max_jump = jump;
                        }
                    }
                    prev_out = Some(y);
                }
            }
        }

        // Aucun saut ne doit dépasser significativement la pente naturelle de la sinusoïde 440 Hz.
        assert!(
            max_jump < max_natural_step * 1.15,
            "clic/saut détecté dans HotConsumer : max_jump={max_jump:.5}, naturel={max_natural_step:.5}"
        );
    }
}
