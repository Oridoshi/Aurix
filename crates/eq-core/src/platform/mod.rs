//! Abstraction spécifique à l'OS (Windows WASAPI / Linux PipeWire).
//! Aucun appel `windows::...` ne doit exister en dehors de `platform/windows.rs`.

use std::any::Any;

use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};

use crate::Result;

#[cfg(windows)]
mod windows;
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
}
