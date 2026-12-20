//! Implémentation Windows (WASAPI + cpal).
//! Tout le code `windows::...` du projet reste confiné dans ce fichier.

use std::any::Any;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{ManuallyDrop, size_of};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use crossbeam_channel::{Sender, bounded, select};
use ringbuf::traits::Producer;
use tracing::{info, warn};
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    ActivateAudioInterfaceAsync, DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED,
    DEVICE_STATE_UNPLUGGED, EDataFlow, ERole, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume,
    MMDeviceEnumerator, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    IAgileObject, IAgileObject_Impl, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    AvSetMmThreadCharacteristicsW, CreateEventW, GetCurrentThread, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetThreadPriority,
    THREAD_PRIORITY_TIME_CRITICAL, WaitForSingleObject,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, PROPVARIANT, PWSTR, implement, w};

use super::{
    AudioAppInfo, CableStatus, CaptureSource, ChannelLayout, DeviceId, DeviceInfo, DeviceNotif,
    LoopbackGuard, Platform, ProcessLoopbackMode,
};
use crate::{Error, Result};

/// Clé Windows `PKEY_Device_FriendlyName` définie manuellement (Section 7.1).
#[allow(non_upper_case_globals)]
const PKEY_Device_FriendlyName: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

/// État brut d'un périphérique WASAPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WasapiDeviceState {
    Active,
    Unplugged,
    Disabled,
    Other(u32),
}

impl WasapiDeviceState {
    fn from_raw(raw: DEVICE_STATE) -> Self {
        if raw == DEVICE_STATE_ACTIVE {
            Self::Active
        } else if raw == DEVICE_STATE_UNPLUGGED {
            Self::Unplugged
        } else if raw == DEVICE_STATE_DISABLED {
            Self::Disabled
        } else {
            Self::Other(raw.0)
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Unplugged => "UNPLUGGED",
            Self::Disabled => "DISABLED",
            Self::Other(_) => "OTHER",
        }
    }
}

/// Descripteur WASAPI d'un endpoint de sortie (`eRender`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WasapiDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub state: WasapiDeviceState,
}

impl WasapiDevice {
    pub fn is_active(&self) -> bool {
        self.state == WasapiDeviceState::Active
    }
}

/// Indique si le nom d'un endpoint correspond au câble virtuel VB-Cable.
/// Ces endpoints doivent toujours être exclus de la liste des sorties (Section 4.1 & 7.1).
pub fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("vb-audio virtual cable")
        || lower.contains("cable input")
        || lower.contains("cable output")
        || lower.contains("cable in 16ch")
}

/// Copie un `PWSTR` alloué par COM dans une `String`, puis libère la mémoire via `CoTaskMemFree`.
///
/// # Safety
/// `ptr` doit être soit nul, soit un pointeur valide vers une chaîne UTF-16 terminée par nul
/// allouée par l'allocateur COM (`CoTaskMemAlloc`), non encore libérée.
unsafe fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: Le contrat de `take_pwstr` garantit que `ptr` pointe vers une chaîne UTF-16
    // valide terminée par nul et allouée par COM. On la copie avant de la libérer.
    let s = unsafe { ptr.to_string().unwrap_or_default() };
    // SAFETY: `ptr` provient d'un appel COM (ex. `IMMDevice::GetId`) qui délègue la libération
    // à l'appelant via `CoTaskMemFree`.
    unsafe { CoTaskMemFree(Some(ptr.0 as *const c_void)) };
    s
}

/// Énumère tous les endpoints de sortie WASAPI (`ACTIVE | UNPLUGGED | DISABLED`).
pub fn list_outputs_wasapi() -> Result<Vec<WasapiDevice>> {
    // SAFETY: `CoInitializeEx` est sûr à appeler sur le thread courant. S'il est déjà initialisé
    // dans un autre appartement (`RPC_E_CHANGED_MODE`), on continue simplement avec l'état COM
    // existant du thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    // SAFETY: `MMDeviceEnumerator` est une classe COM standard de Windows ; `CoCreateInstance`
    // retourne un pointeur COM géré automatiquement par `IMMDeviceEnumerator` (Drop -> Release).
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| Error::Audio(format!("CoCreateInstance(MMDeviceEnumerator) : {e}")))?;

    // ID de l'appareil de sortie par défaut (None s'il n'y a aucune sortie active).
    // SAFETY: `GetDefaultAudioEndpoint` et `GetId` respectent le contrat COM ; le `PWSTR`
    // retourné par `GetId` est libéré immédiatement par `take_pwstr`.
    let default_id = unsafe {
        enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .and_then(|dev| dev.GetId())
            .map(|pw| take_pwstr(pw))
            .ok()
    };

    let states = DEVICE_STATE(
        DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_DISABLED.0,
    );
    // SAFETY: `EnumAudioEndpoints` retourne une collection COM valide pour `eRender`.
    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, states) }
        .map_err(|e| Error::Audio(format!("EnumAudioEndpoints : {e}")))?;

    // SAFETY: `collection` est une interface COM valide.
    let count = unsafe { collection.GetCount() }
        .map_err(|e| Error::Audio(format!("IMMDeviceCollection::GetCount : {e}")))?;

    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: `i < count`, donc `collection.Item(i)` accède à un élément valide.
        let device = match unsafe { collection.Item(i) } {
            Ok(d) => d,
            Err(e) => {
                warn!(index = i, error = %e, "Impossible de lire un périphérique WASAPI");
                continue;
            }
        };

        // SAFETY: `GetId` retourne un `PWSTR` alloué par COM, immédiatement copié et libéré.
        let id = match unsafe { device.GetId() } {
            Ok(pw) => unsafe { take_pwstr(pw) },
            Err(e) => {
                warn!(index = i, error = %e, "IMMDevice::GetId a échoué");
                continue;
            }
        };

        // SAFETY: `GetState` est un appel COM standard sur un `IMMDevice` valide.
        let raw_state = match unsafe { device.GetState() } {
            Ok(s) => s,
            Err(e) => {
                warn!(id = %id, error = %e, "IMMDevice::GetState a échoué");
                continue;
            }
        };
        let state = WasapiDeviceState::from_raw(raw_state);

        // Lecture du nom lisible via `PKEY_Device_FriendlyName`.
        // Dans `windows 0.58`, `PROPVARIANT` implémente `Display` (formatage propre) et `Drop`
        // (qui appelle `PropVariantClear` automatiquement).
        // SAFETY: `OpenPropertyStore(STGM_READ)` et `GetValue` sont des appels COM en lecture seule.
        let name = unsafe {
            device
                .OpenPropertyStore(STGM_READ)
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
                .map(|prop| prop.to_string())
                .unwrap_or_default()
        };

        out.push(WasapiDevice {
            is_default: default_id.as_deref() == Some(id.as_str()),
            id,
            name,
            state,
        });
    }

    Ok(out)
}

