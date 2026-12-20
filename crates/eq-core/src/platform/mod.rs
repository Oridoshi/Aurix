//! Abstraction spécifique à l'OS (Windows WASAPI / Linux PipeWire).
//! Aucun appel `windows::...` ne doit exister en dehors de `platform/windows.rs`.

use std::any::Any;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use self::windows::WindowsPlatform as CurrentPlatform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::LinuxPlatform as CurrentPlatform;

/// Identifiant stable d'un périphérique audio (ID d'endpoint WASAPI sous Windows).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

/// Disposition des canaux d'un périphérique de sortie (Section 19.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelLayout {
    Mono,
    Stereo,
    Surround51,
    Surround71,
    Other(u16),
}

impl ChannelLayout {
    pub fn from_channels(channels: u16) -> Self {
        match channels {
            1 => Self::Mono,
            2 => Self::Stereo,
            6 => Self::Surround51,
            8 => Self::Surround71,
            n => Self::Other(n),
        }
    }
}

/// Informations sur un périphérique de sortie. Le nom sert uniquement à l'affichage.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub name: String,
    pub is_default: bool,
    pub is_connected: bool,
    pub channels: u16,
    pub layout: ChannelLayout,
}

/// Source de capture audio (en V1 : le câble virtuel VB-Cable).
pub struct CaptureSource {
    pub device: cpal::Device,
    pub info: DeviceInfo,
    pub sample_rate: u32,
    pub channels: u16,
}

/// État du câble virtuel VB-Cable (Section 8 & 14).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CableStatus {
    pub installed: bool,
    pub is_default_output: bool,
    pub capture_device_name: Option<String>,
    pub render_device_name: Option<String>,
}

/// Session audio d'une application active (ex. Spotify, Discord, jeu) via `IAudioSessionManager2`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioAppInfo {
    pub name: String,
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    /// Icône réelle de l'exécutable encodée en `data:image/bmp;base64,...` (~2 Ko, mise en cache).
    #[serde(default)]
    pub icon_data_url: Option<String>,
}

/// Cible d'une capture audio par processus Windows (V2 — Section 19.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessLoopbackMode {
    /// Capture uniquement l'arbre de processus de ce PID (ex. Spotify + sous-processus).
    IncludeTree(u32),
    /// Capture tout le son système SAUF l'arbre de processus de ce PID.
    ExcludeTree(u32),
}

/// Garde RAII d'une capture audio par processus (arrête proprement la capture au `drop`).
pub type LoopbackGuard = Box<dyn Any + Send>;

/// Notifications de changement d'appareils envoyées par le watcher OS.
#[derive(Clone, Debug)]
pub enum DeviceNotif {
    Changed,
}

/// Interface entre le moteur portable et le système d'exploitation.
pub trait Platform: Send + Sync {
    fn list_outputs(&self) -> Vec<DeviceInfo>;
    fn open_output(&self, id: &DeviceId) -> Option<cpal::Device>;
    fn open_virtual_cable_capture(&self) -> Result<CaptureSource>;
    fn watch_devices(&self, tx: Sender<DeviceNotif>) -> Box<dyn Any>;
    fn cable_status(&self) -> CableStatus {
        CableStatus::default()
    }
    fn list_audio_apps(&self) -> Vec<AudioAppInfo> {
        Vec::new()
    }
    /// Retourne l'icône en cache (`data:image/bmp;base64,...`) d'un exécutable (`exe_lower`).
    fn app_icon_data_url(&self, _exe: &str) -> Option<String> {
        None
    }
    /// Retourne les noms d'exécutables en minuscules actuellement en cours d'exécution (auto-preset).
    fn list_running_exes(&self) -> Vec<String> {
        Vec::new()
    }
    fn set_audio_app_volume(&self, _exe: &str, _volume: f32) -> Result<()> {
        Ok(())
    }
    /// Retourne les PIDs actifs ayant une session audio correspondant à `exe` (ex. `"spotify.exe"`).
    fn find_audio_pids_for_exe(&self, _exe: &str) -> Vec<u32> {
        Vec::new()
    }
    /// Retourne tous les `(pid, exe_lower)` ayant une session audio active (hors Aurix lui-même).
    fn list_audio_session_pids(&self) -> Vec<(u32, String)> {
        Vec::new()
    }
    /// Filtre `target_pids` pour éviter tout chevauchement d'arbres de processus (`IncludeTree`) :
    /// retire tout PID ayant un ancêtre déjà présent dans `target_pids` ainsi que tout PID
    /// qui est ancêtre d'un PID isolé dans `excluded_descendant_pids`.
    fn filter_disjoint_loopback_pids(
        &self,
        target_pids: &[u32],
        _excluded_descendant_pids: &[u32],
    ) -> Vec<u32> {
        target_pids.to_vec()
    }
    /// Retourne l'identifiant WASAPI du périphérique de rendu `CABLE Input` s'il est actif.
    fn virtual_cable_render_id(&self) -> Option<DeviceId> {
        None
    }
    /// Définit `id` comme périphérique de sortie par défaut du système (Console / Multimédia / Communications).
    fn set_default_output(&self, _id: &DeviceId) -> Result<()> {
        Ok(())
    }
    /// Retourne `(volume_0_a_1, muted)` du périphérique de sortie par défaut Windows
    /// lorsque celui-ci est un câble virtuel (permet au curseur de volume Windows et aux
    /// touches multimédia du clavier de piloter le volume en mode V2).
    fn default_output_master_volume(&self) -> Option<(f32, bool)> {
        None
    }
    /// Démarre une capture WASAPI par processus (`sample_rate` Hz, stéréo F32) poussant dans `prod`.
    fn start_process_loopback(
        &self,
        _mode: ProcessLoopbackMode,
        _sample_rate: u32,
        _prod: ringbuf::HeapProd<f32>,
    ) -> Result<LoopbackGuard> {
        Err(Error::Audio(
            "capture par processus non supportée sur cette plateforme".into(),
        ))
    }
}

