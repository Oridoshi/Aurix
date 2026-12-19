<script lang="ts">
  import { onMount } from "svelte";
  import appIcon from "../../../src-tauri/icons/icon.png";
  import { applyAppearanceToDocument } from "../stores/aurix.svelte";
  import {
    getBypass,
    getMixerChannels,
    getSettings,
    listOutputs,
    listProfiles,
    openMainWindow,
    saveAssignment,
    setBypass,
    setMixerChannels,
    setPriorityList,
    type BackendProfile,
    type MixerChannelPayload,
    type OutputStatus,
  } from "../api";

  let bypassed = $state(false);
  let channels = $state<MixerChannelPayload[]>([]);
  let profiles = $state<BackendProfile[]>([]);
  let primaryOutput = $state<OutputStatus | null>(null);
  let connectedOutputs = $state<OutputStatus[]>([]);
  let connectedDeviceIds = $state<Set<string>>(new Set());
  let loading = $state(true);

  onMount(() => {
    void loadAll();
  });

  async function loadAll() {
    try {
      const [b, chs, profs, outs, settings] = await Promise.all([
        getBypass(),
        getMixerChannels(),
        listProfiles(),
        listOutputs(),
        getSettings().catch(() => null),
      ]);
      if (settings) {
        applyAppearanceToDocument({
          themePreset: settings.theme_preset || (settings.theme === "light" ? "light" : "dark"),
          globalAccent: settings.global_accent || "#FF5E1A",
          customBg: settings.custom_bg || "#0f1218",
          customSurface: settings.custom_surface || "#171b24",
          uiScalePercent: 100,
          compactMode: false,
        });
      }
      bypassed = b;
      channels = chs;
      profiles = profs;
      primaryOutput = outs.find((o) => o.is_primary) ?? outs[0] ?? null;
      connectedOutputs = outs.filter((o) => o.info.is_connected);
      connectedDeviceIds = new Set(connectedOutputs.map((o) => o.info.id));
    } finally {
      loading = false;
    }
  }

  async function switchPrimaryOutput(deviceId: string) {
    const rest = connectedOutputs
      .map((o) => o.info.id)
      .filter((id) => id !== deviceId);
    await setPriorityList([deviceId, ...rest]);
    await loadAll();
  }

  async function toggleBypass() {
    bypassed = !bypassed;
    await setBypass(bypassed);
  }

  async function changePreset(profileId: string) {
    if (!primaryOutput) return;
    await saveAssignment(primaryOutput.info.id, profileId);
    channels = channels.map((c) => (c.is_primary ? { ...c, profile_id: profileId } : c));
    await setMixerChannels(channels);
  }

  async function setChannelVol(id: string, pct: number) {
    channels = channels.map((c) =>
      c.id === id ? { ...c, volume: pct / 100, muted: pct === 0 ? true : false } : c,
    );
    await setMixerChannels(channels);
  }

  async function toggleChannelMute(id: string) {
    channels = channels.map((c) => (c.id === id ? { ...c, muted: !c.muted } : c));
    await setMixerChannels(channels);
  }

  const primaryChannel = $derived(channels.find((c) => c.is_primary) ?? channels[0] ?? null);
  const visibleChannels = $derived(
    channels.filter((c) => c.is_primary || connectedDeviceIds.has(c.device_id)),
  );
</script>