/// Calcule le nom et le rang parmi les appareils **actifs** de même nom pour un ID WASAPI.
/// Permet de distinguer deux appareils physiques portant exactement le même nom (Section 7.1).
pub fn active_rank_for_id<'a>(
    list: &'a [WasapiDevice],
    target_id: &str,
) -> Option<(&'a str, usize)> {
    let target = list.iter().find(|d| d.id == target_id && d.is_active())?;
    let rank = list
        .iter()
        .filter(|d| d.is_active() && d.name == target.name)
        .position(|d| d.id == target_id)?;
    Some((target.name.as_str(), rank))
}

/// Retrouve le [`cpal::Device`] correspondant à un ID WASAPI (même nom + rang parmi les doublons).
pub fn find_cpal_device(list: &[WasapiDevice], target_id: &str) -> Option<cpal::Device> {
    let (target_name, rank) = active_rank_for_id(list, target_id)?;
    cpal::default_host()
        .output_devices()
        .ok()?
        .filter(|d| d.name().ok().as_deref() == Some(target_name))
        .nth(rank)
}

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
        let wasapi_list = match list_outputs_wasapi() {
            Ok(list) => list,
            Err(e) => {
                warn!(error = %e, "Échec de l'énumération WASAPI");
                return Vec::new();
            }
        };

        // Récupère les périphériques cpal actifs une seule fois pour éviter des requêtes répétées.
        let cpal_outputs: Vec<(String, u16)> = cpal::default_host()
            .output_devices()
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|dev| {
                let name = dev.name().ok()?;
                let channels = dev
                    .default_output_config()
                    .map(|cfg| cfg.channels())
                    .unwrap_or(0);
                Some((name, channels))
            })
            .collect();

        wasapi_list
            .iter()
            .filter(|d| !is_virtual_cable_name(&d.name))
            .map(|d| {
                let channels = if d.is_active() {
                    active_rank_for_id(&wasapi_list, &d.id)
                        .and_then(|(name, rank)| {
                            cpal_outputs
                                .iter()
                                .filter(|(cpal_name, _)| cpal_name == name)
                                .nth(rank)
                                .map(|(_, ch)| *ch)
                        })
                        .unwrap_or(0)
                } else {
                    0
                };

                DeviceInfo {
                    id: DeviceId(d.id.clone()),
                    name: d.name.clone(),
                    is_default: d.is_default,
                    is_connected: d.is_active(),
                    channels,
                    layout: ChannelLayout::from_channels(channels),
                }
            })
            .collect()
    }

    fn open_output(&self, id: &DeviceId) -> Option<cpal::Device> {
        let list = list_outputs_wasapi().ok()?;
        let target = list.iter().find(|d| d.id == id.0)?;
        // Règle absolue (Section 4.1) : ne jamais jouer sur le câble virtuel.
        if is_virtual_cable_name(&target.name) {
            warn!(id = %id.0, name = %target.name, "Refus d'ouvrir le câble virtuel en sortie");
            return None;
        }
        find_cpal_device(&list, &id.0)
    }

    fn open_virtual_cable_capture(&self) -> Result<CaptureSource> {
        let host = cpal::default_host();
        let input_devices = host
            .input_devices()
            .map_err(|e| Error::Audio(format!("cpal input_devices : {e}")))?;

        for dev in input_devices {
            let name = match dev.name() {
                Ok(n) => n,
                Err(_) => continue,
            };
            if name.to_ascii_lowercase().contains("cable output") {
                let cfg = dev
                    .default_input_config()
                    .map_err(|e| Error::Audio(format!("default_input_config : {e}")))?;
                let channels = cfg.channels();
                let sample_rate = cfg.sample_rate().0;
                return Ok(CaptureSource {
                    device: dev,
                    info: DeviceInfo {
                        id: DeviceId("vb-cable-output".into()),
                        name,
                        is_default: false,
                        is_connected: true,
                        channels,
                        layout: ChannelLayout::from_channels(channels),
                    },
                    sample_rate,
                    channels,
                });
            }
        }

        Err(Error::VirtualCableUnavailable)
    }

    fn cable_status(&self) -> CableStatus {
        let wasapi_render = list_outputs_wasapi().unwrap_or_default();
        let cable_render = wasapi_render
            .iter()
            .find(|d| d.name.to_ascii_lowercase().contains("cable input") && d.is_active());

        let cable_capture_name = cpal::default_host()
            .input_devices()
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|d| d.name().ok())
            .find(|name| name.to_ascii_lowercase().contains("cable output"));

        CableStatus {
            installed: cable_render.is_some() && cable_capture_name.is_some(),
            is_default_output: cable_render.is_some_and(|d| d.is_default),
            capture_device_name: cable_capture_name,
            render_device_name: cable_render.map(|d| d.name.clone()),
        }
    }

    fn watch_devices(&self, tx: Sender<DeviceNotif>) -> Box<dyn Any> {
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let thread = thread::Builder::new()
            .name("aurix-wasapi-watcher".into())
            .spawn(move || {
                run_wasapi_watcher(tx, stop_rx);
            })
            .ok();

        Box::new(WasapiWatcherGuard { stop_tx, thread })
    }

    fn list_audio_apps(&self) -> Vec<AudioAppInfo> {
        list_audio_apps_wasapi().unwrap_or_default()
    }

    fn app_icon_data_url(&self, exe: &str) -> Option<String> {
        let key = exe.to_ascii_lowercase();
        if let Ok(cache) = icon_cache().lock() {
            if let Some(cached) = cache.get(&key) {
                return cached.clone();
            }
        }
        // Si l'app est ouverte mais en pause (sans session audio active), cherche son PID en cours.
        let procs = snapshot_process_info();
        for (pid, (_, proc_exe)) in procs {
            if proc_exe == key {
                if let Some((exe_l, _, full_path)) = process_exe_from_pid(pid) {
                    if let Some(url) = extract_exe_icon_data_url(&full_path, &exe_l) {
                        return Some(url);
                    }
                }
            }
        }
        None
    }

    fn list_running_exes(&self) -> Vec<String> {
        let procs = snapshot_process_info();
        let mut exes: Vec<String> = procs
            .into_values()
            .map(|(_, exe)| exe)
            .filter(|e| !e.is_empty())
            .collect();
        exes.sort();
        exes.dedup();
        exes
    }

    fn set_audio_app_volume(&self, exe: &str, volume: f32) -> Result<()> {
        set_audio_app_volume_wasapi(exe, volume)
    }

    fn find_audio_pids_for_exe(&self, exe: &str) -> Vec<u32> {
        find_audio_pids_wasapi(exe)
    }

    fn list_audio_session_pids(&self) -> Vec<(u32, String)> {
        list_audio_session_pids_wasapi()
    }

    fn filter_disjoint_loopback_pids(
        &self,
        target_pids: &[u32],
        excluded_descendant_pids: &[u32],
    ) -> Vec<u32> {
        let procs = snapshot_process_info();
        filter_disjoint_pids_with_map(target_pids, excluded_descendant_pids, &procs)
    }

    fn virtual_cable_render_id(&self) -> Option<DeviceId> {
        list_outputs_wasapi()
            .ok()?
            .into_iter()
            .find(|d| d.name.to_ascii_lowercase().contains("cable input") && d.is_active())
            .map(|d| DeviceId(d.id))
    }

    fn set_default_output(&self, id: &DeviceId) -> Result<()> {
        set_default_output_wasapi(&id.0)
    }

    fn default_output_master_volume(&self) -> Option<(f32, bool)> {
        default_output_master_volume_wasapi()
    }

    fn start_process_loopback(
        &self,
        mode: ProcessLoopbackMode,
        sample_rate: u32,
        prod: ringbuf::HeapProd<f32>,
    ) -> Result<LoopbackGuard> {
        start_process_loopback_wasapi(mode, sample_rate, prod)
    }
}

