import { invoke } from "@tauri-apps/api/core";

export type ChannelLayout =
  | "mono"
  | "stereo"
  | "surround51"
  | "surround71"
  | { other: number };

export interface DeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  is_connected: boolean;
  channels: number;
  layout: ChannelLayout;
}

export interface OutputStatus {
  info: DeviceInfo;
  is_primary: boolean;
  is_active: boolean;
  saved_profile_id: string | null;
  applied_profile_id: string;
  is_preview: boolean;
  volume: number;
  muted: boolean;
  delay_ms: number;
}

export type BackendBandKind =
  | "peaking"
  | "low_shelf"
  | "high_shelf"
  | "low_pass"
  | "high_pass"
  | "notch";

export interface BackendBand {
  kind: BackendBandKind;
  freq_hz: number;
  gain_db: number;
  q: number;
  enabled: boolean;
}

export interface FxEffects {
  clarity: number;
  ambience: number;
  dynamic_boost: number;
  bass_boost: number;
}

export interface BackendProfile {
  id: string;
  name: string;
  preamp_db: number;
  mode: "graphic" | "parametric";
  bands: BackendBand[];
  effects?: FxEffects;
  swap_lr?: boolean;
  balance?: number;
  limiter_enabled?: boolean;
  night_mode?: boolean;
}

export interface BandPatch {
  freq_hz?: number;
  gain_db?: number;
  q?: number;
  kind?: BackendBandKind;
  enabled?: boolean;
}

export interface ActiveOutputPayload {
  device_id: string;
  profile_id: string;
  volume: number;
  muted: boolean;
  delay_ms: number;
}

export interface MixerChannelPayload {
  id: string;
  device_id: string;
  label: string;
  is_primary: boolean;
  profile_id: string;
  volume: number;
  muted: boolean;
  delay_ms: number;
  app_exes: string[];
  ducking_enabled?: boolean;
  ducking_amount?: number;
}

export interface CableStatus {
  installed: boolean;
  is_default_output: boolean;
  capture_device_name: string | null;
  render_device_name: string | null;
}

export interface AudioAppInfo {
  name: string;
  exe: string;
  volume: number;
  muted: boolean;
  icon_data_url?: string | null;
}

export interface CapturedAppEntry {
  exe: string;
  name: string;
  strip_id: string;
  strip_label: string;
  icon_data_url?: string | null;
}

export interface AudioHealth {
  mode: "v2_process" | "v1_cable" | "idle" | string;
  active_output_name: string | null;
  sample_rate_hz: number;
  channels: number;
  buffer_cushion_ms: number;
  cable_default: boolean;
  captured_apps: CapturedAppEntry[];
}

export interface PinnedAppSetting {
  exe: string;
  name: string;
  device_id: string;
  icon_data_url?: string | null;
}

export interface AppPresetRule {
  exe: string;
  label: string;
  profile_id: string;
  enabled: boolean;
}

export interface BackendSettings {
  language: "auto" | "fr" | "en";
  theme: "auto" | "dark" | "light";
  theme_preset?: string;
  custom_bg?: string;
  custom_surface?: string;
  global_accent: string;
  device_accents: Record<string, string>;
  ui_scale_percent: number;
  compact_mode?: boolean;
  spectrum_style?: string;
  reduced_motion: boolean;
  autostart: boolean;
  start_minimized: boolean;
  close_action: "tray" | "quit";
  notifications_enabled: boolean;
  sample_rate_hz: number;
  buffer_size_frames: number;
  limiter_enabled: boolean;
  auto_headroom: boolean;
  max_band_gain_db: number;
  disconnect_behavior: "fallback_next" | "pause";
  source_device_id: string | null;
  shortcuts: Record<string, string | null>;
  hide_offline_devices: boolean;
  show_priority_panel: boolean;
  eq_mode: "graphic" | "parametric";
  advanced_eq_mode: boolean;
  pinned_apps: PinnedAppSetting[];
  auto_preset_enabled?: boolean;
  app_preset_rules?: AppPresetRule[];
}

