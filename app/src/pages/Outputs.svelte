<script lang="ts">
  import { aurix } from "../lib/stores/aurix.svelte";
  import { t } from "../lib/i18n";
  import DeviceIcon from "../lib/components/DeviceIcon.svelte";
  import MiniEqCanvas from "../lib/components/MiniEqCanvas.svelte";
  import PriorityList from "../lib/components/PriorityList.svelte";

  let draggedAppId = $state<string | null>(null);
  let dropTargetStripId = $state<string | null>(null);
  let draggedStripId = $state<string | null>(null);
  let dropTargetColId = $state<string | null>(null);

  const multiPhysicalMode = $derived(new Set(aurix.strips.map((s) => s.deviceId)).size > 1);
  const connectedCount = $derived(aurix.devices.filter((d) => d.connected).length);

  function vuPercent(stripId: string, deviceId: string, muted: boolean): number {
    if (muted) return 0;
    const raw = aurix.liveLevels[stripId] ?? aurix.liveLevels[deviceId] ?? 0;
    if (raw <= 0.002) return 0;
    // Échelle RMS musicale (-42 dB -> 0 %, -2 dB -> 100 %) : suit naturellement le rythme sans coller au plafond.
    const db = 20 * Math.log10(Math.min(1, raw));
    return Math.max(0, Math.min(100, Math.round(((db + 42) / 40) * 100)));
  }
</script>