/// Enregistre le thread audio courant auprès du Multimedia Class Scheduler Service (`"Pro Audio"`)
/// et élève sa priorité à `THREAD_PRIORITY_TIME_CRITICAL` pour le protéger des pics CPU.
pub(super) fn boost_current_audio_thread() {
    let mut task_index = 0u32;
    // SAFETY: Appel Win32 MMCSS standard ; en cas d'échec (service arrêté), on continue sans erreur.
    let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) };
    // SAFETY: `GetCurrentThread()` retourne un pseudo-handle valide du thread courant.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
}

/// CLSID `CPolicyConfigClient` (`{870AF99C-171D-4F9E-AF0D-E63DF40C2BC9}`).
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Interface COM `IPolicyConfig` (`{F8679F50-850A-41CF-9C72-430F290290C8}`), utilisée par
/// Windows 7/8/10/11 (et par FxSound / SteelSeries Sonar / EarTrumpet) pour définir le
/// périphérique audio par défaut.
#[repr(transparent)]
#[derive(Clone, PartialEq, Eq)]
struct IPolicyConfig(IUnknown);

#[repr(C)]
struct IPolicyConfigVtbl {
    base: windows_core::IUnknown_Vtbl,
    // Slots 3..=12 non utilisés (GetMixFormat .. SetPropertyValue).
    _unused: [*const c_void; 10],
    // Slot 13 : SetDefaultEndpoint(PCWSTR wszDeviceId, ERole role) -> HRESULT
    set_default_endpoint:
        unsafe extern "system" fn(this: *mut c_void, device_id: PCWSTR, role: ERole) -> HRESULT,
}

// SAFETY: IID et layout de vtable conformes à l'ABI COM de `IPolicyConfig` sur Windows 7–11.
unsafe impl Interface for IPolicyConfig {
    type Vtable = IPolicyConfigVtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

impl IPolicyConfig {
    unsafe fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> windows::core::Result<()> {
        // SAFETY: `self.vtable()` pointe vers la vtable COM valide de `IPolicyConfig`.
        let hr = unsafe { (self.vtable().set_default_endpoint)(self.as_raw(), device_id, role) };
        hr.ok()
    }
}

/// Définit `device_id` comme périphérique de sortie par défaut Windows (`eConsole`, `eMultimedia`,
/// `eCommunications`).
fn set_default_output_wasapi(device_id: &str) -> Result<()> {
    // SAFETY: Initialisation COM multithread sûre sur le thread appelant.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let policy: IPolicyConfig =
        unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }
            .map_err(|e| Error::Audio(format!("CoCreateInstance(IPolicyConfig) : {e}")))?;

    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    let ptr = PCWSTR(wide.as_ptr());

    for role in [eConsole, eMultimedia, eCommunications] {
        // SAFETY: `ptr` est une chaîne UTF-16 terminée par nul valide pendant tout l'appel.
        unsafe { policy.set_default_endpoint(ptr, role) }
            .map_err(|e| Error::Audio(format!("SetDefaultEndpoint({role:?}) : {e}")))?;
    }
    info!(device_id, "Périphérique de sortie par défaut Windows mis à jour");
    Ok(())
}

/// Lit `(volume_0_a_1, muted)` du périphérique de sortie par défaut Windows via
/// `IAudioEndpointVolume`, uniquement s'il s'agit du câble virtuel (`CABLE Input`) afin
/// d'éviter toute double atténuation si l'utilisateur a mis son casque en sortie par défaut.
fn default_output_master_volume_wasapi() -> Option<(f32, bool)> {
    // SAFETY: Initialisation COM multithread sûre sur le thread appelant.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    let name = unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|prop| prop.to_string())
            .unwrap_or_default()
    };
    if !is_virtual_cable_name(&name) {
        return Some((1.0, false));
    }
    let endpoint_vol: IAudioEndpointVolume =
        unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    let scalar = unsafe { endpoint_vol.GetMasterVolumeLevelScalar() }
        .ok()?
        .clamp(0.0, 1.0);
    let muted = unsafe { endpoint_vol.GetMute() }
        .map(|b| b.as_bool())
        .unwrap_or(false);
    Some((scalar, muted))
}

