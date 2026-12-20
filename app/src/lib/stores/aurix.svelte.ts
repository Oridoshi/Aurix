import { listen } from "@tauri-apps/api/event";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  autoInstallCable,
  cableStatus,
  cancelPreview,
  deleteProfile,
  exportFullBackupDialog,
  exportLogs,
  exportPresetsDialog,
  forgetDevice as apiForgetDevice,
  getAudioHealth,
  getBypass,
  getMixerChannels,
  getSettings,
  importFullBackupDialog,
  importPresetsDialog,
  listAudioApps,
  listOutputs,
  listProfiles,
  openConfigDir,
  playLrTest,
  prepareForUpdate,
  previewProfile,
  reorderProfiles,
  saveAssignment,
  saveProfile,
  setAudioAppVolume,
  setBypass,
  setMixerChannels,
  setPriorityList,
  setSettings,
  setStripBand,
  setStripPreamp,
  setStripProfile,
  startCableInstall,
  type AppPresetRule,
  type AudioAppInfo,
  type AudioHealth,
  type BackendBandKind,
  type BackendProfile,
  type BackendSettings,
  type CableStatus,
  type ChannelLayout,
  type FxEffects,
  type MixerChannelPayload,
  type OutputStatus,
} from "../api";
import {
  onCableStatusChanged,
  onDevicesChanged,
  onEngineError,
  onLevels,
  onSpectrum,
} from "../events";
import type { Locale } from "../i18n";

export type DeviceType = "headset" | "speaker" | "bluetooth" | "hdmi";
export type TabId = "home" | "outputs" | "equalizer" | "settings";
export type MainTabId = "home" | "outputs" | "equalizer";
export type ThemeMode = "dark" | "light";
export type SpectrumStyle = "bars" | "wave" | "fill" | "off";

export interface ThemeDef {
  id: string;
  name: string;
  group: "dark" | "light" | "pastel";
  isLight: boolean;
  previewBg: string;
  previewSurface: string;
  previewAccent: string;
}

export const THEME_CATALOG: ThemeDef[] = [
  // 6 Sombres
  { id: "dark", name: "Obsidian", group: "dark", isLight: false, previewBg: "#0b0c10", previewSurface: "#14161c", previewAccent: "#ff5e1a" },
  { id: "oled", name: "OLED Pur", group: "dark", isLight: false, previewBg: "#000000", previewSurface: "#0b0c10", previewAccent: "#00d4ff" },
  { id: "midnight", name: "Midnight", group: "dark", isLight: false, previewBg: "#080d1a", previewSurface: "#111a2e", previewAccent: "#3b82f6" },
  { id: "nord", name: "Nord", group: "dark", isLight: false, previewBg: "#1d222c", previewSurface: "#28303e", previewAccent: "#88c0d0" },
  { id: "rose-pine", name: "Rosé Nocturne", group: "dark", isLight: false, previewBg: "#191724", previewSurface: "#242136", previewAccent: "#eb6f92" },
  { id: "crimson", name: "Crimson", group: "dark", isLight: false, previewBg: "#11090b", previewSurface: "#1e1014", previewAccent: "#ef4444" },
  // 6 Clairs & Pastels
  { id: "light", name: "Clair", group: "light", isLight: true, previewBg: "#f1f3f8", previewSurface: "#ffffff", previewAccent: "#ff5e1a" },
  { id: "monochrome", name: "Noir & Blanc", group: "light", isLight: true, previewBg: "#f4f4f5", previewSurface: "#ffffff", previewAccent: "#18181b" },
  { id: "pastel-latte", name: "Latte Pastel", group: "pastel", isLight: true, previewBg: "#f3ece2", previewSurface: "#fcf8f2", previewAccent: "#c08457" },
  { id: "pastel-sakura", name: "Sakura Pastel", group: "pastel", isLight: true, previewBg: "#fcf1f5", previewSurface: "#fffafd", previewAccent: "#ec4899" },
  { id: "pastel-mint", name: "Menthe Pastel", group: "pastel", isLight: true, previewBg: "#edf7f2", previewSurface: "#fafffd", previewAccent: "#10b981" },
  { id: "pastel-sky", name: "Ciel Pastel", group: "pastel", isLight: true, previewBg: "#eef3fc", previewSurface: "#fafcff", previewAccent: "#6366f1" },
];

