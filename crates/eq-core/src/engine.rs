//! Thread moteur (`engine`) : possède tous les flux audio (`cpal::Stream`, non `Send`),
//! reçoit les [`Command`] et publie les [`Event`].

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::platform::{DeviceId, DeviceInfo, Platform};
use crate::{Error, Result};

/// Commandes envoyées vers le thread engine.
#[derive(Debug)]
pub enum Command {
    /// Retourne la liste des sorties connues via le canal de réponse.
    ListOutputs(Sender<Vec<DeviceInfo>>),
    /// Active ou désactive le contournement global (bypass).
    SetBypass(bool),
    /// Retourne l'état actuel du bypass.
    GetBypass(Sender<bool>),
    /// Arrête proprement le thread engine.
    Shutdown,
}

/// Événements émis par le thread engine vers l'interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    DevicesChanged {
        devices: Vec<DeviceInfo>,
    },
    OutputSwitched {
        from: Option<DeviceId>,
        to: Option<DeviceId>,
        reason: String,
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

    pub fn list_outputs(&self) -> Result<Vec<DeviceInfo>> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.send(Command::ListOutputs(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn set_bypass(&self, enabled: bool) -> Result<()> {
        self.send(Command::SetBypass(enabled))
    }

    pub fn get_bypass(&self) -> Result<bool> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.send(Command::GetBypass(tx))?;
        rx.recv().map_err(|_| Error::EngineStopped)
    }

    pub fn shutdown(&self) -> Result<()> {
        self.send(Command::Shutdown)
    }
}

/// Moteur audio exécuté sur un thread dédié.
pub struct Engine {
    handle: EngineHandle,
    event_rx: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Démarre le thread moteur avec l'implémentation [`Platform`] fournie.
    pub fn start(platform: Arc<dyn Platform>) -> Self {
        let (cmd_tx, cmd_rx) = unbounded::<Command>();
        let (event_tx, event_rx) = unbounded::<Event>();

        let thread = thread::Builder::new()
            .name("aurix-engine".into())
            .spawn(move || {
                run_engine_loop(platform, cmd_rx, event_tx);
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

    /// Arrête proprement le thread engine et attend sa fin.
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

fn run_engine_loop(
    platform: Arc<dyn Platform>,
    cmd_rx: Receiver<Command>,
    _event_tx: Sender<Event>,
) {
    let mut bypassed = false;
    info!("Thread aurix-engine démarré");

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            Command::ListOutputs(reply) => {
                let _ = reply.send(platform.list_outputs());
            }
            Command::SetBypass(enabled) => {
                bypassed = enabled;
                info!(bypassed, "État bypass mis à jour");
            }
            Command::GetBypass(reply) => {
                let _ = reply.send(bypassed);
            }
            Command::Shutdown => {
                info!("Arrêt du thread aurix-engine");
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{CaptureSource, DeviceNotif};
    use std::any::Any;

    struct FakePlatform;

    impl Platform for FakePlatform {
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

    #[test]
    fn engine_starts_handles_bypass_and_stops() {
        let engine = Engine::start(Arc::new(FakePlatform));
        let handle = engine.handle();

        assert!(!handle.get_bypass().unwrap());
        handle.set_bypass(true).unwrap();
        assert!(handle.get_bypass().unwrap());
        assert!(handle.list_outputs().unwrap().is_empty());

        engine.stop();
    }
}