/// Capture la table `pid -> (parent_pid, exe_lower)` de tous les processus Windows via ToolHelp32.
fn snapshot_process_info() -> HashMap<u32, (u32, String)> {
    let mut procs = HashMap::new();
    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` ne nécessite pas de droits élevés.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return procs;
    };

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            if entry.th32ProcessID != 0 {
                let nul_pos = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_lower = String::from_utf16_lossy(&entry.szExeFile[..nul_pos])
                    .to_ascii_lowercase();
                procs.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe_lower));
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    let _ = unsafe { CloseHandle(snap) };
    procs
}

/// Retourne `true` si `candidate_ancestor` est un ancêtre strict de `pid` **du même exécutable**
/// (ex. `discord.exe` parent → `discord.exe` enfant).
/// Un lanceur tiers (`steam.exe`, `epicgameslauncher.exe`, `explorer.exe`...) ayant un nom
/// d'exécutable différent n'est PAS considéré comme capturant le jeu enfant car Windows WASAPI
/// `IncludeTree` ne capture pas les processus enfants détachés (`CREATE_BREAKAWAY_FROM_JOB` /
/// 32→64 bits / bootstrappers Unreal).
fn is_same_exe_strict_ancestor(
    candidate_ancestor: u32,
    pid: u32,
    procs: &HashMap<u32, (u32, String)>,
) -> bool {
    let Some((_, anc_exe)) = procs.get(&candidate_ancestor) else {
        return false;
    };
    let Some((_, pid_exe)) = procs.get(&pid) else {
        return false;
    };
    if anc_exe.is_empty() || anc_exe != pid_exe {
        return false;
    }

    let mut cur = pid;
    for _ in 0..32 {
        let Some(&(p, _)) = procs.get(&cur) else {
            return false;
        };
        if p == 0 || p == cur {
            return false;
        }
        if p == candidate_ancestor {
            return true;
        }
        cur = p;
    }
    false
}

/// Filtre `target_pids` pour qu'aucun `IncludeTree(pid)` d'une même application multi-processus
/// ne se chevauche ni ne capture un descendant appartenant à une autre tranche
/// (`excluded_descendant_pids`), tout en préservant les jeux lancés par un launcher (Steam, Epic…).
fn filter_disjoint_pids_with_map(
    target_pids: &[u32],
    excluded_descendant_pids: &[u32],
    procs: &HashMap<u32, (u32, String)>,
) -> Vec<u32> {
    // 1. Retire tout PID déjà isolé ou ancêtre du MÊME exécutable d'un processus isolé sur une autre tranche.
    let mut safe: Vec<u32> = Vec::with_capacity(target_pids.len());
    for &pid in target_pids {
        if safe.contains(&pid) {
            continue;
        }
        let captures_other_strip = excluded_descendant_pids
            .iter()
            .any(|&desc| desc == pid || is_same_exe_strict_ancestor(pid, desc, procs));
        if !captures_other_strip {
            safe.push(pid);
        }
    }

    // 2. Retire tout PID enfant dont un ancêtre du MÊME exécutable est déjà dans `safe`
    //    (ex. Discord/Spotify/Chrome parent + enfants). Les jeux lancés par Steam/Epic
    //    ont un exécutable différent et sont donc toujours capturés individuellement.
    safe.iter()
        .copied()
        .filter(|&pid| {
            !safe
                .iter()
                .any(|&other| other != pid && is_same_exe_strict_ancestor(other, pid, procs))
        })
        .collect()
}

/// Retourne tous les `(pid, exe_lower)` ayant une session audio active (hors Aurix et `audiodg`).
fn list_audio_session_pids_wasapi() -> Vec<(u32, String)> {
    let self_pid = std::process::id();
    let mut by_pid: HashMap<u32, String> = HashMap::new();
    let mut fallback_procs: Option<HashMap<u32, (u32, String)>> = None;

    // SAFETY: Initialisation COM multithread sûre sur le thread appelant.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return Vec::new();
    };
    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) })
    else {
        return Vec::new();
    };
    let dev_count = unsafe { collection.GetCount() }.unwrap_or(0);

    for d_idx in 0..dev_count {
        let Ok(device) = (unsafe { collection.Item(d_idx) }) else {
            continue;
        };
        let Ok(mgr) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
        else {
            continue;
        };
        let Ok(sessions) = (unsafe { mgr.GetSessionEnumerator() }) else {
            continue;
        };
        let count = unsafe { sessions.GetCount() }.unwrap_or(0);
        for s_idx in 0..count {
            let Ok(ctrl) = (unsafe { sessions.GetSession(s_idx) }) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if unsafe { ctrl2.IsSystemSoundsSession() } == S_OK {
                continue;
            }
            let Ok(pid) = (unsafe { ctrl2.GetProcessId() }) else {
                continue;
            };
            if pid == 0 || pid == self_pid {
                continue;
            }
            if let Some((exe, _, full_path)) = process_exe_from_pid(pid) {
                let _ = extract_exe_icon_data_url(&full_path, &exe);
                by_pid.entry(pid).or_insert(exe);
            } else {
                // Repli ToolHelp32 pour les jeux/apps exécutés en administrateur (où OpenProcess échoue).
                let procs = fallback_procs.get_or_insert_with(snapshot_process_info);
                if let Some((_, exe)) = procs.get(&pid) {
                    if !exe.is_empty() && exe != "aurix-app.exe" && exe != "audiodg.exe" {
                        by_pid.entry(pid).or_insert_with(|| exe.clone());
                    }
                }
            }
        }
    }

    let mut result: Vec<(u32, String)> = by_pid.into_iter().collect();
    result.sort_by_key(|(pid, _)| *pid);
    result
}

/// Retourne tous les PIDs ayant une session audio active correspondant à `target_exe`.
fn find_audio_pids_wasapi(target_exe: &str) -> Vec<u32> {
    let target = target_exe.to_ascii_lowercase();
    list_audio_session_pids_wasapi()
        .into_iter()
        .filter_map(|(pid, exe)| (exe == target).then_some(pid))
        .collect()
}

/// Garde RAII d'un thread de capture WASAPI par processus.
struct ProcessLoopbackHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for ProcessLoopbackHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.thread.take() {
            let _ = join.join();
        }
    }
}

/// Callback COM asynchrone pour `ActivateAudioInterfaceAsync`.
#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct LoopbackCompletionHandler {
    tx: Sender<windows::core::Result<IAudioClient>>,
}

impl IAgileObject_Impl for LoopbackCompletionHandler_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for LoopbackCompletionHandler_Impl {
    fn ActivateCompleted(
        &self,
        activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let result = match activateoperation {
            Some(op) => {
                let mut hr = HRESULT(0);
                let mut iface: Option<IUnknown> = None;
                // SAFETY: `GetActivateResult` remplit `hr` et `iface` selon le contrat WASAPI.
                let call_res = unsafe { op.GetActivateResult(&mut hr, &mut iface) };
                match call_res {
                    Ok(()) => hr.ok().and_then(|()| match iface {
                        Some(unk) => unk.cast::<IAudioClient>(),
                        None => Err(windows::core::Error::from(HRESULT(0x80004005u32 as i32))),
                    }),
                    Err(e) => Err(e),
                }
            }
            None => Err(windows::core::Error::from(HRESULT(0x80004003u32 as i32))),
        };
        let _ = self.tx.try_send(result);
        Ok(())
    }
}

/// Démarre une capture WASAPI Process Loopback (`sample_rate` Hz, stéréo F32) dans un thread dédié.
fn start_process_loopback_wasapi(
    mode: ProcessLoopbackMode,
    sample_rate: u32,
    mut prod: ringbuf::HeapProd<f32>,
) -> Result<LoopbackGuard> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    let (ready_tx, ready_rx) = bounded::<Result<()>>(1);

    let thread = thread::Builder::new()
        .name(format!("aurix-proc-loopback-{mode:?}"))
        .spawn(move || {
            run_process_loopback_thread(mode, sample_rate, &mut prod, stop_clone, ready_tx);
        })
        .map_err(|e| Error::Audio(format!("spawn loopback thread : {e}")))?;

    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(Box::new(ProcessLoopbackHandle {
            stop,
            thread: Some(thread),
        })),
        Ok(Err(e)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
            Err(Error::Audio(
                "délai dépassé lors de l'activation du loopback par processus".into(),
            ))
        }
    }
}

fn run_process_loopback_thread(
    mode: ProcessLoopbackMode,
    sample_rate: u32,
    prod: &mut ringbuf::HeapProd<f32>,
    stop: Arc<AtomicBool>,
    ready_tx: Sender<Result<()>>,
) {
    // Enregistre ce thread en classe temps réel MMCSS "Pro Audio" + TIME_CRITICAL pour rester
    // insensible aux pics CPU (IDE, Copilot, compilation, passage sur batterie).
    boost_current_audio_thread();

    // SAFETY: Initialisation COM multithread sur ce thread dédié.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    let (target_pid, loopback_mode) = match mode {
        ProcessLoopbackMode::IncludeTree(pid) => {
            (pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
        }
        ProcessLoopbackMode::ExcludeTree(pid) => {
            (pid, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)
        }
    };

    let mut activation_params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: target_pid,
                ProcessLoopbackMode: loopback_mode,
            },
        },
    };

    // Construction ABI-exacte du `PROPVARIANT` VT_BLOB contenant `AUDIOCLIENT_ACTIVATION_PARAMS`.
    // SAFETY: `ManuallyDrop` empêche `PROPVARIANT::drop` d'appeler `PropVariantClear`
    // sur notre pointeur pile `activation_params` (qui reste valide pendant toute l'activation).
    #[repr(C)]
    struct RawPropVariantBlob {
        vt: u16,
        w_reserved1: u16,
        w_reserved2: u16,
        w_reserved3: u16,
        blob: BLOB,
    }
    const _: () = assert!(size_of::<RawPropVariantBlob>() <= size_of::<PROPVARIANT>());

    let mut prop_variant = ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: `PROPVARIANT` commence par `{ vt, wReserved1..3, union { blob: BLOB, ... } }`
    // selon l'ABI Win32. On écrit directement dans les premiers octets de `prop_variant`.
    unsafe {
        let dst = (&mut *prop_variant as *mut PROPVARIANT).cast::<RawPropVariantBlob>();
        dst.write(RawPropVariantBlob {
            vt: VT_BLOB.0,
            w_reserved1: 0,
            w_reserved2: 0,
            w_reserved3: 0,
            blob: BLOB {
                cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                pBlobData: (&mut activation_params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast::<u8>(),
            },
        });
    }

    let (act_tx, act_rx) = bounded::<windows::core::Result<IAudioClient>>(1);
    let handler: IActivateAudioInterfaceCompletionHandler =
        LoopbackCompletionHandler { tx: act_tx }.into();

    // SAFETY: `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`, `prop_variant` et `handler` sont valides
    // jusqu'à réception du résultat sur `act_rx`.
    let async_op = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*prop_variant),
            &handler,
        )
    };

    let _op = match async_op {
        Ok(op) => op,
        Err(e) => {
            let _ = ready_tx.send(Err(Error::Audio(format!(
                "ActivateAudioInterfaceAsync : {e}"
            ))));
            return;
        }
    };

    let audio_client = match act_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(Ok(client)) => client,
        Ok(Err(e)) => {
            let _ = ready_tx.send(Err(Error::Audio(format!(
                "Activation loopback refusée : {e}"
            ))));
            return;
        }
        Err(_) => {
            let _ = ready_tx.send(Err(Error::Audio("Timeout activation loopback".into())));
            return;
        }
    };

    // Format Process Loopback aligné sur la fréquence native de la sortie (ex. 44.1 / 48 / 96 kHz),
    // stéréo, IEEE float 32 bits (wFormatTag = 3).
    const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
    let sr = sample_rate.clamp(8_000, 192_000);
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT_TAG,
        nChannels: 2,
        nSamplesPerSec: sr,
        nAvgBytesPerSec: sr * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };

    // Mode événementiel WASAPI (`EVENTCALLBACK`) : Windows réveille ce thread exactement
    // à chaque paquet audio prêt (précision sub-milliseconde, zéro jitter du timer 15.6 ms).
    let mut event_handle = unsafe { CreateEventW(None, false, false, None) }.ok();
    let stream_flags = if event_handle.is_some() {
        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
    } else {
        AUDCLNT_STREAMFLAGS_LOOPBACK
    };

    // Tampon WASAPI de 100 ms (1_000_000 unités de 100 ns) pour absorber les pics CPU Windows.
    // SAFETY: `audio_client` est une interface COM valide et `format` est un `WAVEFORMATEX` complet.
    if let Err(e) = unsafe {
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            stream_flags,
            1_000_000,
            0,
            &format,
            None,
        )
    } {
        if let Some(h) = event_handle {
            let _ = unsafe { CloseHandle(h) };
        }
        let _ = ready_tx.send(Err(Error::Audio(format!("IAudioClient::Initialize : {e}"))));
        return;
    }

    if let Some(h) = event_handle {
        if let Err(e) = unsafe { audio_client.SetEventHandle(h) } {
            warn!(error = %e, "SetEventHandle échoué sur loopback, repli polling");
            let _ = unsafe { CloseHandle(h) };
            event_handle = None;
        }
    }

    let capture_client: IAudioCaptureClient = match unsafe { audio_client.GetService() } {
        Ok(c) => c,
        Err(e) => {
            if let Some(h) = event_handle {
                let _ = unsafe { CloseHandle(h) };
            }
            let _ = ready_tx.send(Err(Error::Audio(format!(
                "IAudioClient::GetService(IAudioCaptureClient) : {e}"
            ))));
            return;
        }
    };

    if let Err(e) = unsafe { audio_client.Start() } {
        if let Some(h) = event_handle {
            let _ = unsafe { CloseHandle(h) };
        }
        let _ = ready_tx.send(Err(Error::Audio(format!("IAudioClient::Start : {e}"))));
        return;
    }

    // Pré-remplit un coussin anti-gigue de ~62 ms (ex. 3000 frames stéréo à 48 kHz)
    // pour absorber sereinement les pics CPU/disque au lancement d'un jeu.
    let silence = [0.0_f32; 512];
    let mut cushion_rem = ((sr as usize) / 16) * 2;
    while cushion_rem > 0 {
        let n = cushion_rem.min(silence.len());
        let _ = prod.push_slice(&silence[..n]);
        cushion_rem -= n;
    }

    info!(?mode, sample_rate = sr, "Capture WASAPI par processus démarrée (stéréo F32, Pro Audio)");
    let _ = ready_tx.send(Ok(()));

    while !stop.load(Ordering::Relaxed) {
        if let Some(h) = event_handle {
            // Attend le signal exact du moteur audio Windows (timeout 15 ms pour vérifier `stop`).
            let _ = unsafe { WaitForSingleObject(h, 15) };
        }
        let mut drained = false;
        loop {
            let next_frames = unsafe { capture_client.GetNextPacketSize() }.unwrap_or(0);
            if next_frames == 0 {
                break;
            }
            drained = true;

            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut num_frames: u32 = 0;
            let mut flags: u32 = 0;

            // SAFETY: `GetBuffer` retourne un pointeur valide vers `num_frames * 2` floats
            // jusqu'à l'appel correspondant à `ReleaseBuffer(num_frames)`.
            let hr = unsafe {
                capture_client.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
            };
            if hr.is_err() {
                break;
            }

            let sample_count = (num_frames as usize) * 2;
            if (flags & (AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32)) != 0 {
                super::audio_telemetry()
                    .wasapi_discontinuities
                    .fetch_add(1, Ordering::Relaxed);
            }
            if (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null() {
                let mut rem = sample_count;
                while rem > 0 {
                    let n = rem.min(silence.len());
                    let pushed = prod.push_slice(&silence[..n]);
                    if pushed < n {
                        super::audio_telemetry()
                            .ringbuf_overflows
                            .fetch_add(1, Ordering::Relaxed);
                    }
                    rem -= n;
                }
            } else {
                // SAFETY: `format` est IEEE float 32 bits stéréo ; `data_ptr` pointe vers `sample_count` f32.
                let samples = unsafe {
                    std::slice::from_raw_parts(data_ptr as *const f32, sample_count)
                };
                let pushed = prod.push_slice(samples);
                if pushed < sample_count {
                    super::audio_telemetry()
                        .ringbuf_overflows
                        .fetch_add(1, Ordering::Relaxed);
                }
            }

            let _ = unsafe { capture_client.ReleaseBuffer(num_frames) };
        }

        if !drained && event_handle.is_none() {
            thread::sleep(Duration::from_millis(2));
        }
    }

    let _ = unsafe { audio_client.Stop() };
    if let Some(h) = event_handle {
        let _ = unsafe { CloseHandle(h) };
    }
}

/// Cache en mémoire des icônes d'applications (`exe_lower -> data:image/bmp;base64,...`),
/// ~2 Ko par app (~40 Ko pour 20 apps) pour ne jamais ré-extraire une icône déjà connue.
fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Encode un slice d'octets en Base64 standard (zéro dépendance externe).
fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Extrait l'icône Windows 24×24 de `full_path` en `data:image/bmp;base64,...` et la met en cache.
fn extract_exe_icon_data_url(full_path: &str, exe_lower: &str) -> Option<String> {
    if let Ok(cache) = icon_cache().lock() {
        if let Some(cached) = cache.get(exe_lower) {
            return cached.clone();
        }
    }

    let extracted = extract_exe_icon_uncached(full_path);
    if let Ok(mut cache) = icon_cache().lock() {
        // Plafonne le cache à 128 apps (~250 Ko max) pour garantir une empreinte RAM minuscule.
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(exe_lower.to_string(), extracted.clone());
    }
    extracted
}

/// Repli pour les applications Microsoft Store / MSIX (`WindowsApps`, ex. Spotify) dont le `.exe`
/// n'embarque pas de ressource icône Win32 : lit le PNG officiel dans `Assets/`.
fn extract_store_app_png_icon(full_path: &str) -> Option<String> {
    let exe_dir = Path::new(full_path).parent()?;
    let candidates_dirs = [
        exe_dir.join("Assets"),
        exe_dir.parent().map(|p| p.join("Assets")).unwrap_or_default(),
    ];

    let mut best_path: Option<std::path::PathBuf> = None;
    let mut best_score: i32 = -1;

    for dir in &candidates_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("png") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            // Évite les versions monochrome/contraste élevé si possible.
            if lower.contains("contrast") || lower.contains("unplated") && lower.contains("light") {
                continue;
            }
            let mut score = 0;
            if lower.contains("square44x44") || lower.contains("applist") {
                score += 40;
            } else if lower.contains("logo") || lower.contains("icon") {
                score += 20;
            } else {
                continue;
            }
            if lower.contains("targetsize-48") || lower.contains("targetsize-32") {
                score += 30;
            } else if lower.contains("targetsize-64") || lower.contains("scale-100") {
                score += 20;
            } else if lower.contains("targetsize-24") {
                score += 15;
            }
            if lower.contains("unplated") {
                score += 10;
            }
            if score > best_score {
                best_score = score;
                best_path = Some(path);
            }
        }
    }

    let path = best_path?;
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 65_536 {
        return None;
    }
    Some(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

fn extract_exe_icon_uncached(full_path: &str) -> Option<String> {
    // Pour les apps Microsoft Store / MSIX (ex. Spotify dans `WindowsApps`), le PNG officiel
    // dans `Assets/` est plus net et ne dépend pas des ressources Win32 souvent absentes.
    if full_path.to_ascii_lowercase().contains("\\windowsapps\\") {
        if let Some(png) = extract_store_app_png_icon(full_path) {
            return Some(png);
        }
    }

    let wide: Vec<u16> = full_path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut small = HICON::default();
    let mut large = HICON::default();

    // SAFETY: `wide` est une chaîne UTF-16 terminée par nul ; les handles retournés sont détruits ci-dessous.
    let count = unsafe {
        ExtractIconExW(
            PCWSTR(wide.as_ptr()),
            0,
            Some(&mut large),
            Some(&mut small),
            1,
        )
    };
    if count == 0 {
        return extract_store_app_png_icon(full_path);
    }

    // Privilégie l'icône `large` (32×32 ou 48×48 selon le DPI Windows) pour une netteté optimale.
    let hicon = if !large.is_invalid() {
        if !small.is_invalid() {
            let _ = unsafe { DestroyIcon(small) };
        }
        large
    } else if !small.is_invalid() {
        small
    } else {
        return extract_store_app_png_icon(full_path);
    };

    let mut info = ICONINFO::default();
    let ok = unsafe { GetIconInfo(hicon, &mut info) };
    let _ = unsafe { DestroyIcon(hicon) };
    if ok.is_err() {
        return extract_store_app_png_icon(full_path);
    }

    let result = (|| -> Option<String> {
        if info.hbmColor.is_invalid() {
            return None;
        }

        // Lit la dimension NATIVE réelle du HBITMAP (ex. 32×32, 40×40, 48×48 selon DPI)
        // afin que `GetDIBits` ne recadre jamais l'icône !
        let mut bm = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                info.hbmColor,
                size_of::<BITMAP>() as i32,
                Some((&mut bm as *mut BITMAP).cast::<c_void>()),
            )
        };
        let width = if got > 0 && bm.bmWidth > 0 {
            bm.bmWidth.clamp(1, 256)
        } else {
            32
        };
        let height = if got > 0 && bm.bmHeight != 0 {
            bm.bmHeight.abs().clamp(1, 256)
        } else {
            32
        };

        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: height, // bottom-up (natif BMP)
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let pixel_bytes = (width as usize) * (height as usize) * 4;
        let mut pixels = vec![0u8; pixel_bytes];
        let lines = unsafe {
            GetDIBits(
                hdc,
                info.hbmColor,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast::<c_void>()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };

        // Si l'icône n'a pas de canal alpha (icônes Win32 classiques), reconstruit l'alpha via `hbmMask`.
        if lines > 0 && pixels.chunks_exact(4).all(|px| px[3] == 0) {
            if !info.hbmMask.is_invalid() {
                let mut mask = vec![0u8; pixel_bytes];
                let mask_lines = unsafe {
                    GetDIBits(
                        hdc,
                        info.hbmMask,
                        0,
                        height as u32,
                        Some(mask.as_mut_ptr().cast::<c_void>()),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    )
                };
                if mask_lines > 0 {
                    for (px, m) in pixels.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                        px[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                }
            }
            if pixels.chunks_exact(4).all(|px| px[3] == 0) {
                for px in pixels.chunks_exact_mut(4) {
                    px[3] = if px[0] | px[1] | px[2] != 0 { 255 } else { 0 };
                }
            }
        }

        let _ = unsafe { DeleteDC(hdc) };
        if lines == 0 {
            return None;
        }

        // Construit un BMP 32 bits BGRA aux dimensions natives exactes (zéro recadrage).
        let file_size = (54 + pixel_bytes) as u32;
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&width.to_le_bytes());
        bmp.extend_from_slice(&height.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&pixels);

        Some(format!("data:image/bmp;base64,{}", base64_encode(&bmp)))
    })();

    if !info.hbmColor.is_invalid() {
        let _ = unsafe { DeleteObject(info.hbmColor) };
    }
    if !info.hbmMask.is_invalid() {
        let _ = unsafe { DeleteObject(info.hbmMask) };
    }
    result.or_else(|| extract_store_app_png_icon(full_path))
}

/// Résout un PID Windows en `(exe_lower, display_name, full_path)` via `QueryFullProcessImageNameW`.
fn process_exe_from_pid(pid: u32) -> Option<(String, String, String)> {
    if pid == 0 {
        return None;
    }
    // SAFETY: `OpenProcess` avec `PROCESS_QUERY_LIMITED_INFORMATION` est sûr en lecture seule,
    // et le handle est toujours fermé via `CloseHandle` avant de retourner.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;

    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` a une taille valide de `len` éléments UTF-16.
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    };
    // SAFETY: `handle` est un handle valide obtenu par `OpenProcess`.
    let _ = unsafe { CloseHandle(handle) };

    ok.ok()?;
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let file_name = Path::new(&full).file_name()?.to_string_lossy().to_string();
    let exe_lower = file_name.to_ascii_lowercase();
    if exe_lower == "aurix-app.exe" || exe_lower == "audiodg.exe" {
        return None;
    }
    let stem = Path::new(&file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.clone());
    let mut chars = stem.chars();
    let display = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => stem,
    };
    Some((exe_lower, display, full))
}

