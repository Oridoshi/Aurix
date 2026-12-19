<script lang="ts">
  import { aurix } from "../stores/aurix.svelte";
</script>

{#if aurix.pendingPresetSwitch}
  {@const pending = aurix.pendingPresetSwitch}
  {@const strip = aurix.getStripById(pending.stripId)}
  <div class="modal-backdrop" role="dialog" aria-modal="true">
    <div class="modal-card surface-card">
      <div class="modal-header">
        <h3 class="font-display modal-title">▲ Modifications non enregistrées</h3>
      </div>

      <p class="modal-text">
        Le preset <strong>{strip?.appliedProfile ?? ""}</strong> a été modifié sans être enregistré.
        Voulez-vous sauvegarder ces changements avant de passer à <strong>{pending.targetPreset}</strong> ?
      </p>

      <div class="modal-actions">
        <button class="btn-secondary" onclick={() => aurix.confirmPresetSwitch("cancel")}>
          Annuler
        </button>
        <button class="btn-danger" onclick={() => aurix.confirmPresetSwitch("discard")}>
          Ignorer
        </button>
        <button class="btn-primary" onclick={() => aurix.confirmPresetSwitch("save")}>
          Enregistrer et changer
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    background: rgba(0, 0, 0, 0.72);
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
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-title {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
    color: var(--status-warn);
  }

  .modal-text {
    margin: 0;
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-secondary);
  }

  .modal-text strong {
    color: var(--text-primary);
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .btn-secondary,
  .btn-danger,
  .btn-primary {
    padding: 7px 12px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
  }

  .btn-secondary {
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
  }

  .btn-danger {
    border: 1px solid rgba(239, 68, 68, 0.45);
    background: rgba(239, 68, 68, 0.14);
    color: #f87171;
  }

  .btn-primary {
    border: none;
    background: var(--accent-global);
    color: #ffffff;
  }
</style>
