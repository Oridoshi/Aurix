//! Implémentation Windows (WASAPI + cpal).
//! Squelette de l'étape 1 ; l'énumération WASAPI et les notifications seront
//! implémentées aux étapes 2 et 8.

use std::any::Any;

use crossbeam_channel::Sender;

use super::{CaptureSource, DeviceId, DeviceInfo, DeviceNotif, Platform};
use crate::{Error, Result};

/// Implémentation Windows du trait [`Platform`].
#[derive(Debug, Default)]
pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Self {
        Self
    }
}

impl Platform for WindowsPlatform {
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