/// Énumère les sessions audio actives Windows via `IAudioSessionManager2` (Section 19.2).
fn list_audio_apps_wasapi() -> Result<Vec<AudioAppInfo>> {
    // SAFETY: Initialisation COM multithread sûre sur le thread appelant.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    // SAFETY: Création standard de `MMDeviceEnumerator`.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| Error::Audio(format!("CoCreateInstance : {e}")))?;

    // SAFETY: Énumération des endpoints actifs de rendu.
    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|e| Error::Audio(format!("EnumAudioEndpoints : {e}")))?;
    let dev_count = unsafe { collection.GetCount() }.unwrap_or(0);

    let mut by_exe: HashMap<String, AudioAppInfo> = HashMap::new();

    for d_idx in 0..dev_count {
        let Ok(device) = (unsafe { collection.Item(d_idx) }) else {
            continue;
        };
        // SAFETY: `Activate::<IAudioSessionManager2>` est l'API WASAPI documentée pour les sessions.
        let Ok(mgr) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
        else {
            continue;
        };
        let Ok(sessions) = (unsafe { mgr.GetSessionEnumerator() }) else {
            continue;
        };
        let count = unsafe { sessions.GetCount() }.unwrap_or(0);

        for s_idx in 0..count {
            let Ok(ctrl) = (unsafe { sessions.GetSession(s_idx) }) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            // Ignore la session « Sons système ».
            if unsafe { ctrl2.IsSystemSoundsSession() } == S_OK {
                continue;
            }
            let Ok(pid) = (unsafe { ctrl2.GetProcessId() }) else {
                continue;
            };
            let Some((exe, name, full_path)) = process_exe_from_pid(pid) else {
                continue;
            };

            let (volume, muted) = match ctrl.cast::<ISimpleAudioVolume>() {
                Ok(vol) => {
                    let v = unsafe { vol.GetMasterVolume() }.unwrap_or(1.0);
                    let m = unsafe { vol.GetMute() }.map(|b| b.as_bool()).unwrap_or(false);
                    (v, m)
                }
                Err(_) => (1.0, false),
            };

            let icon_data_url = extract_exe_icon_data_url(&full_path, &exe);
            by_exe.entry(exe.clone()).or_insert(AudioAppInfo {
                name,
                exe,
                volume,
                muted,
                icon_data_url,
            });
        }
    }

    let mut list: Vec<AudioAppInfo> = by_exe.into_values().collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(list)
}

