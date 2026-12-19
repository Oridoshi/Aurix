<script lang="ts">
  import { aurix } from "../stores/aurix.svelte";
  import { t } from "../i18n";
  import DeviceIcon from "./DeviceIcon.svelte";

  let channelName = $state("");

  const connectedDevices = $derived(aurix.devices.filter((d) => d.connected));

  function close() {
    channelName = "";
    aurix.showAddOutputModal = false;
  }

  function add(deviceId: string) {
    aurix.addStripForDevice(deviceId, channelName);
    channelName = "";
  }
</script>

{#if aurix.showAddOutputModal}
  <div class="modal-backdrop" role="dialog" aria-modal="true">
    <div class="modal-card surface-card">
      <div class="modal-header">
        <div>
          <h3 class="font-display modal-title">{t("modal.addTitle", aurix.locale)}</h3>
          <p class="modal-sub">{t("modal.addSubtitle", aurix.locale)}</p>
        </div>
        <button class="close-btn" onclick={close}>✕</button>
      </div>

      <div class="field-group">
        <label for="add-strip-name" class="field-label">
          {t("modal.channelName", aurix.locale)}
        </label>
        <input
          id="add-strip-name"
          type="text"
          bind:value={channelName}
          placeholder={t("modal.channelPlaceholder", aurix.locale)}
          class="field-input"
        />
      </div>

      <div class="device-list">
        {#each connectedDevices as d (d.id)}
          {@const existingCount = aurix.strips.filter((s) => s.deviceId === d.id).length}
          {@const alreadyUsed = existingCount > 0}
          <button
            class="device-option"
            style="border-color: {alreadyUsed
              ? `color-mix(in srgb, ${d.accent} 40%, var(--border-subtle))`
              : 'var(--border-subtle)'};"
            onclick={() => add(d.id)}
          >
            <div class="option-left">
              <div
                class="option-icon"
                style="background: color-mix(in srgb, {d.accent} 16%, var(--bg-surface)); color: {d.accent};"
              >
                <DeviceIcon type={d.type} />
              </div>
              <div class="option-meta">
                <div class="option-name">{d.name}</div>
                <div class="option-sub">
                  {#if alreadyUsed}
                    Déjà actif ({existingCount} canal{existingCount > 1 ? "ux" : ""}) · Créer un EQ séparé
                  {:else}
                    {d.channels} · {d.savedProfile}
                  {/if}
                </div>
              </div>
            </div>
            <span class="option-pill" style="background: {d.accent};">
              {alreadyUsed ? t("modal.addChannel", aurix.locale) : t("modal.addOutput", aurix.locale)}
            </span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    background: rgba(0, 0, 0, 0.7);
    backdrop-filter: blur(4px);
  }

  .modal-card {
    width: 100%;
    max-width: 448px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .modal-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-title {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .close-btn {
    padding: 4px 8px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
  }
  .close-btn:hover {
    background: rgba(255, 255, 255, 0.08);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .field-input {
    width: 100%;
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    color: var(--text-primary);
    outline: none;
  }

  .device-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 256px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .device-option {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px;
    border-radius: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    text-align: left;
    transition: opacity 0.15s ease;
  }
  .device-option:hover {
    opacity: 0.9;
  }

  .option-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .option-icon {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .option-meta {
    min-width: 0;
  }

  .option-name {
    font-size: 12px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .option-sub {
    font-size: 10px;
    color: var(--text-secondary);
  }

  .option-pill {
    font-size: 11px;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: 8px;
    color: #ffffff;
    flex-shrink: 0;
  }
</style>
