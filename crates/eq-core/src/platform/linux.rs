//! Implémentation Linux (PipeWire / ALSA) — prévue après la V1 Windows.

use std::any::Any;

use crossbeam_channel::Sender;

use super::{CaptureSource, DeviceId, DeviceInfo, DeviceNotif, Platform};
use crate::{Error, Result};

/// Implémentation Linux du trait [`Platform`] (à compléter ultérieurement).
#[derive(Debug, Default)]
pub struct LinuxPlatform;

impl LinuxPlatform {
    pub fn new() -> Self {
        Self
    }
}

impl Platform for LinuxPlatform {
    fn list_outputs(&self) -> Vec<DeviceInfo> {
        Vec::new()
    }

    fn open_output(&self, _id: &DeviceId) -> Option<cpal::Device> {
        None
    }

    fn open_virtual_cable_capture(&self) -> Result<CaptureSource> {
        Err(Error::VirtualCableUnavailable)
    }

    fn watch_devices(&self, _tx: Sender<DeviceNotif>) -> Box<dyn Any> {
        Box::new(())
    }
}