/// Règle le volume Windows (`ISimpleAudioVolume`) de toutes les sessions audio d'un exécutable.
fn set_audio_app_volume_wasapi(target_exe: &str, volume: f32) -> Result<()> {
    let target = target_exe.to_ascii_lowercase();
    let clamped = volume.clamp(0.0, 1.0);

    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| Error::Audio(format!("CoCreateInstance : {e}")))?;

    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|e| Error::Audio(format!("EnumAudioEndpoints : {e}")))?;
    let dev_count = unsafe { collection.GetCount() }.unwrap_or(0);

    for d_idx in 0..dev_count {
        let Ok(device) = (unsafe { collection.Item(d_idx) }) else {
            continue;
        };
        let Ok(mgr) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
        else {
            continue;
        };
        let Ok(sessions) = (unsafe { mgr.GetSessionEnumerator() }) else {
            continue;
        };
        let count = unsafe { sessions.GetCount() }.unwrap_or(0);

        for s_idx in 0..count {
            let Ok(ctrl) = (unsafe { sessions.GetSession(s_idx) }) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = (unsafe { ctrl2.GetProcessId() }) else {
                continue;
            };
            if let Some((exe, _, _)) = process_exe_from_pid(pid) {
                if exe == target {
                    if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                        // SAFETY: `SetMasterVolume` avec `EventContext = null` est l'appel COM standard.
                        let _ = unsafe { vol.SetMasterVolume(clamped, std::ptr::null()) };
                    }
                }
            }
        }
    }

    Ok(())
}