export const listOutputs = () => invoke<OutputStatus[]>("list_outputs");
export const listProfiles = () => invoke<BackendProfile[]>("list_profiles");
export const saveProfile = (profile: BackendProfile) => invoke<void>("save_profile", { profile });
export const deleteProfile = (id: string) => invoke<void>("delete_profile", { id });
export const duplicateProfile = (id: string) => invoke<BackendProfile>("duplicate_profile", { id });
export const reorderProfiles = (order: string[]) => invoke<void>("reorder_profiles", { order });
export const importPresetsDialog = () => invoke<BackendProfile[] | null>("import_presets_dialog");
export const exportPresetsDialog = (ids: string[], defaultName: string) =>
  invoke<string | null>("export_presets_dialog", { ids, defaultName });

export const saveAssignment = (device: string, profile: string) =>
  invoke<void>("save_assignment", { device, profile });
export const clearAssignment = (device: string) => invoke<void>("clear_assignment", { device });
export const previewProfile = (device: string, profile: string) =>
  invoke<void>("preview_profile", { device, profile });
export const cancelPreview = (device: string) => invoke<void>("cancel_preview", { device });

export const setPriorityList = (list: string[]) => invoke<void>("set_priority_list", { list });
export const forgetDevice = (device: string) => invoke<void>("forget_device", { device });
export const setActiveOutputs = (outputs: ActiveOutputPayload[]) =>
  invoke<void>("set_active_outputs", { outputs });
export const setMixerChannels = (channels: MixerChannelPayload[]) =>
  invoke<void>("set_mixer_channels", { channels });
export const getMixerChannels = () =>
  invoke<MixerChannelPayload[]>("get_mixer_channels");
export const setStripBand = (stripId: string, bandIndex: number, patch: BandPatch) =>
  invoke<void>("set_strip_band", { stripId, bandIndex, patch });
export const setStripPreamp = (stripId: string, preampDb: number) =>
  invoke<void>("set_strip_preamp", { stripId, preampDb });
export const setStripProfile = (stripId: string, profile: BackendProfile) =>
  invoke<void>("set_strip_profile", { stripId, profile });

export const setBand = (device: string, bandIndex: number, patch: BandPatch) =>
  invoke<void>("set_band", { device, bandIndex, patch });
export const setPreamp = (device: string, preampDb: number) =>
  invoke<void>("set_preamp", { device, preampDb });
export const setEqMode = (profile: string, mode: "graphic" | "parametric") =>
  invoke<void>("set_eq_mode", { profile, mode });

export const getBypass = () => invoke<boolean>("get_bypass");
export const setBypass = (enabled: boolean) => invoke<void>("set_bypass", { enabled });
export const getAudioHealth = () => invoke<AudioHealth>("get_audio_health");
export const playLrTest = (stripId: string) => invoke<void>("play_lr_test", { stripId });
export const openMainWindow = () => invoke<void>("open_main_window");
export const prepareForUpdate = () => invoke<void>("prepare_for_update");
export const exportFullBackupDialog = () => invoke<string | null>("export_full_backup_dialog");
export const importFullBackupDialog = () => invoke<number | null>("import_full_backup_dialog");

export const getSettings = () => invoke<BackendSettings>("get_settings");
export const setSettings = (settings: BackendSettings) => invoke<void>("set_settings", { settings });

export const cableStatus = () => invoke<CableStatus>("cable_status");
export const listAudioApps = () => invoke<AudioAppInfo[]>("list_audio_apps");
export const setAudioAppVolume = (exe: string, volume: number) =>
  invoke<void>("set_audio_app_volume", { exe, volume });
export const startCableInstall = () => invoke<void>("start_cable_install");
export const autoInstallCable = () => invoke<void>("auto_install_cable");
export const openConfigDir = () => invoke<void>("open_config_dir");
export const exportLogs = () => invoke<string>("export_logs");