<section class="outputs-screen">
  <div class="outputs-header">
    <div>
      <h1 class="font-display screen-title">{t("outputs.title", aurix.locale)}</h1>
      <p class="screen-sub">{t("outputs.subtitle", aurix.locale)}</p>
    </div>
    <button
      class="toggle-prio-btn"
      onclick={() => aurix.togglePriorityPanel()}
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <line x1="8" y1="6" x2="21" y2="6" />
        <line x1="8" y1="12" x2="21" y2="12" />
        <line x1="8" y1="18" x2="21" y2="18" />
        <line x1="3" y1="6" x2="3.01" y2="6" />
        <line x1="3" y1="12" x2="3.01" y2="12" />
        <line x1="3" y1="18" x2="3.01" y2="18" />
      </svg>
      <span>
        {aurix.showPriorityPanel
          ? t("outputs.hidePriority", aurix.locale)
          : t("outputs.showPriority", aurix.locale)}
      </span>
    </button>
  </div>

  <div class="outputs-body">
    <div class="sonar-rack">
      {#each aurix.strips as strip, stripIdx (strip.id)}
        {@const dev = aurix.getDeviceById(strip.deviceId)}
        {#if dev && (strip.isPrimary || dev.connected)}
          {@const isPreview = Boolean(strip.dirty) || strip.appliedProfile !== strip.savedProfile}
          {@const stripApps = aurix.apps.filter((a) => a.stripId === strip.id)}
          {@const isSharedOutput = aurix.strips.filter((s) => s.deviceId === strip.deviceId && (s.isPrimary || aurix.getDeviceById(s.deviceId)?.connected)).length > 1}
          {@const title = aurix.getStripTitle(strip)}

          <div
            class="sonar-strip surface-card sonar-card-active"
            class:strip-dragging={draggedStripId === strip.id}
            class:strip-drag-over={dropTargetColId === strip.id}
            style="--device-accent: {strip.accent};"
            role="group"
            ondragover={(e) => {
              if (!draggedStripId || draggedStripId === strip.id) return;
              e.preventDefault();
              dropTargetColId = strip.id;
            }}
            ondragleave={(e) => {
              if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                if (dropTargetColId === strip.id) dropTargetColId = null;
              }
            }}
            ondrop={(e) => {
              if (!draggedStripId || draggedStripId === strip.id) return;
              e.preventDefault();
              aurix.reorderStrip(draggedStripId, strip.id);
              draggedStripId = null;
              dropTargetColId = null;
            }}
          >
            <div class="accent-bar" style="background: {strip.accent};"></div>

            <div class="strip-content">
              <!-- Poignée de déplacement de la colonne (glisser-déposer + flèches ← / →) -->
              <div
                class="strip-drag-bar"
                draggable="true"
                role="button"
                tabindex="0"
                title="Glisser pour déplacer cette colonne"
                ondragstart={(e) => {
                  draggedStripId = strip.id;
                  if (e.dataTransfer) {
                    e.dataTransfer.effectAllowed = "move";
                    e.dataTransfer.setData("text/plain", strip.id);
                  }
                }}
                ondragend={() => {
                  draggedStripId = null;
                  dropTargetColId = null;
                }}
              >
                <span class="strip-grip font-mono">⋮⋮</span>
                <div class="strip-move-btns">
                  {#if stripIdx > 0}
                    <button
                      type="button"
                      class="strip-move-btn"
                      title="Déplacer à gauche"
                      onmousedown={(e) => e.stopPropagation()}
                      onclick={() => aurix.moveStripBy(strip.id, -1)}
                    >
                      ←
                    </button>
                  {/if}
                  {#if stripIdx < aurix.strips.length - 1}
                    <button
                      type="button"
                      class="strip-move-btn"
                      title="Déplacer à droite"
                      onmousedown={(e) => e.stopPropagation()}
                      onclick={() => aurix.moveStripBy(strip.id, 1)}
                    >
                      →
                    </button>
                  {/if}
                </div>
              </div>

              <!-- En-tête de la tranche -->
              <div class="strip-head">
                <div class="strip-identity">
                  <div
                    class="strip-icon"
                    style="background: color-mix(in srgb, {strip.accent} 16%, var(--bg-surface-2)); color: {strip.accent};"
                  >
                    <DeviceIcon type={dev.type} />
                  </div>
                  <div class="strip-titles">
                    <div class="strip-name" title={title}>{title}</div>
                    <div class="strip-meta">
                      <span class="strip-sub" title={dev.name}>
                        {strip.label ? `→ ${dev.name}` : dev.channels}
                      </span>
                      <button
                        class="accent-dot-btn"
                        title={t("outputs.cycleAccent", aurix.locale)}
                        style="background: {strip.accent};"
                        onclick={() => aurix.cycleStripAccent(strip.id)}
                      ></button>
                    </div>
                  </div>
                </div>

                <div class="strip-head-right">
                  {#if strip.isPrimary}
                    <span
                      class="primary-badge"
                      style="background: color-mix(in srgb, {strip.accent} 20%, transparent); color: {strip.accent};"
                    >
                      {t("outputs.primary", aurix.locale)}
                    </span>
                  {:else}
                    {#if isSharedOutput}
                      <span
                        class="channel-badge"
                        style="background: color-mix(in srgb, {strip.accent} 16%, transparent); color: {strip.accent};"
                      >
                        {t("outputs.channel", aurix.locale)}
                      </span>
                    {/if}
                    <button
                      class="remove-strip-btn"
                      title={t("outputs.removeStrip", aurix.locale)}
                      onclick={() => aurix.removeStrip(strip.id)}
                    >
                      ✕
                    </button>
                  {/if}
                </div>
              </div>

              <!-- Fader vertical + Vumètre + Mute -->
              <div class="fader-box">
                <div class="vol-readout tabular">
                  {strip.muted ? t("outputs.muted", aurix.locale) : `${strip.volume}%`}
                </div>
                <div class="fader-row">
                  <div class="sonar-fader-wrap">
                    <input
                      type="range"
                      min="0"
                      max="100"
                      value={strip.volume}
                      class="aurix-vslider"
                      style="--slider-accent: {strip.muted ? 'var(--text-muted)' : strip.accent};"
                      oninput={(e) => aurix.setStripVolume(strip.id, Number(e.currentTarget.value))}
                    />
                  </div>
                  <div class="vu-track">
                    <div
                      class="vu-bar"
                      style="height: {vuPercent(strip.id, strip.deviceId, strip.muted)}%; background: linear-gradient(to top, {strip.accent}, #00E676);"
                    ></div>
                  </div>
                </div>
                <button
                  class="mute-btn"
                  class:is-muted={strip.muted}
                  onclick={() => aurix.toggleMute(strip.id)}
                >
                  {strip.muted
                    ? `🔇 ${t("outputs.muteBtn", aurix.locale)}`
                    : `🔊 ${t("outputs.soundBtn", aurix.locale)}`}
                </button>
              </div>

              <!-- Profil EQ & Aperçu + Mini-courbe EQ juste en dessous -->
              <div class="profile-block">
                <div class="block-label">{t("outputs.eqProfilePreview", aurix.locale)}</div>
                <select
                  class="profile-select"
                  value={strip.appliedProfile}
                  onchange={(e) => aurix.requestSwitchPreset(strip.id, e.currentTarget.value)}
                >
                  {#each aurix.availablePresetNames as pName}
                    <option value={pName}>
                      {pName}{pName === strip.savedProfile ? ` ${t("outputs.savedSuffix", aurix.locale)}` : ""}
                    </option>
                  {/each}
                </select>

                <!-- Mini-courbe EQ cliquable juste sous le profil -->
                <button
                  type="button"
                  class="mini-eq-box"
                  title={t("outputs.openEq", aurix.locale)}
                  onclick={() => aurix.openEqForStrip(strip.id)}
                >
                  <div class="mini-eq-header">
                    <span class="mini-eq-label">EQ · {strip.appliedProfile}</span>
                    <span class="mini-eq-edit" style="color: {strip.accent};">
                      {t("outputs.editArrow", aurix.locale)}
                    </span>
                  </div>
                  <MiniEqCanvas {strip} height={48} />
                </button>

                {#if isPreview}
                  <div class="preview-banner">
                    <div class="preview-title">{t("outputs.unsavedPreview", aurix.locale)}</div>
                    <div class="preview-actions">
                      <button class="preview-save" onclick={() => aurix.saveStripAssignment(strip.id)}>
                        {t("outputs.save", aurix.locale)}
                      </button>
                      <button class="preview-cancel" onclick={() => aurix.cancelStripPreview(strip.id)}>
                        {t("outputs.cancel", aurix.locale)}
                      </button>
                    </div>
                  </div>
                {/if}
              </div>

              <!-- Délai de synchro (uniquement si >= 2 sorties physiques actives) -->
              {#if multiPhysicalMode}
                <div class="delay-box">
                  <div class="delay-header">
                    <span>{t("outputs.syncDelay", aurix.locale)}</span>
                    <span class="tabular delay-val" style="color: {strip.accent};">{dev.delayMs} ms</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="250"
                    step="5"
                    value={dev.delayMs}
                    class="aurix-slider"
                    style="--slider-accent: {strip.accent};"
                    oninput={(e) => aurix.setDeviceDelay(dev.id, Number(e.currentTarget.value))}
                  />
                </div>
              {/if}

              <!-- Ducking automatique (uniquement sur les canaux secondaires, ex. Discord / Chat) -->
              {#if !strip.isPrimary}
                <div class="ducking-box" class:ducking-on={strip.duckingEnabled}>
                  <button
                    type="button"
                    class="ducking-toggle"
                    title="Baisse automatiquement le volume des autres canaux (musique / jeu) quand ce canal parle"
                    onclick={() => aurix.toggleStripDucking(strip.id)}
                  >
                    <span class="ducking-label">Ducking auto</span>
                    <span class="ducking-pill" class:active={strip.duckingEnabled}>
                      {strip.duckingEnabled ? "ON" : "OFF"}
                    </span>
                  </button>
                  {#if strip.duckingEnabled}
                    <div class="ducking-levels">
                      {#each [0.3, 0.5, 0.7] as amt}
                        <button
                          type="button"
                          class="duck-amt-btn tabular"
                          class:active={Math.abs((strip.duckingAmount ?? 0.5) - amt) < 0.05}
                          onclick={() => aurix.setStripDuckingAmount(strip.id, amt)}
                        >
                          -{Math.round(amt * 100)}%
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}

              <!-- Zone Applications (Drag & Drop entre tranches) -->
              <div
                class="apps-dropzone"
                class:drop-active={dropTargetStripId === strip.id}
                role="list"
                ondragover={(e) => {
                  const hasPanelApp = e.dataTransfer?.types.includes("application/x-aurix-app");
                  if (!draggedAppId && !hasPanelApp) return;
                  e.preventDefault();
                  dropTargetStripId = strip.id;
                }}
                ondragleave={() => {
                  if (dropTargetStripId === strip.id) dropTargetStripId = null;
                }}
                ondrop={(e) => {
                  e.preventDefault();
                  dropTargetStripId = null;
                  const panelAppJson = e.dataTransfer?.getData("application/x-aurix-app");
                  if (panelAppJson) {
                    try {
                      aurix.addAppToStrip(JSON.parse(panelAppJson), strip.id);
                    } catch {
                      // ignore
                    }
                    return;
                  }
                  if (draggedAppId) {
                    aurix.moveAppToStrip(draggedAppId, strip.id);
                    draggedAppId = null;
                  }
                }}
              >
                <div class="apps-header">
                  <span class="apps-title">{t("outputs.apps", aurix.locale)} ({stripApps.length})</span>
                  <button
                    type="button"
                    class="add-app-btn"
                    title="Ajouter une application audio Windows"
                    onclick={() => aurix.openAddAppModal(strip.id)}
                  >
                    + Ajouter
                  </button>
                </div>

                <div class="apps-list">
                  {#if stripApps.length === 0}
                    <div class="apps-empty">Cliquez sur « + Ajouter » ou déposez une app</div>
                  {:else}
                    {#each stripApps as app (app.id)}
                      <div
                        class="app-item"
                        class:app-dragging={draggedAppId === app.id}
                        role="listitem"
                      >
                        <div
                          class="app-row app-drag-handle"
                          draggable="true"
                          role="button"
                          tabindex="0"
                          title="Glisser cette barre pour déplacer l'app vers une autre colonne"
                          ondragstart={(e) => {
                            draggedAppId = app.id;
                            if (e.dataTransfer) {
                              e.dataTransfer.effectAllowed = "move";
                              e.dataTransfer.setData("text/plain", app.id);
                            }
                          }}
                          ondragend={() => {
                            draggedAppId = null;
                            dropTargetStripId = null;
                          }}
                        >
                          <div class="app-id">
                            <span class="app-grip font-mono">⋮⋮</span>
                            {#if app.iconUrl}
                              <img src={app.iconUrl} alt="" class="app-real-icon" />
                            {:else}
                              <span>{app.icon}</span>
                            {/if}
                            <span class="app-name">{app.name}</span>
                          </div>
                          <div class="app-right">
                            <span class="app-vol tabular">{app.volume}%</span>
                            <button
                              type="button"
                              class="remove-app-btn"
                              title="Retirer cette application"
                              onmousedown={(e) => e.stopPropagation()}
                              onclick={() => aurix.removeAppFromStrip(app.id)}
                            >
                              ✕
                            </button>
                          </div>
                        </div>
                        <input
                          type="range"
                          min="0"
                          max="100"
                          value={app.volume}
                          draggable="false"
                          class="aurix-slider"
                          style="--slider-accent: {app.color};"
                          ondragstart={(e) => e.preventDefault()}
                          oninput={(e) => aurix.setAppVolume(app.id, Number(e.currentTarget.value))}
                        />
                      </div>
                    {/each}
                  {/if}
                </div>
              </div>
            </div>
          </div>
        {/if}
      {/each}

      <!-- Carte "+ Ajouter une sortie / canal" -->
      <button class="add-strip-card" onclick={() => (aurix.showAddOutputModal = true)}>
        <div class="add-plus">+</div>
        <div class="add-title">
          {t("outputs.addCardTitle", aurix.locale)}<br />{t("outputs.addCardTitle2", aurix.locale)}
        </div>
        <div class="add-sub">{connectedCount} {t("outputs.availableOutputs", aurix.locale)}</div>
      </button>
    </div>

    {#if aurix.showPriorityPanel}
      <PriorityList />
    {/if}
  </div>
</section>

<style>
  .outputs-screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .outputs-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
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

  .toggle-prio-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-primary);
  }
  .toggle-prio-btn:hover {
    border-color: var(--border-strong);
  }

  .outputs-body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 16px;
  }

  .sonar-rack {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: stretch;
    gap: 14px;
    overflow-x: auto;
    padding-bottom: 8px;
    padding-right: 4px;
  }

  .sonar-strip {
    width: 264px;
    min-width: 264px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    transition: opacity 0.15s ease, transform 0.15s ease, border-color 0.15s ease;
  }

  .sonar-strip.strip-dragging {
    opacity: 0.42;
    transform: scale(0.98);
  }

  .sonar-strip.strip-drag-over {
    border-color: var(--accent-global) !important;
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent-global) 45%, transparent);
  }

  .strip-drag-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -6px -4px -4px;
    padding: 2px 4px;
    border-radius: 6px;
    cursor: grab;
    color: var(--text-muted);
    transition: background-color 0.12s ease;
  }
  .strip-drag-bar:hover {
    background: var(--bg-surface-2);
    color: var(--text-secondary);
  }
  .strip-drag-bar:active {
    cursor: grabbing;
  }

  .strip-grip {
    font-size: 11px;
    letter-spacing: 1px;
  }

  .strip-move-btns {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    transition: opacity 0.12s ease;
  }
  .sonar-strip:hover .strip-move-btns {
    opacity: 1;
  }

  .strip-move-btn {
    width: 20px;
    height: 18px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .strip-move-btn:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-primary);
  }

  .accent-bar {
    height: 6px;
    width: 100%;
    flex-shrink: 0;
  }

  .strip-content {
    padding: 14px;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
  }

  .strip-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .strip-identity {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .strip-icon {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .strip-titles {
    min-width: 0;
  }

  .strip-name {
    font-size: 12px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .strip-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
  }

  .strip-sub {
    font-size: 10px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .accent-dot-btn {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.25);
    padding: 0;
    flex-shrink: 0;
  }

  .primary-badge {
    font-size: 9px;
    font-weight: 800;
    letter-spacing: 0.05em;
    padding: 2px 8px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .strip-head-right {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .channel-badge {
    font-size: 9px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
  }

  .remove-strip-btn {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .remove-strip-btn:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .mini-eq-box {
    width: 100%;
    text-align: left;
    border-radius: 12px;
    padding: 8px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }
  .mini-eq-box:hover {
    border-color: var(--border-strong);
  }

  .mini-eq-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10px;
    margin-bottom: 4px;
    padding: 0 2px;
  }

  .mini-eq-label {
    font-weight: 600;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mini-eq-edit {
    opacity: 0.75;
    flex-shrink: 0;
  }
  .mini-eq-box:hover .mini-eq-edit {
    opacity: 1;
  }

  .fader-box {
    border-radius: 12px;
    padding: 12px;
    background: var(--bg-surface-2);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .vol-readout {
    font-size: 12px;
    font-weight: 700;
  }

  .fader-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }

  .vu-track {
    width: 10px;
    height: 118px;
    border-radius: 999px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .vu-bar {
    width: 100%;
    border-radius: 999px;
    transition: height 75ms linear;
  }

  .mute-btn {
    width: 100%;
    padding: 4px 8px;
    border-radius: 8px;
    font-size: 11px;
    font-weight: 600;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-secondary);
  }
  .mute-btn.is-muted {
    background: rgba(239, 68, 68, 0.18);
    border-color: #ef4444;
    color: #ef4444;
  }

  .profile-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .block-label {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-muted);
  }

  .profile-select {
    width: 100%;
    padding: 6px 10px;
    border-radius: 8px;
    font-size: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    outline: none;
    cursor: pointer;
  }

  .preview-banner {
    border-radius: 8px;
    padding: 8px;
    background: rgba(255, 179, 0, 0.08);
    border: 1px solid rgba(255, 179, 0, 0.35);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .preview-title {
    font-size: 10px;
    font-weight: 600;
    color: var(--status-warn);
  }

  .preview-actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .preview-save {
    padding: 5px;
    border-radius: 6px;
    border: none;
    font-size: 10px;
    font-weight: 700;
    background: var(--status-warn);
    color: #000000;
  }

  .preview-cancel {
    padding: 5px;
    border-radius: 6px;
    font-size: 10px;
    font-weight: 600;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .delay-box {
    border-radius: 8px;
    padding: 10px;
    background: var(--bg-surface-2);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .delay-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10px;
    color: var(--text-secondary);
  }

  .delay-val {
    font-weight: 700;
  }

  .apps-dropzone {
    flex: 1;
    min-height: 104px;
    border-radius: 12px;
    padding: 8px;
    background: var(--bg-app);
    border: 1px dashed var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: background-color 0.15s ease, border-color 0.15s ease, box-shadow 0.15s ease;
  }

  .apps-dropzone.drop-active {
    border-color: var(--device-accent) !important;
    background: color-mix(in srgb, var(--device-accent) 14%, var(--bg-surface-2)) !important;
    box-shadow: inset 0 0 12px color-mix(in srgb, var(--device-accent) 25%, transparent);
  }

  .apps-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 0 4px;
  }

  .apps-title {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-muted);
  }

  .add-app-btn {
    padding: 2px 7px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    font-size: 10px;
    font-weight: 600;
  }
  .add-app-btn:hover {
    border-color: var(--accent-global);
    color: var(--accent-global);
  }

  .app-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .remove-app-btn {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .remove-app-btn:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .apps-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .apps-empty {
    font-size: 11px;
    text-align: center;
    padding: 16px 0;
    font-style: italic;
    color: var(--text-muted);
  }

  .app-item {
    border-radius: 8px;
    padding: 8px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .app-item.app-dragging {
    opacity: 0.4;
  }

  .app-drag-handle {
    cursor: grab;
  }
  .app-drag-handle:active {
    cursor: grabbing;
  }

  .app-grip {
    font-size: 10px;
    color: var(--text-muted);
  }

  .app-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }

  .app-id {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .app-name {
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .app-vol {
    font-size: 10px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .add-strip-card {
    width: 176px;
    min-width: 176px;
    flex-shrink: 0;
    border-radius: 16px;
    border: 2px dashed var(--border-strong);
    background: color-mix(in srgb, var(--bg-surface) 45%, transparent);
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 16px;
    transition: opacity 0.15s ease, border-color 0.15s ease;
  }
  .add-strip-card:hover {
    opacity: 0.92;
    border-color: var(--accent-global);
  }

  .add-plus {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 20px;
    font-weight: 700;
    background: var(--bg-surface-2);
    color: var(--accent-global);
  }

  .add-title {
    font-size: 12px;
    font-weight: 700;
    text-align: center;
    color: var(--text-primary);
  }

  .add-sub {
    font-size: 11px;
    text-align: center;
    color: var(--text-muted);
  }

  .app-real-icon {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    flex-shrink: 0;
    object-fit: contain;
  }

  .ducking-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 7px 9px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    transition: border-color 140ms ease;
  }
  .ducking-box.ducking-on {
    border-color: color-mix(in srgb, var(--device-accent) 45%, var(--border-subtle));
  }

  .ducking-toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    border: none;
    background: transparent;
    padding: 0;
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
  }
  .ducking-toggle:hover {
    color: var(--text-primary);
  }

  .ducking-pill {
    font-size: 9px;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--bg-surface-2);
    color: var(--text-muted);
  }
  .ducking-pill.active {
    background: color-mix(in srgb, var(--device-accent) 22%, transparent);
    color: var(--device-accent);
  }

  .ducking-levels {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }

  .duck-amt-btn {
    padding: 3px 0;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: 600;
  }
  .duck-amt-btn:hover {
    border-color: var(--text-muted);
    color: var(--text-primary);
  }
  .duck-amt-btn.active {
    border-color: var(--device-accent);
    background: color-mix(in srgb, var(--device-accent) 18%, transparent);
    color: var(--device-accent);
  }
</style>