<div class="tray-pop">
  <div class="pop-head">
    <div class="pop-brand">
      <img src={appIcon} alt="Aurix" class="pop-logo" />
      <span class="font-display pop-title">Aurix</span>
    </div>
    <div class="pop-actions">
      <button
        type="button"
        class="pop-pill"
        class:bypass-on={bypassed}
        onclick={toggleBypass}
      >
        {bypassed ? "Bypass ON" : "Actif"}
      </button>
      <button type="button" class="pop-open" onclick={() => void openMainWindow()}>
        Ouvrir ↗
      </button>
    </div>
  </div>

  {#if loading}
    <div class="pop-empty">Chargement…</div>
  {:else}
    <!-- Sélecteur de sortie rapide -->
    {#if primaryOutput && connectedOutputs.length > 1}
      <div class="pop-section">
        <span class="pop-label">Sortie active</span>
        <select
          class="pop-select"
          value={primaryOutput.info.id}
          onchange={(e) => void switchPrimaryOutput(e.currentTarget.value)}
        >
          {#each connectedOutputs as out (out.info.id)}
            <option value={out.info.id}>{out.info.name}</option>
          {/each}
        </select>
      </div>
    {/if}

    <!-- Sélecteur de preset rapide -->
    {#if primaryChannel && profiles.length > 0}
      <div class="pop-section">
        <span class="pop-label">Preset actif</span>
        <select
          class="pop-select"
          value={primaryChannel.profile_id}
          onchange={(e) => void changePreset(e.currentTarget.value)}
        >
          {#each profiles as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </div>
    {/if}

    <!-- Sliders des canaux -->
    <div class="pop-channels">
      {#each visibleChannels as ch (ch.id)}
        <div class="pop-ch">
          <div class="pop-ch-top">
            <span class="pop-ch-name" title={ch.label}>
              {ch.is_primary ? (primaryOutput?.info.name ?? ch.label) : ch.label}
            </span>
            <span class="pop-ch-val tabular">
              {ch.muted ? "Muet" : `${Math.round(ch.volume * 100)}%`}
            </span>
          </div>
          <div class="pop-ch-row">
            <button
              type="button"
              class="pop-mute"
              class:muted={ch.muted}
              title={ch.muted ? "Réactiver le son" : "Couper le son"}
              onclick={() => void toggleChannelMute(ch.id)}
            >
              {ch.muted ? "🔇" : "🔊"}
            </button>
            <input
              type="range"
              min="0"
              max="100"
              value={Math.round(ch.volume * 100)}
              class="aurix-slider"
              style="--slider-accent: var(--accent-global);"
              oninput={(e) => void setChannelVol(ch.id, Number(e.currentTarget.value))}
            />
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tray-pop {
    height: 100vh;
    width: 100vw;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    background: var(--bg-surface);
    color: var(--text-primary);
    border: 1px solid var(--border-strong);
    box-sizing: border-box;
    overflow-y: auto;
  }

  .pop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pop-brand {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pop-logo {
    width: 22px;
    height: 22px;
    border-radius: 6px;
  }

  .pop-title {
    font-size: 14px;
    font-weight: 700;
  }

  .pop-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .pop-pill {
    padding: 4px 9px;
    border-radius: 999px;
    border: 1px solid rgba(0, 230, 118, 0.35);
    background: rgba(0, 230, 118, 0.14);
    color: #00e676;
    font-size: 10.5px;
    font-weight: 700;
  }
  .pop-pill.bypass-on {
    border-color: rgba(245, 158, 11, 0.45);
    background: rgba(245, 158, 11, 0.16);
    color: #fbbf24;
  }

  .pop-open {
    padding: 4px 9px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 600;
  }
  .pop-open:hover {
    border-color: var(--accent-global);
  }

  .pop-section {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .pop-label {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .pop-select {
    width: 100%;
    padding: 7px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    color: var(--text-primary);
    font-size: 12px;
    outline: none;
  }

  .pop-channels {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .pop-ch {
    padding: 9px 10px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pop-ch-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pop-ch-name {
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pop-ch-val {
    font-size: 11px;
    font-weight: 700;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .pop-ch-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pop-mute {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    font-size: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .pop-mute.muted {
    border-color: rgba(239, 68, 68, 0.5);
    background: rgba(239, 68, 68, 0.16);
  }

  .pop-empty {
    font-size: 12px;
    color: var(--text-muted);
    text-align: center;
    padding: 24px 0;
  }
</style>
