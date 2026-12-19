<script lang="ts">
  import { aurix } from "../stores/aurix.svelte";

  let query = $state("");

  const filteredApps = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return aurix.detectedApps.filter(
      (a) => !q || a.name.toLowerCase().includes(q) || a.exe.toLowerCase().includes(q),
    );
  });

  function close() {
    query = "";
    aurix.addAppModalStripId = null;
  }
</script>

{#if aurix.addAppModalStripId}
  {@const targetStripId = aurix.addAppModalStripId}
  <div class="modal-backdrop" role="dialog" aria-modal="true">
    <div class="modal-card surface-card">
      <div class="modal-header">
        <div>
          <h3 class="font-display modal-title">Ajouter une application audio</h3>
          <p class="modal-sub">
            Applications détectées dans le mélangeur Windows (lancez un son dans Spotify, Discord, etc. pour qu'elle apparaisse).
          </p>
        </div>
        <button class="close-btn" onclick={close}>✕</button>
      </div>

      <div class="search-row">
        <div class="search-wrap">
          <svg class="search-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="11" cy="11" r="8" />
            <line x1="21" y1="21" x2="16.65" y2="16.65" />
          </svg>
          <input
            type="text"
            bind:value={query}
            placeholder="Rechercher une application..."
            class="search-input"
          />
        </div>
        <button class="refresh-btn" title="Rafraîchir la liste" onclick={() => aurix.refreshDetectedApps()}>
          ↻ Rafraîchir
        </button>
      </div>

      <div class="app-list">
        {#if filteredApps.length === 0}
          <div class="empty-msg">
            {#if aurix.detectedApps.length === 0}
              Aucune application audio active détectée pour l'instant.<br />
              Lancez une lecture (ex. Spotify, navigateur, jeu) puis cliquez sur Rafraîchir.
            {:else}
              Aucune application ne correspond à « {query} ».
            {/if}
          </div>
        {:else}
          {#each filteredApps as app (app.exe)}
            {@const alreadyAdded = aurix.apps.some((a) => a.exe === app.exe)}
            <button
              class="app-option"
              onclick={() => {
                aurix.addAppToStrip(app, targetStripId);
                query = "";
              }}
            >
              <div class="opt-left">
                {#if app.icon_data_url}
                  <img src={app.icon_data_url} alt="" class="opt-icon" />
                {/if}
                <div class="opt-text">
                  <div class="opt-name">{app.name}</div>
                  <div class="opt-exe font-mono">{app.exe} · {Math.round(app.volume * 100)}%</div>
                </div>
              </div>
              <span class="opt-pill">
                {alreadyAdded ? "Déplacer ici" : "+ Ajouter"}
              </span>
            </button>
          {/each}
        {/if}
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
    max-width: 440px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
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

  .search-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .search-wrap {
    position: relative;
    flex: 1;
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

  .refresh-btn {
    padding: 6px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .app-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 260px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .empty-msg {
    text-align: center;
    font-size: 12px;
    color: var(--text-muted);
    padding: 20px 8px;
    line-height: 1.5;
  }

  .app-option {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    text-align: left;
  }
  .app-option:hover {
    border-color: var(--accent-global);
  }

  .opt-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .opt-icon {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    flex-shrink: 0;
    object-fit: contain;
  }

  .opt-text {
    min-width: 0;
  }

  .opt-name {
    font-size: 12px;
    font-weight: 700;
  }

  .opt-exe {
    font-size: 10px;
    color: var(--text-muted);
  }

  .opt-pill {
    font-size: 11px;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: 8px;
    background: var(--accent-global);
    color: #ffffff;
    flex-shrink: 0;
  }
</style>
