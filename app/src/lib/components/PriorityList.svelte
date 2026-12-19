<script lang="ts">
  import { aurix, type UiDevice } from "../stores/aurix.svelte";
  import { t } from "../i18n";
  import DeviceIcon from "./DeviceIcon.svelte";

  let draggedId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);

  const primary = $derived(aurix.getPrimaryDevice());

  const filtered = $derived.by(() => {
    const q = aurix.prioSearch.trim().toLowerCase();
    return aurix.devices
      .map((d, realIdx) => ({ d, realIdx }))
      .filter(({ d }) => (!aurix.hideOffline || d.connected) && (!q || d.name.toLowerCase().includes(q)));
  });

  function statusText(d: UiDevice, isPrimary: boolean): string {
    const stripCount = aurix.strips.filter((s) => s.deviceId === d.id).length;
    if (isPrimary) {
      return stripCount > 1
        ? `Principal · ${stripCount} canaux`
        : t("priority.activePrimary", aurix.locale);
    }
    if (d.connected) {
      if (stripCount > 1) return `${stripCount} canaux actifs`;
      if (stripCount === 1) return t("priority.multiOutput", aurix.locale);
      return t("priority.ready", aurix.locale);
    }
    return t("priority.offline", aurix.locale);
  }
</script>

<aside class="priority-panel surface-card">
  <div class="panel-header">
    <div class="panel-title-group">
      <h2 class="font-display panel-title">{t("priority.title", aurix.locale)}</h2>
      <span class="count-badge tabular">{aurix.devices.length}</span>
    </div>
    <button
      class="clean-btn"
      title={t("priority.cleanTitle", aurix.locale)}
      onclick={() => aurix.cleanOfflineDevices()}
    >
      {t("priority.clean", aurix.locale)}
    </button>
  </div>

  <div class="panel-controls">
    <div class="search-wrap">
      <svg class="search-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="11" cy="11" r="8" />
        <line x1="21" y1="21" x2="16.65" y2="16.65" />
      </svg>
      <input
        type="text"
        bind:value={aurix.prioSearch}
        placeholder={t("priority.searchPlaceholder", aurix.locale)}
        class="search-input"
      />
    </div>

    <button
      type="button"
      class="hide-offline-row"
      onclick={() => aurix.toggleHideOffline()}
    >
      <span>{t("priority.hideOffline", aurix.locale)}</span>
      <span
        role="switch"
        aria-checked={aurix.hideOffline}
        class="toggle-switch"
        class:on={aurix.hideOffline}
      ></span>
    </button>
  </div>

  <div class="priority-list">
    {#if filtered.length === 0}
      <div class="empty-msg">{t("priority.empty", aurix.locale)}</div>
    {:else}
      {#each filtered as { d, realIdx } (d.id)}
        {@const isPrimary = primary?.id === d.id}
        <div
          class="priority-item"
          class:is-primary={isPrimary}
          class:offline={!d.connected}
          class:dragging={draggedId === d.id}
          class:drag-over={dragOverId === d.id}
          style="border-color: {isPrimary ? d.accent : 'var(--border-subtle)'};"
          draggable="true"
          role="listitem"
          ondragstart={(e) => {
            draggedId = d.id;
            if (e.dataTransfer) {
              e.dataTransfer.effectAllowed = "move";
              e.dataTransfer.setData("text/plain", d.id);
            }
          }}
          ondragend={() => {
            draggedId = null;
            dragOverId = null;
          }}
          ondragover={(e) => {
            if (!draggedId || draggedId === d.id) return;
            e.preventDefault();
            dragOverId = d.id;
          }}
          ondragleave={() => {
            if (dragOverId === d.id) dragOverId = null;
          }}
          ondrop={(e) => {
            e.preventDefault();
            dragOverId = null;
            if (draggedId && draggedId !== d.id) {
              aurix.reorderDevice(draggedId, d.id);
            }
          }}
        >
          <div class="item-left">
            <span class="grip font-mono">⋮⋮</span>
            <span class="rank tabular">#{realIdx + 1}</span>
            <span class="dev-icon" style="color: {d.connected ? d.accent : 'var(--text-muted)'};">
              <DeviceIcon type={d.type} />
            </span>
            <div class="item-meta">
              <div class="item-name" title={d.name}>{d.name}</div>
              <div class="item-sub">
                <span style="color: {isPrimary ? 'var(--status-ok)' : 'var(--text-muted)'};">
                  {statusText(d, isPrimary)}
                </span>
                {#if d.isNew}
                  <span class="new-badge">{t("priority.new", aurix.locale)}</span>
                {/if}
              </div>
            </div>
          </div>

          <div class="item-actions">
            {#if realIdx > 0}
              <button
                class="icon-btn hover-actions"
                title="Monter d'un cran"
                onclick={() => aurix.moveDeviceBy(d.id, -1)}
              >
                ↑
              </button>
            {/if}
            {#if realIdx < aurix.devices.length - 1}
              <button
                class="icon-btn hover-actions"
                title="Descendre d'un cran"
                onclick={() => aurix.moveDeviceBy(d.id, 1)}
              >
                ↓
              </button>
            {/if}
            {#if realIdx > 0}
              <button
                class="icon-btn hover-actions"
                title={t("priority.promoteTop", aurix.locale)}
                onclick={() => aurix.promoteDeviceTop(d.id)}
              >
                ⤒
              </button>
            {/if}
            {#if !d.connected}
              <button
                class="icon-btn danger"
                title={t("priority.forget", aurix.locale)}
                onclick={() => aurix.forgetDevice(d.id)}
              >
                ✕
              </button>
            {/if}
          </div>
        </div>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .priority-panel {
    width: 288px;
    flex-shrink: 0;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }

  .panel-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-shrink: 0;
  }

  .panel-title-group {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .panel-title {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
  }

  .count-badge {
    font-size: 11px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-elevated);
    color: var(--text-secondary);
  }

  .clean-btn {
    font-size: 11px;
    font-weight: 600;
    padding: 4px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-secondary);
  }
  .clean-btn:hover {
    color: var(--text-primary);
  }

  .panel-controls {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex-shrink: 0;
  }

  .search-wrap {
    position: relative;
  }

  .search-icon {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-muted);
    pointer-events: none;
  }

  .search-input {
    width: 100%;
    padding: 6px 10px 6px 32px;
    border-radius: 8px;
    font-size: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    color: var(--text-primary);
    outline: none;
  }

  .hide-offline-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    padding: 0 2px;
    background: transparent;
    border: none;
    color: var(--text-secondary);
  }

  .priority-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 4px;
  }

  .empty-msg {
    font-size: 12px;
    text-align: center;
    padding: 24px 0;
    color: var(--text-muted);
  }

  .priority-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    cursor: grab;
    transition: background-color 0.15s ease, border-color 0.15s ease, opacity 0.15s ease;
  }
  .priority-item:active {
    cursor: grabbing;
  }
  .priority-item.is-primary {
    background: var(--bg-elevated);
  }
  .priority-item.offline {
    opacity: 0.52;
  }
  .priority-item.dragging {
    opacity: 0.4;
    border-style: dashed;
  }
  .priority-item.drag-over {
    border-color: var(--accent-global) !important;
    background: var(--bg-elevated) !important;
  }

  .item-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .grip {
    font-size: 11px;
    color: var(--text-muted);
  }

  .rank {
    font-size: 10px;
    font-weight: 700;
    width: 20px;
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .dev-icon {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .item-meta {
    min-width: 0;
  }

  .item-name {
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item-sub {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 10px;
  }

  .new-badge {
    padding: 1px 6px;
    border-radius: 4px;
    font-size: 9px;
    font-weight: 700;
    background: rgba(0, 212, 255, 0.18);
    color: #00d4ff;
  }

  .item-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .icon-btn {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
  }
  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.08);
  }
  .icon-btn.danger {
    color: var(--text-muted);
  }
  .icon-btn.danger:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .hover-actions {
    opacity: 0;
    transition: opacity 0.12s ease;
  }
  .priority-item:hover .hover-actions {
    opacity: 1;
  }
</style>