function hexLuminance(hex: string): number {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return 0.1;
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function applyAppearanceToDocument(opts: {
  themePreset: string;
  globalAccent: string;
  customBg: string;
  customSurface: string;
  uiScalePercent: number;
  compactMode: boolean;
}) {
  const root = document.documentElement;
  root.setAttribute("data-theme", opts.themePreset);
  root.setAttribute("data-compact", opts.compactMode ? "true" : "false");
  root.style.setProperty("--accent-global", opts.globalAccent || "#FF5E1A");

  const customVars = [
    "--bg-app",
    "--bg-sidebar",
    "--bg-surface",
    "--bg-surface-2",
    "--bg-elevated",
    "--border-subtle",
    "--border-strong",
    "--text-primary",
    "--text-secondary",
    "--text-muted",
    "--grid-line",
    "--grid-zero",
    "--shadow-card",
  ];

  if (opts.themePreset === "custom") {
    const isLight = hexLuminance(opts.customBg) > 0.48;
    const mixTarget = isLight ? "#000000" : "#ffffff";
    root.style.setProperty("--bg-app", opts.customBg);
    root.style.setProperty("--bg-sidebar", `color-mix(in srgb, ${opts.customBg} 85%, ${opts.customSurface})`);
    root.style.setProperty("--bg-surface", opts.customSurface);
    root.style.setProperty("--bg-surface-2", `color-mix(in srgb, ${opts.customSurface} 90%, ${mixTarget})`);
    root.style.setProperty("--bg-elevated", `color-mix(in srgb, ${opts.customSurface} 82%, ${mixTarget})`);
    root.style.setProperty("--border-subtle", `color-mix(in srgb, ${opts.customSurface} 82%, ${mixTarget})`);
    root.style.setProperty("--border-strong", `color-mix(in srgb, ${opts.customSurface} 68%, ${mixTarget})`);
    root.style.setProperty("--text-primary", isLight ? "#141824" : "#eef0f6");
    root.style.setProperty("--text-secondary", isLight ? "#525c72" : "#9299ad");
    root.style.setProperty("--text-muted", isLight ? "#848ea6" : "#61687c");
    root.style.setProperty("--grid-line", isLight ? "rgba(17,20,29,0.07)" : "rgba(255,255,255,0.06)");
    root.style.setProperty("--grid-zero", isLight ? "rgba(17,20,29,0.22)" : "rgba(255,255,255,0.16)");
    root.style.setProperty("--shadow-card", isLight ? "0 6px 20px rgba(17,20,29,0.08)" : "0 8px 24px rgba(0,0,0,0.38)");
  } else {
    for (const v of customVars) {
      root.style.removeProperty(v);
    }
  }

  const scale = Math.max(85, Math.min(130, opts.uiScalePercent || 100));
  const factor = scale / 100;
  root.style.setProperty("--ui-scale", String(factor));
  root.style.zoom = `${scale}%`;
}
export type EqMode = "graphic" | "parametric";
export type BandKind = "Peaking" | "LowShelf" | "HighShelf" | "LowPass" | "HighPass" | "Notch";

export interface EqBand {
  kind: BandKind;
  freq: number;
  gain: number;
  q: number;
  enabled: boolean;
}

export interface EqState {
  preamp: number;
  bands: EqBand[];
  effects: FxEffects;
  swapLr?: boolean;
  balance?: number;
  limiterEnabled?: boolean;
  nightMode?: boolean;
}

export function defaultEffects(): FxEffects {
  return { clarity: 0, ambience: 0, dynamic_boost: 0, bass_boost: 0 };
}

export interface UiDevice {
  id: string;
  name: string;
  type: DeviceType;
  channels: string;
  connected: boolean;
  delayMs: number;
  accent: string;
  savedProfile: string;
  isNew: boolean;
}

export interface MixerStrip {
  id: string;
  deviceId: string;
  label: string;
  isPrimary: boolean;
  muted: boolean;
  volume: number;
  accent: string;
  savedProfile: string;
  appliedProfile: string;
  dirty?: boolean;
  duckingEnabled?: boolean;
  duckingAmount?: number;
  eq: EqState;
}

export interface RoutedApp {
  id: string;
  exe: string;
  name: string;
  color: string;
  icon: string;
  iconUrl?: string | null;
  volume: number;
  stripId: string;
}

export interface ToastItem {
  id: number;
  message: string;
  actionLabel?: string;
  actionCallback?: () => void;
}

export const ACCENT_PALETTE = [
  { name: "Orange", hex: "#FF5E1A" },
  { name: "Cyan", hex: "#00D4FF" },
  { name: "Violet", hex: "#9B5CFF" },
  { name: "Vert", hex: "#00E676" },
  { name: "Rose", hex: "#FF2E93" },
  { name: "Jaune", hex: "#FFB300" },
  { name: "Bleu", hex: "#3B82F6" },
  { name: "Rouge", hex: "#EF4444" },
] as const;

export const FREQS_10 = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const FREQ_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"] as const;
export const BAND_KINDS: BandKind[] = [
  "Peaking",
  "LowShelf",
  "HighShelf",
  "LowPass",
  "HighPass",
  "Notch",
];

function makeBands(gains: number[]): EqBand[] {
  return FREQS_10.map((f, i) => ({
    kind: i === 0 ? "LowShelf" : i === 9 ? "HighShelf" : "Peaking",
    freq: f,
    gain: gains[i],
    q: 1.4,
    enabled: true,
  }));
}

export const PRESETS: Record<string, EqState> = {
  Plat: { preamp: 0, bands: makeBands([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), effects: defaultEffects() },
  "Basses renforcées": {
    preamp: -2,
    bands: makeBands([7.5, 6.0, 4.0, 1.5, 0, 0, 0.5, 1.0, 1.5, 1.0]),
    effects: defaultEffects(),
  },
  Voix: { preamp: 0, bands: makeBands([-3, -2, -1, 1.5, 3.5, 4.5, 4.0, 2.0, 0, -1]), effects: defaultEffects() },
  "Gaming (Pas)": {
    preamp: 1,
    bands: makeBands([-3.5, -2.5, -1.0, 0, 1.5, 3.0, 5.5, 6.0, 3.5, 1.0]),
    effects: defaultEffects(),
  },
  Musique: { preamp: -1, bands: makeBands([4.0, 3.0, 1.5, 0, -0.5, 0.5, 2.0, 3.0, 3.5, 2.5]), effects: defaultEffects() },
  Film: { preamp: -1.5, bands: makeBands([6.0, 4.5, 2.0, 0.5, 2.0, 3.0, 2.5, 1.5, 2.5, 3.0]), effects: defaultEffects() },
};

export const PRESET_NAMES = Object.keys(PRESETS);

export function clonePreset(name: string): EqState {
  const p = PRESETS[name] ?? PRESETS.Plat;
  return {
    preamp: p.preamp,
    bands: p.bands.map((b) => ({ ...b })),
    effects: { ...(p.effects ?? defaultEffects()) },
    swapLr: Boolean(p.swapLr),
    balance: p.balance ?? 0,
    limiterEnabled: p.limiterEnabled ?? true,
    nightMode: Boolean(p.nightMode),
  };
}

export function computeEqResponseDb(eq: EqState, freq: number, bypassed: boolean): number {
  if (bypassed) return 0;
  let total = eq.preamp || 0;
  const logF = Math.log2(freq);
  for (const b of eq.bands) {
    if (!b.enabled) continue;
    const logFc = Math.log2(Math.max(20, b.freq));
    const diff = logF - logFc;
    if (b.kind === "LowShelf") {
      if (Math.abs(b.gain) < 0.01) continue;
      const slope = 1 / (1 + Math.exp(diff * 2.4));
      total += b.gain * slope;
    } else if (b.kind === "HighShelf") {
      if (Math.abs(b.gain) < 0.01) continue;
      const slope = 1 / (1 + Math.exp(-diff * 2.4));
      total += b.gain * slope;
    } else if (b.kind === "LowPass") {
      if (diff > 0) total -= diff * 12;
    } else if (b.kind === "HighPass") {
      if (diff < 0) total += diff * 12;
    } else if (b.kind === "Notch") {
      const width = 0.25 / Math.max(0.3, b.q);
      total -= 18 * Math.exp(-(diff * diff) / (2 * width * width));
    } else {
      if (Math.abs(b.gain) < 0.01) continue;
      const bw = 0.65 / Math.max(0.3, b.q);
      total += b.gain * Math.exp(-(diff * diff) / (2 * bw * bw));
    }
  }
  // Effets Clarté (HighShelf ~3.8 kHz) et Bass Boost (LowShelf ~80 Hz) reflétés sur la courbe.
  const fx = eq.effects;
  if (fx) {
    if (fx.clarity > 0.01) {
      const diff = logF - Math.log2(3800);
      total += Math.min(15, fx.clarity * 0.9) * (1 / (1 + Math.exp(-diff * 2.2)));
    }
    if (fx.bass_boost > 0.01) {
      const diff = logF - Math.log2(80);
      total += Math.min(15, fx.bass_boost * 1.1) * (1 / (1 + Math.exp(diff * 2.2)));
    }
  }
  return Math.max(-18, Math.min(18, total));
}

class AurixStore {
  activeTab = $state<TabId>("outputs");
  lastMainTab = $state<MainTabId>("outputs");
  theme = $state<ThemeMode>("dark");
  locale = $state<Locale>("fr");
  bypass = $state(false);
  engineConnected = $state(false);
  eqMode = $state<EqMode>("graphic");
  selectedStripId = $state("strip-main");
  showPriorityPanel = $state(true);
  hideOffline = $state(false);
  prioSearch = $state("");
  showAddOutputModal = $state(false);
  addAppModalStripId = $state<string | null>(null);
  detectedApps = $state<AudioAppInfo[]>([]);
  showWizardModal = $state(false);
  pendingPresetSwitch = $state<{ stripId: string; targetPreset: string } | null>(null);
  toasts = $state<ToastItem[]>([]);
  eqVersion = $state(0);

  // État câble virtuel et spectre FFT temps réel (étapes 11 & 14)
  cable = $state<CableStatus>({
    installed: true,
    is_default_output: true,
    capture_device_name: "CABLE Output (VB-Audio Virtual Cable)",
    render_device_name: "CABLE Input (VB-Audio Virtual Cable)",
  });
  liveSpectrum = $state<number[] | null>(null);
  liveLevels = $state<Record<string, number>>({});
  backendProfiles = $state<BackendProfile[]>([]);
  private rawSettings: BackendSettings | null = null;
  private lastBandSendMs = 0;

  // Paramètres locaux (synchronisés avec settings.json)
  autostart = $state(true);
  closeToTray = $state(true);
  limiterEnabled = $state(true);
  autoHeadroom = $state(true);
  sampleRate = $state("48000");
  bufferSize = $state("256");
  advancedEqMode = $state(false);

  private nextStripSeq = 3;
  private nextToastId = 1;
  private lastForgotten: { device: UiDevice; index: number } | null = null;

  devices = $state<UiDevice[]>([
    {
      id: "usb-headset",
      name: "Casque USB SteelSeries",
      type: "headset",
      channels: "Stéréo",
      connected: true,
      delayMs: 0,
      accent: "#FF5E1A",
      savedProfile: "Gaming (Pas)",
      isNew: false,
    },
    {
      id: "hdmi-speakers",
      name: "Enceintes Bureau HDMI",
      type: "speaker",
      channels: "5.1",
      connected: true,
      delayMs: 0,
      accent: "#00D4FF",
      savedProfile: "Film",
      isNew: false,
    },
    {
      id: "bt-xm5",
      name: "Casque Bluetooth XM5",
      type: "bluetooth",
      channels: "Stéréo",
      connected: true,
      delayMs: 140,
      accent: "#9B5CFF",
      savedProfile: "Basses renforcées",
      isNew: false,
    },
    {
      id: "dp-monitor",
      name: "Écran ASUS DisplayPort",
      type: "hdmi",
      channels: "Stéréo",
      connected: true,
      delayMs: 0,
      accent: "#00E676",
      savedProfile: "Plat",
      isNew: true,
    },
    {
      id: "tv-salon",
      name: "TV Salon LG OLED",
      type: "hdmi",
      channels: "7.1",
      connected: false,
      delayMs: 0,
      accent: "#FF2E93",
      savedProfile: "Film",
      isNew: false,
    },
    {
      id: "dualsense",
      name: "Manette DualSense",
      type: "headset",
      channels: "Stéréo",
      connected: false,
      delayMs: 0,
      accent: "#3B82F6",
      savedProfile: "Plat",
      isNew: false,
    },
    {
      id: "airpods",
      name: "AirPods Pro (BT)",
      type: "bluetooth",
      channels: "Stéréo",
      connected: false,
      delayMs: 160,
      accent: "#FFB300",
      savedProfile: "Plat",
      isNew: false,
    },
    {
      id: "dock-usb",
      name: "Station d'accueil USB-C",
      type: "speaker",
      channels: "Stéréo",
      connected: false,
      delayMs: 0,
      accent: "#EF4444",
      savedProfile: "Plat",
      isNew: false,
    },
  ]);

  strips = $state<MixerStrip[]>([
    {
      id: "strip-main",
      deviceId: "usb-headset",
      label: "",
      isPrimary: true,
      muted: false,
      volume: 76,
      accent: "#FF5E1A",
      savedProfile: "Gaming (Pas)",
      appliedProfile: "Gaming (Pas)",
      eq: clonePreset("Gaming (Pas)"),
    },
    {
      id: "strip-speakers",
      deviceId: "hdmi-speakers",
      label: "",
      isPrimary: false,
      muted: false,
      volume: 52,
      accent: "#00D4FF",
      savedProfile: "Film",
      appliedProfile: "Musique",
      eq: clonePreset("Musique"),
    },
  ]);

  apps = $state<RoutedApp[]>([
    { id: "app-game", exe: "borderlands2.exe", name: "Borderlands 2", color: "#FF5E1A", icon: "🎮", volume: 85, stripId: "strip-main" },
    { id: "app-discord", exe: "discord.exe", name: "Discord", color: "#5865F2", icon: "💬", volume: 90, stripId: "strip-main" },
    { id: "app-spotify", exe: "spotify.exe", name: "Spotify", color: "#1DB954", icon: "🎵", volume: 72, stripId: "strip-speakers" },
    { id: "app-firefox", exe: "firefox.exe", name: "Firefox", color: "#FF9400", icon: "🦊", volume: 64, stripId: "strip-speakers" },
  ]);

  private guessDeviceType(name: string): DeviceType {
    const lower = name.toLowerCase();
    if (lower.includes("bluetooth") || lower.includes("bt") || lower.includes("airpods") || lower.includes("xm")) {
      return "bluetooth";
    }
    if (lower.includes("casque") || lower.includes("headset") || lower.includes("headphone") || lower.includes("ear")) {
      return "headset";
    }
    if (lower.includes("hdmi") || lower.includes("nvidia") || lower.includes("displayport") || lower.includes("tv") || lower.includes("monitor") || lower.includes("ecran") || lower.includes("écran")) {
      return "hdmi";
    }
    return "speaker";
  }

  private formatLayout(layout: ChannelLayout, channels: number): string {
    if (layout === "mono") return "Mono";
    if (layout === "stereo") return "Stéréo";
    if (layout === "surround51") return "5.1";
    if (layout === "surround71") return "7.1";
    return channels > 0 ? `${channels} ch` : "—";
  }

  private profileIdForName(name: string): string {
    const found = this.backendProfiles.find((p) => p.name === name);
    return found ? found.id : "builtin-flat";
  }

  private profileNameForId(id: string | null): string {
    if (!id) return "Plat";
    const found = this.backendProfiles.find((p) => p.id === id);
    return found ? found.name : "Plat";
  }

  private toBackendKind(kind: BandKind): BackendBandKind {
    switch (kind) {
      case "LowShelf": return "low_shelf";
      case "HighShelf": return "high_shelf";
      case "LowPass": return "low_pass";
      case "HighPass": return "high_pass";
      case "Notch": return "notch";
      default: return "peaking";
    }
  }

  private fromBackendKind(kind: BackendBandKind): BandKind {
    switch (kind) {
      case "low_shelf": return "LowShelf";
      case "high_shelf": return "HighShelf";
      case "low_pass": return "LowPass";
      case "high_pass": return "HighPass";
      case "notch": return "Notch";
      default: return "Peaking";
    }
  }

  private cloneProfileEqByName(name: string): EqState {
    const bp = this.backendProfiles.find((p) => p.name === name);
    if (bp) {
      return {
        preamp: bp.preamp_db,
        bands: bp.bands.map((b) => ({
          kind: this.fromBackendKind(b.kind),
          freq: b.freq_hz,
          gain: b.gain_db,
          q: b.q,
          enabled: b.enabled,
        })),
        effects: {
          clarity: bp.effects?.clarity ?? 0,
          ambience: bp.effects?.ambience ?? 0,
          dynamic_boost: bp.effects?.dynamic_boost ?? 0,
          bass_boost: bp.effects?.bass_boost ?? 0,
        },
        swapLr: Boolean(bp.swap_lr),
        balance: bp.balance ?? 0,
        limiterEnabled: bp.limiter_enabled ?? true,
        nightMode: Boolean(bp.night_mode),
      };
    }
    return clonePreset(name);
  }

  private applyBackendOutputs(outputs: OutputStatus[]) {
    if (outputs.length === 0) return;

    const prevMap = new Map(this.devices.map((d) => [d.id, d]));
    this.devices = outputs.map((o, idx) => {
      const prev = prevMap.get(o.info.id);
      const savedName = this.profileNameForId(o.saved_profile_id);
      const accent =
        this.rawSettings?.device_accents?.[o.info.id] ??
        prev?.accent ??
        ACCENT_PALETTE[idx % ACCENT_PALETTE.length].hex;
      return {
        id: o.info.id,
        name: o.info.name,
        type: this.guessDeviceType(o.info.name),
        channels: this.formatLayout(o.info.layout, o.info.channels),
        connected: o.info.is_connected,
        delayMs: Math.round(o.delay_ms),
        accent,
        savedProfile: savedName,
        isNew: false,
      };
    });

    const activeStatuses = outputs.filter((o) => o.is_active && o.info.is_connected);
    if (activeStatuses.length > 0) {
      const byDeviceId = new Map(activeStatuses.map((o) => [o.info.id, o]));
      const primaryStatus = activeStatuses.find((o) => o.is_primary) ?? activeStatuses[0];

      // Premier chargement (remplace les fausses tranches de démo par les vraies sorties WASAPI)
      const isInitialDemo =
        this.strips.length === 0 ||
        this.strips.every((s) => !outputs.some((o) => o.info.id === s.deviceId));

      if (isInitialDemo) {
        this.strips = activeStatuses.map((o, idx) => {
          const savedName = this.profileNameForId(o.saved_profile_id);
          const appliedName = this.profileNameForId(o.applied_profile_id);
          const accent =
            this.rawSettings?.device_accents?.[o.info.id] ??
            ACCENT_PALETTE[idx % ACCENT_PALETTE.length].hex;
          return {
            id: o.is_primary ? "strip-main" : `strip-${idx + 1}`,
            deviceId: o.info.id,
            label: "",
            isPrimary: o.is_primary,
            muted: o.muted,
            volume: Math.round(o.volume * 100),
            accent,
            savedProfile: savedName,
            appliedProfile: appliedName,
            dirty: false,
            eq: this.cloneProfileEqByName(appliedName),
          };
        });
      } else {
        // Met à jour la tranche principale si l'appareil prioritaire #1 a changé
        const primaryStrip = this.strips.find((s) => s.isPrimary);
        if (primaryStrip && primaryStatus && primaryStrip.deviceId !== primaryStatus.info.id) {
          const savedName = this.profileNameForId(primaryStatus.saved_profile_id);
          const appliedName = this.profileNameForId(primaryStatus.applied_profile_id);
          const dev = this.getDeviceById(primaryStatus.info.id);
          primaryStrip.deviceId = primaryStatus.info.id;
          primaryStrip.label = "";
          if (dev) primaryStrip.accent = dev.accent;
          primaryStrip.savedProfile = savedName;
          primaryStrip.appliedProfile = appliedName;
          primaryStrip.dirty = false;
          primaryStrip.eq = this.cloneProfileEqByName(appliedName);
        }

        // Ne supprime JAMAIS automatiquement les tranches existantes quand un appareil s'éteint
        // ou disparaît de WASAPI : elles restent masquées et réapparaissent dès la reconnexion.

        // Ajoute uniquement les nouvelles sorties actives qui n'ont pas encore de tranche.
        for (const [devId, o] of byDeviceId) {
          if (!this.strips.some((s) => s.deviceId === devId)) {
            const savedName = this.profileNameForId(o.saved_profile_id);
            const appliedName = this.profileNameForId(o.applied_profile_id);
            const accent =
              this.rawSettings?.device_accents?.[devId] ??
              ACCENT_PALETTE[this.strips.length % ACCENT_PALETTE.length].hex;
            this.strips.push({
              id: `strip-${this.nextStripSeq++}`,
              deviceId: devId,
              label: "",
              isPrimary: false,
              muted: o.muted,
              volume: Math.round(o.volume * 100),
              accent,
              savedProfile: savedName,
              appliedProfile: appliedName,
              dirty: false,
              eq: this.cloneProfileEqByName(appliedName),
            });
          }
        }
      }

      if (!this.strips.some((s) => s.id === this.selectedStripId) && this.strips.length > 0) {
        this.selectedStripId = this.strips[0].id;
      }
      this.eqVersion++;
    }
  }

  private buildBackendProfileForStrip(strip: MixerStrip): BackendProfile {
    return {
      id: this.profileIdForName(strip.appliedProfile),
      name: strip.appliedProfile,
      preamp_db: strip.eq.preamp,
      mode: this.eqMode,
      bands: strip.eq.bands.map((b) => ({
        kind: this.toBackendKind(b.kind),
        freq_hz: b.freq,
        gain_db: b.gain,
        q: b.q,
        enabled: b.enabled,
      })),
      effects: { ...(strip.eq.effects ?? defaultEffects()) },
      swap_lr: Boolean(strip.eq.swapLr),
      balance: strip.eq.balance ?? 0,
      limiter_enabled: strip.eq.limiterEnabled ?? true,
      night_mode: Boolean(strip.eq.nightMode),
    };
  }

  private pushActiveOutputsToBackend() {
    if (!this.engineConnected) return;
    const channels: MixerChannelPayload[] = this.strips.map((s) => {
      const dev = this.getDeviceById(s.deviceId);
      const appExes = this.apps
        .filter((a) => a.stripId === s.id)
        .map((a) => a.exe);
      return {
        id: s.id,
        device_id: s.deviceId,
        label: this.getStripTitle(s),
        is_primary: s.isPrimary,
        profile_id: this.profileIdForName(s.appliedProfile),
        volume: s.volume / 100,
        muted: s.muted,
        delay_ms: dev?.delayMs ?? 0,
        app_exes: appExes,
        ducking_enabled: Boolean(s.duckingEnabled) && !s.isPrimary,
        ducking_amount: s.duckingAmount ?? 0.5,
      };
    });
    this.lastLocalPushMs = Date.now();
    void setMixerChannels(channels);
  }

  private lastLocalPushMs = 0;

  async syncFromExternalChange() {
    if (!this.engineConnected) return;
    if (Date.now() - this.lastLocalPushMs < 200) return;
    try {
      const [b, chs, outs] = await Promise.all([
        getBypass(),
        getMixerChannels().catch(() => [] as MixerChannelPayload[]),
        listOutputs(),
      ]);
      this.bypass = b;
      this.applyBackendOutputs(outs);
      for (const ch of chs) {
        const s = this.strips.find((x) => x.id === ch.id);
        if (s) {
          s.volume = Math.round(ch.volume * 100);
          s.muted = ch.muted;
          const pName = this.profileNameForId(ch.profile_id);
          if (pName !== s.appliedProfile && !s.dirty) {
            s.appliedProfile = pName;
            s.savedProfile = pName;
            s.eq = this.cloneProfileEqByName(pName);
            this.eqVersion++;
          }
        }
      }
    } catch {
      // ignore
    }
  }

  async initEngine() {
    try {
      const [bypass, profiles, outputs, settings, cable, savedChannels] = await Promise.all([
        getBypass(),
        listProfiles(),
        listOutputs(),
        getSettings(),
        cableStatus(),
        getMixerChannels().catch(() => [] as MixerChannelPayload[]),
      ]);

      this.engineConnected = true;
      this.bypass = bypass;
      this.backendProfiles = profiles;
      this.rawSettings = settings;
      this.cable = cable;
      // En mode réel Tauri, on retire les fausses apps de démo : l'utilisateur ajoute celles qu'il veut via '+'.
      this.apps = [];

      // Applique les réglages sauvegardés
      this.autostart = settings.autostart;
      this.closeToTray = settings.close_action === "tray";
      this.limiterEnabled = settings.limiter_enabled;
      this.autoHeadroom = settings.auto_headroom ?? true;
      this.sampleRate = String(settings.sample_rate_hz);
      this.bufferSize = String(settings.buffer_size_frames);
      this.hideOffline = Boolean(settings.hide_offline_devices);
      this.showPriorityPanel = settings.show_priority_panel ?? true;
      this.advancedEqMode = Boolean(settings.advanced_eq_mode);
      this.notificationsEnabled = settings.notifications_enabled ?? true;
      this.autoPresetEnabled = Boolean(settings.auto_preset_enabled);
      this.appPresetRules = (settings.app_preset_rules ?? []).map((r) => ({ ...r }));
      this.shortcuts = { ...(settings.shortcuts ?? {}) };
      if (settings.eq_mode === "graphic" || settings.eq_mode === "parametric") {
        this.eqMode = settings.eq_mode;
      }
      if (settings.language === "fr" || settings.language === "en") {
        this.locale = settings.language;
        document.documentElement.lang = settings.language;
      }
      if (settings.theme === "dark" || settings.theme === "light") {
        this.theme = settings.theme;
      }
      this.themePreset = settings.theme_preset || (settings.theme === "light" ? "light" : "dark");
      this.customBg = settings.custom_bg || "#0f1218";
      this.customSurface = settings.custom_surface || "#171b24";
      this.globalAccent = settings.global_accent || "#FF5E1A";
      this.uiScalePercent = settings.ui_scale_percent || 100;
      this.compactMode = Boolean(settings.compact_mode);
      const sp = settings.spectrum_style;
      this.spectrumStyle =
        sp === "bars" || sp === "wave" || sp === "fill" || sp === "off" ? sp : "bars";
      this.applyCurrentAppearance();

      this.applyBackendOutputs(outputs);

      // V2 : restaure TOUTES les tranches sauvegardées dans routing.json sans filtrage
      // (même si un casque sans fil / USB est éteint au démarrage, ses canaux restent en mémoire
      // et réapparaîtront dès qu'il sera rallumé).
      const validSavedChannels = savedChannels;
      if (validSavedChannels.length > 0) {
        const primaryDevId = this.getPrimaryDevice()?.id;
        this.strips = validSavedChannels.map((ch, idx) => {
          const resolvedDeviceId =
            ch.is_primary && primaryDevId ? primaryDevId : ch.device_id;
          const profileName = this.profileNameForId(ch.profile_id);
          const dev = this.getDeviceById(resolvedDeviceId);
          const accent =
            idx === 0
              ? (dev?.accent ?? ACCENT_PALETTE[0].hex)
              : ACCENT_PALETTE[idx % ACCENT_PALETTE.length].hex;
          // La tranche principale affiche toujours le nom réel de l'appareil prioritaire #1.
          const label = ch.is_primary || (dev && ch.label === dev.name) ? "" : ch.label;
          return {
            id: ch.id,
            deviceId: resolvedDeviceId,
            label,
            isPrimary: ch.is_primary,
            muted: ch.muted,
            volume: Math.round(ch.volume * 100),
            accent,
            savedProfile: profileName,
            appliedProfile: profileName,
            dirty: false,
            duckingEnabled: Boolean(ch.ducking_enabled) && !ch.is_primary,
            duckingAmount: ch.ducking_amount ?? 0.5,
            eq: this.cloneProfileEqByName(profileName),
          };
        });
        // Met à jour le compteur d'ID pour ne jamais collisionner avec les tranches restaurées.
        for (const s of this.strips) {
          const m = /^strip-(\d+)$/.exec(s.id);
          if (m) {
            this.nextStripSeq = Math.max(this.nextStripSeq, Number(m[1]) + 1);
          }
        }
        if (!this.strips.some((s) => s.id === this.selectedStripId) && this.strips.length > 0) {
          this.selectedStripId = this.strips[0].id;
        }
        this.eqVersion++;
      }

      // Restaure les applications épinglées sur leur tranche exacte (via `app_exes` sauvegardés
      // dans routing.json, avec repli sur `device_id`) et récupère leur vrai volume Windows.
      const liveApps = await listAudioApps().catch(() => []);
      this.detectedApps = liveApps;
      const liveByExe = new Map(liveApps.map((a) => [a.exe.toLowerCase(), a]));
      const savedStripByExe = new Map<string, string>();
      for (const ch of validSavedChannels) {
        for (const exe of ch.app_exes ?? []) {
          savedStripByExe.set(exe.toLowerCase(), ch.id);
        }
      }

      const pinned = settings.pinned_apps ?? [];
      const seenExes = new Set<string>();
      const restoredApps: RoutedApp[] = [];
      for (const p of pinned) {
        const lower = p.exe.toLowerCase();
        if (seenExes.has(lower)) continue;
        seenExes.add(lower);
        const exactStripId = savedStripByExe.get(lower);
        const matchStrip =
          (exactStripId ? this.strips.find((s) => s.id === exactStripId) : undefined) ??
          this.strips.find((s) => s.deviceId === p.device_id) ??
          this.strips[0];
        const live = liveByExe.get(lower);
        const style = this.appAppearance(p.exe);
        restoredApps.push({
          id: `app-${p.exe}`,
          exe: p.exe,
          name: live?.name ?? p.name,
          color: style.color,
          icon: style.icon,
          iconUrl: live?.icon_data_url ?? p.icon_data_url ?? null,
          volume: live ? Math.round(live.volume * 100) : 100,
          stripId: matchStrip?.id ?? "strip-main",
        });
      }
      this.apps = restoredApps;

      this.pushActiveOutputsToBackend();
      void this.refreshAudioHealth();

      // Abonnements temps réel aux événements du moteur Rust
      void onDevicesChanged((next) => this.applyBackendOutputs(next));
      void onCableStatusChanged((status) => {
        this.cable = status;
      });
      void onSpectrum((bins) => {
        this.liveSpectrum = bins;
      });
      void onLevels((levels) => {
        this.liveLevels = levels;
      });
      void onEngineError((msg) => {
        this.showToast(`Erreur audio : ${msg}`);
      });
      void listen("aurix-state-sync", () => {
        void this.syncFromExternalChange();
      });

      // Vérifie silencieusement s'il existe une nouvelle version sur GitHub Releases (après 4 s).
      setTimeout(() => {
        void this.checkForUpdates(true);
      }, 4000);
    } catch {
      this.engineConnected = false;
    }
  }

  async persistSettings() {
    if (!this.engineConnected || !this.rawSettings) return;
    const next: BackendSettings = {
      ...this.rawSettings,
      language: this.locale,
      theme: this.theme,
      theme_preset: this.themePreset,
      custom_bg: this.customBg,
      custom_surface: this.customSurface,
      global_accent: this.globalAccent,
      ui_scale_percent: this.uiScalePercent,
      compact_mode: this.compactMode,
      spectrum_style: this.spectrumStyle,
      autostart: this.autostart,
      close_action: this.closeToTray ? "tray" : "quit",
      limiter_enabled: this.limiterEnabled,
      auto_headroom: this.autoHeadroom,
      sample_rate_hz: Number(this.sampleRate) || 48000,
      buffer_size_frames: Number(this.bufferSize) || 256,
      hide_offline_devices: this.hideOffline,
      show_priority_panel: this.showPriorityPanel,
      eq_mode: this.eqMode,
      advanced_eq_mode: this.advancedEqMode,
      notifications_enabled: this.notificationsEnabled,
      shortcuts: { ...this.shortcuts },
      auto_preset_enabled: this.autoPresetEnabled,
      app_preset_rules: this.appPresetRules.map((r) => ({ ...r })),
      pinned_apps: this.apps.map((a) => {
        const strip = this.getStripById(a.stripId);
        return {
          exe: a.exe,
          name: a.name,
          device_id: strip?.deviceId ?? this.strips[0]?.deviceId ?? "",
          icon_data_url: a.iconUrl ?? null,
        };
      }),
    };
    this.rawSettings = next;
    try {
      await setSettings(next);
    } catch (e) {
      this.showToast(`Erreur paramètres : ${String(e)}`);
    }
  }

  async refreshCableStatus() {
    if (!this.engineConnected) return;
    try {
      this.cable = await cableStatus();
    } catch {
      // ignore
    }
  }

  toggleHideOffline() {
    this.hideOffline = !this.hideOffline;
    void this.persistSettings();
  }

  togglePriorityPanel() {
    this.showPriorityPanel = !this.showPriorityPanel;
    void this.persistSettings();
  }

  setEqMode(mode: EqMode) {
    this.eqMode = mode;
    void this.persistSettings();
  }

  toggleAdvancedEqMode() {
    this.advancedEqMode = !this.advancedEqMode;
    void this.persistSettings();
  }

  cableInstalling = $state(false);

  async runAutoInstallCable() {
    if (!this.engineConnected) {
      this.showToast("Installation auto disponible uniquement dans l'application Aurix");
      return;
    }
    this.cableInstalling = true;
    this.showToast("Téléchargement de l'installateur officiel VB-Cable...");
    try {
      await autoInstallCable();
      this.showToast("Installateur VB-Cable lancé ! Acceptez la demande administrateur puis vérifiez.");
      await this.refreshCableStatus();
    } catch (e) {
      this.showToast(`Installation auto impossible : ${String(e)}`);
    } finally {
      this.cableInstalling = false;
    }
  }

  async launchCableInstall() {
    if (this.engineConnected) {
      try {
        await startCableInstall();
        this.showToast("Page officielle VB-Audio ouverte dans le navigateur");
      } catch (e) {
        this.showToast(`Impossible d'ouvrir le lien : ${String(e)}`);
      }
    } else {
      this.showToast("Lien officiel : https://vb-audio.com/Cable/");
    }
  }

  async openConfigFolder() {
    if (this.engineConnected) {
      try {
        await openConfigDir();
      } catch (e) {
        this.showToast(`Erreur : ${String(e)}`);
      }
    } else {
      this.showToast("Dossier config : %APPDATA%\\com.aurix.equalizer");
    }
  }

  get availablePresetNames(): string[] {
    if (this.backendProfiles.length > 0) {
      return this.backendProfiles.map((p) => p.name);
    }
    return PRESET_NAMES;
  }

  async duplicateStripProfile(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;

    const originalName = strip.appliedProfile;
    // Capture les modifications en cours pour le nouveau preset dupliqué.
    const modifiedEq: EqState = {
      preamp: strip.eq.preamp,
      bands: strip.eq.bands.map((b) => ({ ...b })),
      effects: { ...(strip.eq.effects ?? defaultEffects()) },
      swapLr: Boolean(strip.eq.swapLr),
      balance: strip.eq.balance ?? 0,
      limiterEnabled: strip.eq.limiterEnabled ?? true,
    };

    // Si la courbe d'origine a été modifiée sans être sauvegardée, on restaure d'abord
    // le son et les valeurs d'origine dans Rust pour qu'elle reste intacte.
    if (strip.dirty) {
      await this.restoreSavedProfileInEngine(originalName);
    }

    // Génère un nom unique "<nom> (copie)" / "<nom> (copie 2)"...
    let candidate = `${originalName} (copie)`;
    let n = 2;
    while (this.availablePresetNames.some((p) => p.toLowerCase() === candidate.toLowerCase())) {
      candidate = `${originalName} (copie ${n++})`;
    }

    const slug = candidate
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");
    const newProfile: BackendProfile = {
      id: `copy-${slug || "preset"}-${Date.now()}`,
      name: candidate,
      preamp_db: modifiedEq.preamp,
      mode: this.eqMode,
      bands: modifiedEq.bands.map((b) => ({
        kind: this.toBackendKind(b.kind),
        freq_hz: b.freq,
        gain_db: b.gain,
        q: b.q,
        enabled: b.enabled,
      })),
      effects: { ...(modifiedEq.effects ?? defaultEffects()) },
      swap_lr: Boolean(modifiedEq.swapLr),
      balance: modifiedEq.balance ?? 0,
      limiter_enabled: modifiedEq.limiterEnabled ?? true,
    };

    if (this.engineConnected) {
      try {
        await saveProfile(newProfile);
      } catch (e) {
        this.showToast(`Erreur duplication : ${String(e)}`);
        return;
      }
    }

    this.backendProfiles.push(newProfile);
    strip.dirty = false;
    strip.appliedProfile = newProfile.name;
    strip.savedProfile = newProfile.name;
    strip.eq = modifiedEq;
    if (this.engineConnected) {
      void saveAssignment(strip.deviceId, newProfile.id);
    }
    this.eqVersion++;
    this.showToast(`Profil dupliqué : "${newProfile.name}" (l'original reste intact)`);
  }

  async renameProfile(oldName: string, rawNewName: string): Promise<boolean> {
    const newName = rawNewName.trim();
    if (!newName || newName === oldName) return false;
    if (this.availablePresetNames.some((n) => n.toLowerCase() === newName.toLowerCase())) {
      this.showToast(`Un preset nommé "${newName}" existe déjà.`);
      return false;
    }

    const idx = this.backendProfiles.findIndex((p) => p.name === oldName);
    if (idx < 0) return false;
    const updated: BackendProfile = { ...this.backendProfiles[idx], name: newName };

    if (this.engineConnected) {
      try {
        await saveProfile(updated);
      } catch (e) {
        this.showToast(`Erreur renommage : ${String(e)}`);
        return false;
      }
    }

    this.backendProfiles[idx] = updated;
    for (const s of this.strips) {
      if (s.appliedProfile === oldName) s.appliedProfile = newName;
      if (s.savedProfile === oldName) s.savedProfile = newName;
    }
    for (const d of this.devices) {
      if (d.savedProfile === oldName) d.savedProfile = newName;
    }
    this.showToast(`Preset renommé en "${newName}"`);
    return true;
  }

  async moveProfileOrder(name: string, delta: -1 | 1) {
    const idx = this.backendProfiles.findIndex((p) => p.name === name);
    const target = idx + delta;
    if (idx < 0 || target < 0 || target >= this.backendProfiles.length) return;
    const [moved] = this.backendProfiles.splice(idx, 1);
    this.backendProfiles.splice(target, 0, moved);
    if (this.engineConnected) {
      try {
        await reorderProfiles(this.backendProfiles.map((p) => p.id));
      } catch {
        // ignore
      }
    }
  }

  async reorderProfileByName(fromName: string, toName: string) {
    if (fromName === toName) return;
    const fromIdx = this.backendProfiles.findIndex((p) => p.name === fromName);
    const toIdx = this.backendProfiles.findIndex((p) => p.name === toName);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = this.backendProfiles.splice(fromIdx, 1);
    this.backendProfiles.splice(toIdx, 0, moved);
    if (this.engineConnected) {
      try {
        await reorderProfiles(this.backendProfiles.map((p) => p.id));
      } catch {
        // ignore
      }
    }
  }

  addBandToSelectedStrip() {
    const strip = this.getSelectedStrip();
    if (!strip || strip.eq.bands.length >= 16) return;
    const lastFreq = strip.eq.bands[strip.eq.bands.length - 1]?.freq ?? 1000;
    const nextFreq = Math.min(20000, Math.max(20, Math.round(lastFreq < 12000 ? lastFreq * 1.4 : 1000)));
    strip.eq.bands.push({
      kind: "Peaking",
      freq: nextFreq,
      gain: 0,
      q: 1.4,
      enabled: true,
    });
    strip.eq.bands.sort((a, b) => a.freq - b.freq);
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  removeBandFromSelectedStrip(idx: number) {
    const strip = this.getSelectedStrip();
    if (!strip || strip.eq.bands.length <= 1) return;
    strip.eq.bands.splice(idx, 1);
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  async importPresetsFromFile() {
    if (!this.engineConnected) {
      this.showToast("Import disponible uniquement dans l'application Aurix");
      return;
    }
    try {
      const imported = await importPresetsDialog();
      if (!imported || imported.length === 0) return;
      this.backendProfiles.push(...imported);
      const strip = this.getSelectedStrip();
      if (strip) {
        this.previewStripProfile(strip.id, imported[0].name);
      }
      this.showToast(
        imported.length === 1
          ? `Preset "${imported[0].name}" importé`
          : `${imported.length} presets importés`,
      );
    } catch (e) {
      this.showToast(`Erreur import : ${String(e)}`);
    }
  }

  async exportCurrentPresetToFile(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    if (!this.engineConnected) {
      this.showToast("Export disponible uniquement dans l'application Aurix");
      return;
    }
    try {
      const id = this.profileIdForName(strip.appliedProfile);
      const savedPath = await exportPresetsDialog([id], strip.appliedProfile);
      if (savedPath) {
        this.showToast(`Preset exporté : ${savedPath}`);
      }
    } catch (e) {
      this.showToast(`Erreur export : ${String(e)}`);
    }
  }

  async exportDiagnosticLogs() {
    if (this.engineConnected) {
      try {
        const path = await exportLogs();
        this.showToast(`Journaux exportés : ${path}`);
      } catch (e) {
        this.showToast(`Erreur export journaux : ${String(e)}`);
      }
    } else {
      this.showToast("Journaux exportés : aurix-diagnostic.txt");
    }
  }

  getPrimaryDevice(): UiDevice | undefined {
    return this.devices.find((d) => d.connected) ?? this.devices[0];
  }

  syncPrimaryStrip() {
    const primaryDev = this.getPrimaryDevice();
    const primaryStrip = this.strips.find((s) => s.isPrimary);
    if (primaryDev && primaryStrip && primaryStrip.deviceId !== primaryDev.id) {
      primaryStrip.deviceId = primaryDev.id;
      primaryStrip.accent = primaryDev.accent;
      primaryStrip.savedProfile = primaryDev.savedProfile;
      primaryStrip.appliedProfile = primaryDev.savedProfile;
      primaryStrip.dirty = false;
      primaryStrip.eq = this.cloneProfileEqByName(primaryDev.savedProfile);
      this.eqVersion++;
      this.pushActiveOutputsToBackend();
      void this.refreshAudioHealth();
    }
  }

  getDeviceById(id: string): UiDevice | undefined {
    return this.devices.find((d) => d.id === id);
  }

  getStripById(id: string): MixerStrip | undefined {
    return this.strips.find((s) => s.id === id);
  }

  getSelectedStrip(): MixerStrip | undefined {
    return this.getStripById(this.selectedStripId) ?? this.strips[0];
  }

  getStripTitle(strip: MixerStrip): string {
    const dev = this.getDeviceById(strip.deviceId);
    if (!strip.isPrimary && strip.label.trim()) return strip.label.trim();
    return dev ? dev.name : "Sortie";
  }

  switchTab(tab: TabId) {
    if (tab !== "settings") this.lastMainTab = tab;
    this.activeTab = tab;
  }

  closeSettings() {
    this.switchTab(this.lastMainTab);
  }

  setTheme(theme: ThemeMode) {
    this.theme = theme;
    document.documentElement.setAttribute("data-theme", theme);
    this.eqVersion++;
    void this.persistSettings();
  }

  setLocale(locale: Locale) {
    this.locale = locale;
    document.documentElement.lang = locale;
    this.showToast(locale === "fr" ? "Langue enregistrée : Français" : "Language saved: English");
    void this.persistSettings();
  }

  async toggleBypass() {
    const next = !this.bypass;
    this.bypass = next;
    this.eqVersion++;
    if (this.engineConnected) {
      try {
        await setBypass(next);
      } catch {
        this.bypass = !next;
        this.eqVersion++;
        return;
      }
    }
    this.showToast(
      this.bypass ? "Bypass activé — son non traité" : "Égaliseur Aurix actif",
    );
  }

  showToast(message: string, actionLabel?: string, actionCallback?: () => void) {
    const id = this.nextToastId++;
    this.toasts.push({ id, message, actionLabel, actionCallback });
    const duration = actionLabel ? 5000 : 2800;
    setTimeout(() => {
      this.dismissToast(id);
    }, duration);
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  cycleStripAccent(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    const idx = ACCENT_PALETTE.findIndex(
      (c) => c.hex.toLowerCase() === strip.accent.toLowerCase(),
    );
    strip.accent = ACCENT_PALETTE[(idx + 1) % ACCENT_PALETTE.length].hex;
    this.eqVersion++;
  }

  setStripVolume(stripId: string, val: number) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    strip.volume = val;
    if (strip.muted && val > 0) strip.muted = false;
    this.pushActiveOutputsToBackend();
  }

  toggleMute(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    strip.muted = !strip.muted;
    this.pushActiveOutputsToBackend();
  }

  setDeviceDelay(deviceId: string, val: number) {
    const dev = this.getDeviceById(deviceId);
    if (dev) {
      dev.delayMs = val;
      this.pushActiveOutputsToBackend();
      void this.refreshAudioHealth();
    }
  }

  private appAppearance(exe: string): { icon: string; color: string } {
    const e = exe.toLowerCase();
    if (e.includes("spotify")) return { icon: "🎵", color: "#1DB954" };
    if (e.includes("discord")) return { icon: "💬", color: "#5865F2" };
    if (e.includes("firefox")) return { icon: "🦊", color: "#FF9400" };
    if (e.includes("chrome") || e.includes("msedge") || e.includes("brave") || e.includes("opera")) {
      return { icon: "🌐", color: "#00D4FF" };
    }
    if (e.includes("steam") || e.includes("game") || e.includes("valorant") || e.includes("cs2")) {
      return { icon: "🎮", color: "#FF5E1A" };
    }
    return { icon: "🔊", color: "#9B5CFF" };
  }

  async openAddAppModal(stripId: string) {
    this.addAppModalStripId = stripId;
    await this.refreshDetectedApps();
  }

  async refreshDetectedApps() {
    if (!this.engineConnected) {
      this.detectedApps = [
        { name: "Spotify", exe: "spotify.exe", volume: 0.75, muted: false },
        { name: "Discord", exe: "discord.exe", volume: 0.9, muted: false },
        { name: "Firefox", exe: "firefox.exe", volume: 0.7, muted: false },
      ];
      return;
    }
    try {
      this.detectedApps = await listAudioApps();
      // Met à jour les icônes réelles des apps déjà épinglées.
      const byExe = new Map(this.detectedApps.map((a) => [a.exe.toLowerCase(), a]));
      let iconUpdated = false;
      for (const app of this.apps) {
        const live = byExe.get(app.exe.toLowerCase());
        if (live?.icon_data_url && app.iconUrl !== live.icon_data_url) {
          app.iconUrl = live.icon_data_url;
          iconUpdated = true;
        }
      }
      if (iconUpdated) void this.persistSettings();
    } catch {
      this.detectedApps = [];
    }
  }

  audioHealth = $state<AudioHealth | null>(null);
  updateAvailable = $state<{ version: string; notes: string } | null>(null);
  updateStatus = $state<"idle" | "checking" | "downloading" | "up-to-date" | "error">("idle");
  updateProgress = $state(0);
  private pendingUpdate: Update | null = null;

  async checkForUpdates(silent = false) {
    if (!this.engineConnected) return;
    if (this.updateStatus === "checking" || this.updateStatus === "downloading") return;
    this.updateStatus = "checking";
    try {
      const update = await check();
      if (update) {
        this.pendingUpdate = update;
        this.updateAvailable = {
          version: update.version,
          notes: update.body ?? "",
        };
        this.updateStatus = "idle";
        if (!silent) {
          this.showToast(`Mise à jour Aurix v${update.version} disponible !`);
        }
      } else {
        this.pendingUpdate = null;
        this.updateAvailable = null;
        this.updateStatus = "up-to-date";
        if (!silent) {
          this.showToast("Aurix est déjà à jour !");
        }
      }
    } catch (e) {
      this.updateStatus = silent ? "idle" : "error";
      if (!silent) {
        this.showToast(`Vérification impossible : ${String(e)}`);
      }
    }
  }

  async installAvailableUpdate() {
    if (!this.pendingUpdate || this.updateStatus === "downloading") return;
    this.updateStatus = "downloading";
    this.updateProgress = 0;
    try {
      let downloaded = 0;
      let total = 0;
      await this.pendingUpdate.download((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            this.updateProgress = Math.min(100, Math.round((downloaded / total) * 100));
          }
        } else if (event.event === "Finished") {
          this.updateProgress = 100;
        }
      });
      await prepareForUpdate();
      await this.pendingUpdate.install();
      await relaunch();
    } catch (e) {
      this.updateStatus = "error";
      this.showToast(`Échec de la mise à jour : ${String(e)}`);
    }
  }
  themePreset = $state<string>("dark");
  customBg = $state<string>("#0f1218");
  customSurface = $state<string>("#171b24");
  globalAccent = $state<string>("#FF5E1A");
  uiScalePercent = $state<number>(100);
  compactMode = $state<boolean>(false);
  spectrumStyle = $state<SpectrumStyle>("bars");
  notificationsEnabled = $state(true);

  applyCurrentAppearance() {
    applyAppearanceToDocument({
      themePreset: this.themePreset,
      globalAccent: this.globalAccent,
      customBg: this.customBg,
      customSurface: this.customSurface,
      uiScalePercent: this.uiScalePercent,
      compactMode: this.compactMode,
    });
  }

  setThemePreset(id: string) {
    this.themePreset = id;
    const def = THEME_CATALOG.find((x) => x.id === id);
    if (def) {
      // Applique aussi la couleur d'accentuation propre au thème choisi (toujours modifiable ensuite).
      this.globalAccent = def.previewAccent;
      this.theme = def.isLight ? "light" : "dark";
    } else {
      this.theme = id === "custom" && hexLuminance(this.customBg) > 0.48 ? "light" : "dark";
    }
    this.applyCurrentAppearance();
    void this.persistSettings();
  }

  setGlobalAccent(hex: string) {
    this.globalAccent = hex;
    this.applyCurrentAppearance();
    void this.persistSettings();
  }

  setCustomThemeColors(bg: string, surface: string) {
    this.customBg = bg;
    this.customSurface = surface;
    this.themePreset = "custom";
    this.theme = hexLuminance(bg) > 0.48 ? "light" : "dark";
    this.applyCurrentAppearance();
    void this.persistSettings();
  }

  setUiScale(percent: number) {
    this.uiScalePercent = percent;
    this.applyCurrentAppearance();
    void this.persistSettings();
  }

  toggleCompactMode() {
    this.compactMode = !this.compactMode;
    this.applyCurrentAppearance();
    void this.persistSettings();
  }

  setSpectrumStyle(style: SpectrumStyle) {
    this.spectrumStyle = style;
    void this.persistSettings();
  }
  autoPresetEnabled = $state(false);
  appPresetRules = $state<AppPresetRule[]>([]);
  shortcuts = $state<Record<string, string | null>>({});

  toggleNotifications() {
    this.notificationsEnabled = !this.notificationsEnabled;
    void this.persistSettings();
  }

  toggleAutoPresetEnabled() {
    this.autoPresetEnabled = !this.autoPresetEnabled;
    void this.persistSettings();
    this.showToast(
      this.autoPresetEnabled
        ? "Presets automatiques par jeu activés"
        : "Presets automatiques désactivés",
    );
  }

  addAppPresetRule(rawExe: string, profileName: string, label?: string) {
    const cleanExe = rawExe.trim().toLowerCase();
    if (!cleanExe) return;
    const exe = cleanExe.endsWith(".exe") ? cleanExe : `${cleanExe}.exe`;
    const profId = this.profileIdForName(profileName);
    const niceLabel =
      label?.trim() ||
      exe.replace(/\.exe$/i, "").replace(/^./, (c) => c.toUpperCase());
    const existing = this.appPresetRules.find((r) => r.exe.toLowerCase() === exe);
    if (existing) {
      existing.profile_id = profId;
      existing.enabled = true;
    } else {
      this.appPresetRules.push({
        exe,
        label: niceLabel,
        profile_id: profId,
        enabled: true,
      });
    }
    void this.persistSettings();
    this.showToast(`Règle auto ajoutée : ${niceLabel} → ${profileName}`);
  }

  removeAppPresetRule(exe: string) {
    this.appPresetRules = this.appPresetRules.filter((r) => r.exe !== exe);
    void this.persistSettings();
  }

  moveAppPresetRule(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= this.appPresetRules.length) return;
    const copy = [...this.appPresetRules];
    const [item] = copy.splice(index, 1);
    copy.splice(target, 0, item);
    this.appPresetRules = copy;
    void this.persistSettings();
  }

  toggleAppPresetRule(exe: string) {
    const r = this.appPresetRules.find((x) => x.exe === exe);
    if (!r) return;
    r.enabled = !r.enabled;
    void this.persistSettings();
  }

  updateAppPresetRuleProfile(exe: string, profileId: string) {
    const r = this.appPresetRules.find((x) => x.exe === exe);
    if (!r) return;
    r.profile_id = profileId;
    void this.persistSettings();
  }

  setShortcutCombo(actionKey: string, combo: string | null) {
    const cleaned = combo?.trim() ? combo.trim() : null;
    this.shortcuts = { ...this.shortcuts, [actionKey]: cleaned };
    void this.persistSettings();
    this.showToast(cleaned ? `Raccourci enregistré : ${cleaned}` : "Raccourci effacé");
  }

  async refreshAudioHealth() {
    if (!this.engineConnected) return;
    try {
      const h = await getAudioHealth();
      this.audioHealth = h;
      // Synchronise les vraies icônes (ex. Spotify lancé après Aurix) sur les apps épinglées du Mixeur.
      const byExe = new Map(h.captured_apps.map((a) => [a.exe.toLowerCase(), a.icon_data_url]));
      let iconUpdated = false;
      for (const app of this.apps) {
        const url = byExe.get(app.exe.toLowerCase());
        if (url && app.iconUrl !== url) {
          app.iconUrl = url;
          iconUpdated = true;
        }
      }
      if (iconUpdated) void this.persistSettings();
    } catch {
      // ignore
    }
  }

  toggleStripDucking(stripId: string) {
    const s = this.getStripById(stripId);
    if (!s || s.isPrimary) return;
    s.duckingEnabled = !s.duckingEnabled;
    if (s.duckingAmount === undefined) s.duckingAmount = 0.5;
    this.pushActiveOutputsToBackend();
    this.showToast(
      s.duckingEnabled
        ? `Ducking activé sur ${this.getStripTitle(s)} (-${Math.round(s.duckingAmount * 100)}%)`
        : `Ducking désactivé sur ${this.getStripTitle(s)}`,
    );
  }

  setStripDuckingAmount(stripId: string, amount: number) {
    const s = this.getStripById(stripId);
    if (!s || s.isPrimary) return;
    s.duckingAmount = Math.max(0.1, Math.min(0.9, amount));
    this.pushActiveOutputsToBackend();
  }

  toggleNightMode() {
    const s = this.getSelectedStrip();
    if (!s) return;
    s.eq.nightMode = !s.eq.nightMode;
    s.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(s.id, this.buildBackendProfileForStrip(s));
    }
    this.showToast(
      s.eq.nightMode
        ? "Mode Nuit activé (dialogues clairs, explosions adoucies)"
        : "Mode Nuit désactivé",
    );
  }

  playLrTestForSelectedStrip() {
    const s = this.getSelectedStrip();
    if (!s) return;
    if (this.engineConnected) {
      void playLrTest(s.id);
    }
    this.showToast("Test G / D : gauche puis droite");
  }

  private isEqEqual(a: EqState, b: EqState): boolean {
    if (
      Math.abs(a.preamp - b.preamp) > 0.01 ||
      Boolean(a.swapLr) !== Boolean(b.swapLr) ||
      Math.abs((a.balance ?? 0) - (b.balance ?? 0)) > 0.005 ||
      (a.limiterEnabled ?? true) !== (b.limiterEnabled ?? true) ||
      Boolean(a.nightMode) !== Boolean(b.nightMode) ||
      a.bands.length !== b.bands.length
    ) {
      return false;
    }
    const fa = a.effects ?? defaultEffects();
    const fb = b.effects ?? defaultEffects();
    if (
      Math.abs(fa.clarity - fb.clarity) > 0.01 ||
      Math.abs(fa.ambience - fb.ambience) > 0.01 ||
      Math.abs(fa.dynamic_boost - fb.dynamic_boost) > 0.01 ||
      Math.abs(fa.bass_boost - fb.bass_boost) > 0.01
    ) {
      return false;
    }
    for (let i = 0; i < a.bands.length; i++) {
      const ba = a.bands[i];
      const bb = b.bands[i];
      if (
        ba.kind !== bb.kind ||
        ba.enabled !== bb.enabled ||
        Math.abs(ba.freq - bb.freq) > 0.1 ||
        Math.abs(ba.gain - bb.gain) > 0.01 ||
        Math.abs(ba.q - bb.q) > 0.01
      ) {
        return false;
      }
    }
    return true;
  }

  applyEqSnapshotToSelectedStrip(eq: EqState) {
    const s = this.getSelectedStrip();
    if (!s) return;
    s.eq = {
      preamp: eq.preamp,
      bands: eq.bands.map((b) => ({ ...b })),
      effects: { ...(eq.effects ?? defaultEffects()) },
      swapLr: Boolean(eq.swapLr),
      balance: eq.balance ?? 0,
      limiterEnabled: eq.limiterEnabled ?? true,
      nightMode: Boolean(eq.nightMode),
    };
    const savedEq = this.cloneProfileEqByName(s.appliedProfile);
    s.dirty = !this.isEqEqual(s.eq, savedEq);
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(s.id, this.buildBackendProfileForStrip(s));
    }
  }

  async exportFullBackup() {
    if (!this.engineConnected) return;
    try {
      const path = await exportFullBackupDialog();
      if (path) this.showToast("Sauvegarde complète exportée !");
    } catch (e) {
      this.showToast(`Erreur sauvegarde : ${String(e)}`);
    }
  }

  async importFullBackup() {
    if (!this.engineConnected) return;
    try {
      const count = await importFullBackupDialog();
      if (count !== null && count > 0) {
        this.showToast("Sauvegarde restaurée ! Redémarre Aurix pour appliquer toute la configuration.");
      }
    } catch (e) {
      this.showToast(`Erreur restauration : ${String(e)}`);
    }
  }

  addAppToStrip(info: AudioAppInfo, stripId: string) {
    const existing = this.apps.find((a) => a.exe === info.exe);
    if (existing) {
      existing.stripId = stripId;
      existing.volume = Math.round(info.volume * 100);
      if (info.icon_data_url) existing.iconUrl = info.icon_data_url;
    } else {
      const style = this.appAppearance(info.exe);
      this.apps.push({
        id: `app-${info.exe}`,
        exe: info.exe,
        name: info.name,
        color: style.color,
        icon: style.icon,
        iconUrl: info.icon_data_url ?? null,
        volume: Math.round(info.volume * 100),
        stripId,
      });
    }
    this.addAppModalStripId = null;
    void this.persistSettings();
    this.pushActiveOutputsToBackend();
    const strip = this.getStripById(stripId);
    this.showToast(`${info.name} ajouté à ${strip ? this.getStripTitle(strip) : "la sortie"}`);
  }

  removeAppFromStrip(appId: string) {
    const app = this.apps.find((a) => a.id === appId);
    this.apps = this.apps.filter((a) => a.id !== appId);
    void this.persistSettings();
    this.pushActiveOutputsToBackend();
    if (app) this.showToast(`${app.name} retiré`);
  }

  setAppVolume(appId: string, val: number) {
    const app = this.apps.find((a) => a.id === appId);
    if (!app) return;
    app.volume = val;
    if (this.engineConnected) {
      void setAudioAppVolume(app.exe, val / 100);
    }
  }

  moveAppToStrip(appId: string, targetStripId: string) {
    const app = this.apps.find((a) => a.id === appId);
    const targetStrip = this.getStripById(targetStripId);
    if (app && targetStrip && app.stripId !== targetStrip.id) {
      app.stripId = targetStrip.id;
      void this.persistSettings();
      this.pushActiveOutputsToBackend();
      void this.refreshAudioHealth();
      this.showToast(`${app.name} routé vers ${this.getStripTitle(targetStrip)}`);
    }
  }

  /** Restaure dans le moteur Rust le profil sauvegardé (efface les modifs non enregistrées en mémoire). */
  private async restoreSavedProfileInEngine(profileName: string) {
    if (!this.engineConnected) return;
    const saved = this.backendProfiles.find((p) => p.name === profileName);
    if (saved) {
      try {
        await saveProfile(saved);
      } catch {
        // ignore
      }
    }
  }

  /** Demande un changement de preset ; ouvre la confirmation si la courbe a des modifs non sauvegardées. */
  requestSwitchPreset(stripId: string, targetPreset: string) {
    const strip = this.getStripById(stripId);
    if (!strip || strip.appliedProfile === targetPreset) return;
    if (strip.dirty) {
      this.pendingPresetSwitch = { stripId, targetPreset };
      return;
    }
    this.previewStripProfile(stripId, targetPreset);
  }

  async confirmPresetSwitch(action: "save" | "discard" | "cancel") {
    const pending = this.pendingPresetSwitch;
    this.pendingPresetSwitch = null;
    if (!pending || action === "cancel") return;

    const strip = this.getStripById(pending.stripId);
    if (!strip) return;

    if (action === "save") {
      await this.saveStripProfileAndAssignment(strip.id);
    } else {
      // Discard : restaure le profil enregistré dans Rust avant de basculer pour que le son suive la courbe.
      await this.restoreSavedProfileInEngine(strip.appliedProfile);
      strip.dirty = false;
    }
    this.previewStripProfile(pending.stripId, pending.targetPreset);
  }

  async createCustomProfile(stripId: string, rawName: string, copyCurrentCurve: boolean): Promise<boolean> {
    const name = rawName.trim();
    if (!name) {
      this.showToast("Le nom du preset ne peut pas être vide.");
      return false;
    }
    if (this.availablePresetNames.some((n) => n.toLowerCase() === name.toLowerCase())) {
      this.showToast(`Un preset nommé "${name}" existe déjà.`);
      return false;
    }

    const strip = this.getStripById(stripId);
    const sourceEq = copyCurrentCurve && strip ? strip.eq : clonePreset("Plat");
    const slug = name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");
    const newId = `custom-${slug || "preset"}-${Date.now()}`;

    const profile: BackendProfile = {
      id: newId,
      name,
      preamp_db: sourceEq.preamp,
      mode: this.eqMode,
      bands: sourceEq.bands.map((b) => ({
        kind: this.toBackendKind(b.kind),
        freq_hz: b.freq,
        gain_db: b.gain,
        q: b.q,
        enabled: b.enabled,
      })),
      effects: { ...(sourceEq.effects ?? defaultEffects()) },
      swap_lr: Boolean(sourceEq.swapLr),
      balance: sourceEq.balance ?? 0,
      limiter_enabled: sourceEq.limiterEnabled ?? true,
    };

    if (this.engineConnected) {
      try {
        await saveProfile(profile);
      } catch (e) {
        this.showToast(`Erreur création preset : ${String(e)}`);
        return false;
      }
    }

    this.backendProfiles.push(profile);
    if (strip) {
      strip.dirty = false;
      this.previewStripProfile(strip.id, profile.name);
      await this.saveStripProfileAndAssignment(strip.id);
    }
    this.showToast(`Preset "${name}" créé`);
    return true;
  }

  async deleteCurrentProfile(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    await this.deleteProfileByName(strip.appliedProfile);
  }

  async deleteProfileByName(targetName: string) {
    if (this.availablePresetNames.length <= 1) {
      this.showToast("Impossible de supprimer le dernier preset.");
      return;
    }

    const targetId = this.profileIdForName(targetName);

    if (this.engineConnected) {
      try {
        await deleteProfile(targetId);
      } catch (e) {
        this.showToast(`Erreur suppression : ${String(e)}`);
        return;
      }
    }

    this.backendProfiles = this.backendProfiles.filter((p) => p.id !== targetId);
    const fallbackName = this.availablePresetNames[0] ?? "Plat";
    for (const s of this.strips) {
      if (s.appliedProfile === targetName || s.savedProfile === targetName) {
        s.dirty = false;
        s.savedProfile = fallbackName;
        s.appliedProfile = fallbackName;
        s.eq = this.cloneProfileEqByName(fallbackName);
        if (this.engineConnected) {
          void saveAssignment(s.deviceId, this.profileIdForName(fallbackName));
        }
      }
    }
    this.eqVersion++;
    this.showToast(`Preset "${targetName}" supprimé`);
  }

  previewStripProfile(stripId: string, profileName: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    strip.appliedProfile = profileName;
    strip.dirty = false;
    strip.eq = this.cloneProfileEqByName(profileName);
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
      if (strip.isPrimary) {
        void previewProfile(strip.deviceId, this.profileIdForName(profileName));
      }
    }
  }

  async saveStripProfileAndAssignment(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    strip.savedProfile = strip.appliedProfile;
    strip.dirty = false;
    if (strip.isPrimary) {
      const dev = this.getDeviceById(strip.deviceId);
      if (dev) dev.savedProfile = strip.savedProfile;
    }

    // Met à jour le profil en mémoire et le persiste dans profiles.json + assignments.json.
    const idx = this.backendProfiles.findIndex((p) => p.name === strip.appliedProfile);
    const profileId = idx >= 0 ? this.backendProfiles[idx].id : this.profileIdForName(strip.appliedProfile);
    const updated: BackendProfile = {
      id: profileId,
      name: strip.appliedProfile,
      preamp_db: strip.eq.preamp,
      mode: this.eqMode,
      bands: strip.eq.bands.map((b) => ({
        kind: this.toBackendKind(b.kind),
        freq_hz: b.freq,
        gain_db: b.gain,
        q: b.q,
        enabled: b.enabled,
      })),
      effects: { ...(strip.eq.effects ?? defaultEffects()) },
      swap_lr: Boolean(strip.eq.swapLr),
      balance: strip.eq.balance ?? 0,
      limiter_enabled: strip.eq.limiterEnabled ?? true,
      night_mode: Boolean(strip.eq.nightMode),
    };

    if (idx >= 0) {
      this.backendProfiles[idx] = updated;
    } else {
      this.backendProfiles.push(updated);
    }

    // Met à jour les autres tranches utilisant le même profil.
    for (const s of this.strips) {
      if (s.id !== strip.id && s.appliedProfile === strip.appliedProfile) {
        s.eq = this.cloneProfileEqByName(strip.appliedProfile);
      }
    }
    this.eqVersion++;

    if (this.engineConnected) {
      try {
        await saveProfile(updated);
        await setStripProfile(strip.id, updated);
        if (strip.isPrimary) {
          await saveAssignment(strip.deviceId, updated.id);
        }
        this.pushActiveOutputsToBackend();
      void this.refreshAudioHealth();
      } catch (e) {
        this.showToast(`Erreur sauvegarde profil : ${String(e)}`);
        return;
      }
    }
    this.showToast(`Profil "${strip.savedProfile}" sauvegardé pour ${this.getStripTitle(strip)}`);
  }

  saveStripAssignment(stripId: string) {
    void this.saveStripProfileAndAssignment(stripId);
  }

  async cancelStripPreview(stripId: string) {
    const strip = this.getStripById(stripId);
    if (!strip) return;
    if (strip.dirty) {
      await this.restoreSavedProfileInEngine(strip.appliedProfile);
    }
    strip.dirty = false;
    strip.appliedProfile = strip.savedProfile;
    strip.eq = this.cloneProfileEqByName(strip.savedProfile);
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
      if (strip.isPrimary) {
        void cancelPreview(strip.deviceId);
      }
    }
  }

  removeStrip(stripId: string) {
    const strip = this.getStripById(stripId);
    const primaryStrip = this.strips.find((s) => s.isPrimary);
    if (!strip || strip.isPrimary) return;
    const title = this.getStripTitle(strip);
    this.strips = this.strips.filter((s) => s.id !== stripId);
    for (const a of this.apps) {
      if (a.stripId === stripId && primaryStrip) a.stripId = primaryStrip.id;
    }
    if (this.selectedStripId === stripId && primaryStrip) {
      this.selectedStripId = primaryStrip.id;
    }
    this.pushActiveOutputsToBackend();
    this.showToast(`${title} retiré du mixeur (apps renvoyées vers Principal)`);
  }

  addStripForDevice(deviceId: string, customName = "") {
    const dev = this.getDeviceById(deviceId);
    if (!dev) return;
    const trimmed = customName.trim();
    const existingCount = this.strips.filter((s) => s.deviceId === deviceId).length;
    const usedColors = new Set(this.strips.map((s) => s.accent.toLowerCase()));
    const freshColor =
      existingCount > 0
        ? (ACCENT_PALETTE.find((c) => !usedColors.has(c.hex.toLowerCase()))?.hex ??
          ACCENT_PALETTE[this.nextStripSeq % ACCENT_PALETTE.length].hex)
        : dev.accent;

      const defaultProfile = existingCount > 0 ? "Voix" : dev.savedProfile;
    const label =
      trimmed || (existingCount > 0 ? `${dev.name.split(" ")[0]} · Canal ${existingCount + 1}` : "");

    const newStrip: MixerStrip = {
      id: "strip-" + this.nextStripSeq++,
      deviceId: dev.id,
      label,
      isPrimary: false,
      muted: false,
      volume: 80,
      accent: freshColor,
      savedProfile: defaultProfile,
      appliedProfile: defaultProfile,
      eq: this.cloneProfileEqByName(defaultProfile),
    };

    this.strips.push(newStrip);
    this.showAddOutputModal = false;
    this.pushActiveOutputsToBackend();
    this.showToast(
      existingCount > 0
        ? `Nouveau canal EQ "${this.getStripTitle(newStrip)}" ajouté sur ${dev.name}`
        : `${dev.name} activé en multi-sortie`,
    );
  }

  openEqForStrip(stripId: string) {
    this.selectedStripId = stripId;
    this.switchTab("equalizer");
  }

  reorderStrip(fromId: string, toId: string) {
    if (fromId === toId) return;
    const fromIdx = this.strips.findIndex((s) => s.id === fromId);
    const toIdx = this.strips.findIndex((s) => s.id === toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = this.strips.splice(fromIdx, 1);
    this.strips.splice(toIdx, 0, moved);
  }

  moveStripBy(stripId: string, delta: -1 | 1) {
    const idx = this.strips.findIndex((s) => s.id === stripId);
    const targetIdx = idx + delta;
    if (idx < 0 || targetIdx < 0 || targetIdx >= this.strips.length) return;
    const [moved] = this.strips.splice(idx, 1);
    this.strips.splice(targetIdx, 0, moved);
  }

  reorderDevice(fromId: string, toId: string) {
    if (fromId === toId) return;
    const fromIdx = this.devices.findIndex((x) => x.id === fromId);
    const toIdx = this.devices.findIndex((x) => x.id === toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = this.devices.splice(fromIdx, 1);
    this.devices.splice(toIdx, 0, moved);
    this.syncPrimaryStrip();
    if (this.engineConnected) {
      void setPriorityList(this.devices.map((d) => d.id));
    }
  }

  moveDeviceBy(id: string, delta: -1 | 1) {
    const idx = this.devices.findIndex((d) => d.id === id);
    const targetIdx = idx + delta;
    if (idx < 0 || targetIdx < 0 || targetIdx >= this.devices.length) return;
    const [moved] = this.devices.splice(idx, 1);
    this.devices.splice(targetIdx, 0, moved);
    this.syncPrimaryStrip();
    if (this.engineConnected) {
      void setPriorityList(this.devices.map((d) => d.id));
    }
  }

  promoteDeviceTop(id: string) {
    const idx = this.devices.findIndex((d) => d.id === id);
    if (idx <= 0) return;
    const [moved] = this.devices.splice(idx, 1);
    this.devices.unshift(moved);
    this.syncPrimaryStrip();
    if (this.engineConnected) {
      void setPriorityList(this.devices.map((d) => d.id));
    }
    this.showToast(`${moved.name} placé en priorité #1`);
  }

  forgetDevice(id: string) {
    const idx = this.devices.findIndex((d) => d.id === id);
    if (idx < 0) return;
    const [removed] = this.devices.splice(idx, 1);
    this.lastForgotten = { device: removed, index: idx };
    if (this.engineConnected) {
      void apiForgetDevice(id);
    }
    this.showToast(`"${removed.name}" oublié`, "Annuler", () => {
      if (this.lastForgotten) {
        this.devices.splice(this.lastForgotten.index, 0, this.lastForgotten.device);
        this.lastForgotten = null;
        this.syncPrimaryStrip();
        if (this.engineConnected) {
          void setPriorityList(this.devices.map((d) => d.id));
        }
      }
    });
  }

  cleanOfflineDevices() {
    const removedList = this.devices.filter((d) => !d.connected && d.savedProfile === "Plat");
    if (removedList.length === 0) {
      this.showToast("Aucun appareil débranché sans profil personnalisé à nettoyer.");
      return;
    }
    const before = this.devices.length;
    this.devices = this.devices.filter((d) => d.connected || d.savedProfile !== "Plat");
    const count = before - this.devices.length;
    this.showToast(`${count} sortie(s) débranchée(s) nettoyée(s)`);
  }

  updateBandGain(idx: number, val: number) {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    const g = Math.max(-15, Math.min(15, val));
    strip.eq.bands[idx].gain = g;
    strip.dirty = true;
    this.eqVersion++;
    const now = performance.now();
    if (this.engineConnected && now - this.lastBandSendMs >= 16) {
      this.lastBandSendMs = now;
      void setStripBand(strip.id, idx, { gain_db: g });
    }
  }

  updateBandProp<K extends keyof EqBand>(idx: number, prop: K, val: EqBand[K]) {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    strip.eq.bands[idx][prop] = val;
    if (prop === "freq") {
      strip.eq.bands.sort((a, b) => a.freq - b.freq);
    }
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      if (prop === "freq") {
        void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
      } else {
        const b = strip.eq.bands[idx];
        void setStripBand(strip.id, idx, {
          freq_hz: b.freq,
          gain_db: b.gain,
          q: b.q,
          kind: this.toBackendKind(b.kind),
          enabled: b.enabled,
        });
      }
    }
  }

  updatePreamp(val: number) {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    strip.eq.preamp = val;
    strip.dirty = true;
    this.eqVersion++;
    const now = performance.now();
    if (this.engineConnected && now - this.lastBandSendMs >= 16) {
      this.lastBandSendMs = now;
      void setStripPreamp(strip.id, val);
    }
  }

  updateEffect(key: keyof FxEffects, val: number) {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    if (!strip.eq.effects) strip.eq.effects = defaultEffects();
    const clamped = Math.max(0, Math.min(10, Math.round(val * 10) / 10));
    strip.eq.effects[key] = clamped;
    strip.dirty = true;
    this.eqVersion++;
    const now = performance.now();
    if (this.engineConnected && now - this.lastBandSendMs >= 16) {
      this.lastBandSendMs = now;
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  resetEffects() {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    strip.eq.effects = defaultEffects();
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  toggleSwapLr() {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    strip.eq.swapLr = !strip.eq.swapLr;
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  toggleStripLimiter() {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    strip.eq.limiterEnabled = !(strip.eq.limiterEnabled ?? true);
    strip.dirty = true;
    this.eqVersion++;
    if (this.engineConnected) {
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }

  updateBalance(val: number) {
    const strip = this.getSelectedStrip();
    if (!strip) return;
    const clamped = Math.max(-1, Math.min(1, Math.round(val * 100) / 100));
    strip.eq.balance = Math.abs(clamped) < 0.03 ? 0 : clamped;
    strip.dirty = true;
    this.eqVersion++;
    const now = performance.now();
    if (this.engineConnected && now - this.lastBandSendMs >= 16) {
      this.lastBandSendMs = now;
      void setStripProfile(strip.id, this.buildBackendProfileForStrip(strip));
    }
  }
}

export const aurix = new AurixStore();
