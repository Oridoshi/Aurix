<script lang="ts">
  import { onMount } from "svelte";
  import { aurix } from "../lib/stores/aurix.svelte";
  import { t } from "../lib/i18n";
  import DeviceIcon from "../lib/components/DeviceIcon.svelte";
  import MiniEqCanvas from "../lib/components/MiniEqCanvas.svelte";

  onMount(() => {
    void aurix.refreshAudioHealth();
    const timer = setInterval(() => {
      void aurix.refreshAudioHealth();
    }, 3000);
    return () => clearInterval(timer);
  });

  function formatChannels(ch: number): string {
    if (ch <= 1) return "Mono";
    if (ch === 2) return "Stéréo";
    if (ch === 6) return "5.1";
    if (ch === 8) return "7.1";
    return `${ch} ch`;
  }
</script>

<section class="home-screen">
  <div class="screen-header">
    <h1 class="font-display screen-title">{t("home.title", aurix.locale)}</h1>
    <p class="screen-sub">{t("home.subtitle", aurix.locale)}</p>
  </div>

  <div class="cards-grid">
    {#each aurix.strips as strip (strip.id)}
      {@const dev = aurix.getDeviceById(strip.deviceId)}
      {#if dev}
        {@const title = aurix.getStripTitle(strip)}
        <div class="surface-card sonar-card-active home-card" style="--device-accent: {strip.accent};">
          <div class="card-top">
            <div class="card-identity">
              <div
                class="card-icon"
                style="background: color-mix(in srgb, {strip.accent} 16%, var(--bg-surface-2)); color: {strip.accent};"
              >
                <DeviceIcon type={dev.type} />
              </div>
              <div class="card-meta">
                <div class="card-name" title={title}>{title}</div>
                <div class="card-profile">
                  {strip.label ? `${dev.name} · ` : ""}{t("home.profile", aurix.locale)} {strip.appliedProfile}
                </div>
              </div>
            </div>
            <span
              class="status-pill"
              style="background: color-mix(in srgb, {strip.accent} 20%, transparent); color: {strip.accent};"
            >
              {strip.isPrimary ? t("home.primary", aurix.locale) : t("home.active", aurix.locale)}
            </span>
          </div>

          <div class="curve-box">
            <MiniEqCanvas {strip} height={56} />
          </div>

          <div class="vol-row">
            <span class="vol-label">{t("home.vol", aurix.locale)}</span>
            <input
              type="range"
              min="0"
              max="100"
              value={strip.volume}
              class="aurix-slider"
              style="--slider-accent: {strip.accent};"
              oninput={(e) => aurix.setStripVolume(strip.id, Number(e.currentTarget.value))}
            />
            <span class="vol-value tabular">{strip.volume}%</span>
          </div>

          <div class="card-footer">
            <button
              class="edit-btn"
              style="background: {strip.accent};"
              onclick={() => aurix.openEqForStrip(strip.id)}
            >
              {t("home.editEq", aurix.locale)}
            </button>
          </div>
        </div>
      {/if}
    {/each}
  </div>

  <!-- Carte Activité audio en direct -->
  {#if aurix.audioHealth}
    {@const h = aurix.audioHealth}
    <div class="surface-card health-card">
      <div class="health-header">
        <div class="health-title-group">
          <span
            class="health-dot"
            class:active={h.mode !== "idle"}
          ></span>
          <div>
            <div class="health-title">Activité audio en direct</div>
            <div class="health-sub">
              {#if h.mode === "v2_process"}
                Mixeur par application · {Math.round(h.sample_rate_hz / 1000)} kHz {formatChannels(h.channels)}
              {:else if h.mode === "v1_cable"}
                Câble virtuel · {Math.round(h.sample_rate_hz / 1000)} kHz {formatChannels(h.channels)}
              {:else}
                Moteur en veille
              {/if}
              {#if h.active_output_name}
                · {h.active_output_name}
              {/if}
            </div>
          </div>
        </div>

        <div class="health-actions">
          <span class="health-badge" class:ok={h.mode !== "idle"}>
            {h.mode !== "idle" ? "Actif" : "En veille"}
          </span>
          <button
            type="button"
            class="health-refresh-btn"
            title="Rafraîchir l'activité audio"
            onclick={() => aurix.refreshAudioHealth()}
          >
            ↻
          </button>
        </div>
      </div>

      {#if h.captured_apps.length > 0}
        <div class="captured-grid">
          {#each h.captured_apps as app (app.exe)}
            <div class="captured-chip">
              {#if app.icon_data_url}
                <img src={app.icon_data_url} alt="" class="captured-icon" />
              {:else}
                <span class="captured-fallback">🔊</span>
              {/if}
              <span class="captured-name" title={app.exe}>{app.name}</span>
              <span class="captured-strip">{app.strip_label}</span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="health-empty">
          Aucune application audio active détectée pour le moment. Lance une musique, un appel ou un jeu pour la voir apparaître ici.
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .home-screen {
    max-width: 1152px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .screen-title {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  .screen-sub {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 16px;
  }

  .home-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .card-identity {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .card-icon {
    width: 36px;
    height: 36px;
    border-radius: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .card-meta {
    min-width: 0;
  }

  .card-name {
    font-size: 14px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card-profile {
    font-size: 11px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status-pill {
    font-size: 10px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .curve-box {
    border-radius: 12px;
    padding: 8px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .vol-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .vol-label {
    font-size: 12px;
    width: 32px;
    color: var(--text-secondary);
  }

  .vol-value {
    font-size: 12px;
    font-weight: 700;
    width: 36px;
    text-align: right;
  }

  .card-footer {
    display: flex;
    justify-content: flex-end;
    padding-top: 4px;
  }

  .edit-btn {
    padding: 6px 14px;
    border-radius: 8px;
    border: none;
    font-size: 12px;
    font-weight: 600;
    color: #ffffff;
  }
  .edit-btn:hover {
    opacity: 0.92;
  }

  .health-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .health-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .health-title-group {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .health-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--text-muted);
    flex-shrink: 0;
  }
  .health-dot.active {
    background: #00e676;
    box-shadow: 0 0 8px rgba(0, 230, 118, 0.5);
  }

  .health-title {
    font-size: 13px;
    font-weight: 700;
  }

  .health-sub {
    font-size: 11px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .health-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .health-badge {
    font-size: 10px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-surface-2);
    color: var(--text-muted);
  }
  .health-badge.ok {
    background: rgba(0, 230, 118, 0.14);
    color: #00e676;
  }

  .health-refresh-btn {
    width: 26px;
    height: 26px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-secondary);
    font-size: 13px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .health-refresh-btn:hover {
    color: var(--text-primary);
    border-color: var(--text-muted);
  }

  .captured-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .captured-chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 10px;
    border-radius: 999px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    font-size: 11.5px;
    max-width: 260px;
  }

  .captured-icon {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    flex-shrink: 0;
    object-fit: contain;
  }

  .captured-fallback {
    font-size: 12px;
    line-height: 1;
  }

  .captured-name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .captured-strip {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-surface-2);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .health-empty {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 6px 2px;
  }
</style>