/// Garde RAII : arrête proprement le watcher et désenregistre `IMMNotificationClient` au drop.
struct WasapiWatcherGuard {
    stop_tx: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for WasapiWatcherGuard {
    fn drop(&mut self) {
        let _ = self.stop_tx.try_send(());
        if let Some(join) = self.thread.take() {
            let _ = join.join();
        }
    }
}

/// Client COM `IMMNotificationClient` (Section 7.2 & 17).
/// Règle stricte : les callbacks COM ne font qu'envoyer un signal non bloquant sur un canal.
#[implement(IMMNotificationClient)]
struct WasapiNotifClient {
    raw_tx: Sender<()>,
}

impl IMMNotificationClient_Impl for WasapiNotifClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let _ = self.raw_tx.try_send(());
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.raw_tx.try_send(());
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.raw_tx.try_send(());
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        _role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        let _ = self.raw_tx.try_send(());
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        let _ = self.raw_tx.try_send(());
        Ok(())
    }
}

/// Boucle du thread watcher : notifications COM + debounce 400 ms + filet de sécurité 20 s.
fn run_wasapi_watcher(out_tx: Sender<DeviceNotif>, stop_rx: crossbeam_channel::Receiver<()>) {
    const DEBOUNCE: Duration = Duration::from_millis(400);
    const SAFETY_POLL: Duration = Duration::from_secs(20);

    // SAFETY: Initialisation COM sur ce thread dédié au watcher.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    // SAFETY: Création standard de l'énumérateur COM `MMDeviceEnumerator`.
    let enumerator: Option<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();

    let (raw_tx, raw_rx) = bounded::<()>(32);
    let client: Option<IMMNotificationClient> = enumerator.as_ref().and_then(|e| {
        let c: IMMNotificationClient = WasapiNotifClient {
            raw_tx: raw_tx.clone(),
        }
        .into();
        // SAFETY: `c` implémente `IMMNotificationClient` et sera désenregistré avant de quitter
        // cette fonction (et avant la destruction de `enumerator`).
        match unsafe { e.RegisterEndpointNotificationCallback(&c) } {
            Ok(()) => Some(c),
            Err(err) => {
                warn!(error = %err, "RegisterEndpointNotificationCallback a échoué, repli polling");
                None
            }
        }
    });

    let mut pending_deadline: Option<Instant> = None;

    loop {
        let timeout = match pending_deadline {
            Some(deadline) => deadline.saturating_duration_since(Instant::now()),
            None => SAFETY_POLL,
        };

        select! {
            recv(stop_rx) -> _ => break,
            recv(raw_rx) -> msg => {
                if msg.is_err() {
                    break;
                }
                // Debounce 400 ms : absorbe les rafales Bluetooth/USB.
                pending_deadline = Some(Instant::now() + DEBOUNCE);
            }
            default(timeout) => {
                pending_deadline = None;
                if out_tx.send(DeviceNotif::Changed).is_err() {
                    break;
                }
            }
        }
    }

    if let (Some(e), Some(c)) = (enumerator, client) {
        // SAFETY: `c` a été enregistré sur `e` dans cette même fonction.
        let _ = unsafe { e.UnregisterEndpointNotificationCallback(&c) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_devices() -> Vec<WasapiDevice> {
        vec![
            WasapiDevice {
                id: "dev-1".into(),
                name: "USB Audio Device".into(),
                is_default: true,
                state: WasapiDeviceState::Active,
            },
            WasapiDevice {
                id: "dev-unplugged".into(),
                name: "USB Audio Device".into(),
                is_default: false,
                state: WasapiDeviceState::Unplugged,
            },
            WasapiDevice {
                id: "dev-2".into(),
                name: "USB Audio Device".into(),
                is_default: false,
                state: WasapiDeviceState::Active,
            },
            WasapiDevice {
                id: "dev-cable".into(),
                name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                is_default: false,
                state: WasapiDeviceState::Active,
            },
        ]
    }

    #[test]
    fn duplicate_active_devices_get_distinct_ranks() {
        let list = sample_devices();
        assert_eq!(active_rank_for_id(&list, "dev-1"), Some(("USB Audio Device", 0)));
        // L'appareil débranché de même nom est ignoré dans le comptage cpal.
        assert_eq!(active_rank_for_id(&list, "dev-unplugged"), None);
        assert_eq!(active_rank_for_id(&list, "dev-2"), Some(("USB Audio Device", 1)));
    }

    #[test]
    fn virtual_cable_names_are_detected() {
        assert!(is_virtual_cable_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_name("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_name("CABLE In 16ch (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_name("cable input"));
        assert!(!is_virtual_cable_name("Casque USB SteelSeries"));
        assert!(!is_virtual_cable_name("Haut-parleurs (Realtek(R) Audio)"));
    }

    #[test]
    fn disjoint_loopback_pids_deduplicates_parent_child_trees() {
        // Discord parent 100 -> enfants 101, 102 (même exe) ;
        // Steam 200 -> bootstrapper 201 -> jeu Unreal 202 (exécutables différents).
        let mut procs = HashMap::new();
        procs.insert(100, (1, "discord.exe".into()));
        procs.insert(101, (100, "discord.exe".into()));
        procs.insert(102, (100, "discord.exe".into()));
        procs.insert(200, (1, "steam.exe".into()));
        procs.insert(201, (200, "game.exe".into()));
        procs.insert(202, (201, "game-win64-shipping.exe".into()));
        procs.insert(300, (1, "spotify.exe".into()));

        // Sur la même tranche, Discord 100 + 101 + 102 (même exe) ne doit garder que la racine 100.
        let discord = filter_disjoint_pids_with_map(&[100, 101, 102], &[], &procs);
        assert_eq!(discord, vec![100]);

        // Un jeu lancé par Steam a un exe différent : il ne doit JAMAIS être avalé par steam.exe.
        let steam_and_game = filter_disjoint_pids_with_map(&[200, 202, 300], &[], &procs);
        assert_eq!(steam_and_game, vec![200, 202, 300]);

        // Si Discord enfant 101 est isolé sur une autre tranche, Discord parent 100 est exclu de Principal.
        let main = filter_disjoint_pids_with_map(&[100, 200, 300], &[101], &procs);
        assert_eq!(main, vec![200, 300]);
    }
}