/// Élève le thread audio courant en classe temps réel OS (Windows MMCSS `"Pro Audio"` +
/// `THREAD_PRIORITY_TIME_CRITICAL`) ET active les drapeaux matériels SSE **FTZ + DAZ**
/// (`MXCSR |= 0x8040`) sur x86/x86_64 pour éliminer les pièges microcode sur flottants
/// dénormalisés (100× plus rapide dans les filtres biquad silencieux -> zéro crépitement).
/// À appeler une seule fois par thread audio.
pub fn boost_current_audio_thread() {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    unsafe {
        // Bit 15 = FTZ (Flush-To-Zero), Bit 6 = DAZ (Denormals-Are-Zero).
        let mut mxcsr: u32 = 0;
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut mxcsr, options(nostack, preserves_flags));
        mxcsr |= 0x8040;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &mxcsr, options(nostack, preserves_flags));
    }
    #[cfg(windows)]
    windows::boost_current_audio_thread();
}

/// Instantané des compteurs de diagnostic audio (lu et remis à zéro toutes les 30 s hors audio).
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioTelemetrySnapshot {
    pub callbacks: u64,
    pub underrun_frames: u64,
    pub emergency_skips: u64,
    pub ringbuf_overflows: u64,
    pub wasapi_discontinuities: u64,
    pub slow_callbacks: u64,
    pub max_callback_us: u32,
    pub callback_gaps: u64,
    pub max_gap_ms: u32,
    pub clip_samples: u64,
    pub stream_errors: u64,
}

impl AudioTelemetrySnapshot {
    /// Retourne `true` si au moins une anomalie audio s'est produite sur la fenêtre.
    pub fn has_anomaly(&self) -> bool {
        self.underrun_frames > 0
            || self.emergency_skips > 0
            || self.ringbuf_overflows > 0
            || self.wasapi_discontinuities > 0
            || self.slow_callbacks > 0
            || self.callback_gaps > 0
            || self.clip_samples > 0
            || self.stream_errors > 0
    }
}

/// Compteurs atomiques sans verrou partagés entre les threads audio (WASAPI + cpal) et `aurix-engine`.
/// Coût temps réel : ~1 instruction atomique (`Relaxed`), zéro allocation, zéro mutex, zéro I/O.
pub struct AudioTelemetry {
    pub callbacks: AtomicU64,
    pub underrun_frames: AtomicU64,
    pub emergency_skips: AtomicU64,
    pub ringbuf_overflows: AtomicU64,
    pub wasapi_discontinuities: AtomicU64,
    pub slow_callbacks: AtomicU64,
    pub max_callback_us: AtomicU32,
    pub callback_gaps: AtomicU64,
    pub max_gap_ms: AtomicU32,
    pub clip_samples: AtomicU64,
    pub stream_errors: AtomicU64,
}

impl AudioTelemetry {
    const fn new() -> Self {
        Self {
            callbacks: AtomicU64::new(0),
            underrun_frames: AtomicU64::new(0),
            emergency_skips: AtomicU64::new(0),
            ringbuf_overflows: AtomicU64::new(0),
            wasapi_discontinuities: AtomicU64::new(0),
            slow_callbacks: AtomicU64::new(0),
            max_callback_us: AtomicU32::new(0),
            callback_gaps: AtomicU64::new(0),
            max_gap_ms: AtomicU32::new(0),
            clip_samples: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
        }
    }

    /// Met à jour un maximum atomique (`fetch_max`) en mode `Relaxed`.
    #[inline]
    pub fn record_callback_us(&self, us: u32) {
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        self.max_callback_us.fetch_max(us, Ordering::Relaxed);
        if us >= 5_000 {
            self.slow_callbacks.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Enregistre l'intervalle entre deux callbacks audio consécutifs (détecte les gels OS/DPC).
    #[inline]
    pub fn record_callback_gap_ms(&self, ms: u32) {
        self.max_gap_ms.fetch_max(ms, Ordering::Relaxed);
        if ms >= 30 {
            self.callback_gaps.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Lit et remet à zéro tous les compteurs pour la période écoulée.
    pub fn take_snapshot(&self) -> AudioTelemetrySnapshot {
        AudioTelemetrySnapshot {
            callbacks: self.callbacks.swap(0, Ordering::Relaxed),
            underrun_frames: self.underrun_frames.swap(0, Ordering::Relaxed),
            emergency_skips: self.emergency_skips.swap(0, Ordering::Relaxed),
            ringbuf_overflows: self.ringbuf_overflows.swap(0, Ordering::Relaxed),
            wasapi_discontinuities: self.wasapi_discontinuities.swap(0, Ordering::Relaxed),
            slow_callbacks: self.slow_callbacks.swap(0, Ordering::Relaxed),
            max_callback_us: self.max_callback_us.swap(0, Ordering::Relaxed),
            callback_gaps: self.callback_gaps.swap(0, Ordering::Relaxed),
            max_gap_ms: self.max_gap_ms.swap(0, Ordering::Relaxed),
            clip_samples: self.clip_samples.swap(0, Ordering::Relaxed),
            stream_errors: self.stream_errors.swap(0, Ordering::Relaxed),
        }
    }
}

static AUDIO_TELEMETRY: AudioTelemetry = AudioTelemetry::new();

/// Accès global sans verrou aux compteurs de diagnostic audio.
#[inline]
pub fn audio_telemetry() -> &'static AudioTelemetry {
    &AUDIO_TELEMETRY
}
