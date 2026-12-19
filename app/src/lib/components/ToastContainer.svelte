<script lang="ts">
  import { aurix } from "../stores/aurix.svelte";
</script>

<div class="toast-container">
  {#each aurix.toasts as toast (toast.id)}
    <div class="toast toast-anim">
      <span>{toast.message}</span>
      {#if toast.actionLabel && toast.actionCallback}
        <button
          class="toast-action"
          onclick={() => {
            toast.actionCallback?.();
            aurix.dismissToast(toast.id);
          }}
        >
          {toast.actionLabel}
        </button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toast-container {
    position: fixed;
    bottom: 16px;
    right: 16px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
  }

  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: 12px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 500;
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
  }

  .toast-action {
    padding: 4px 10px;
    border-radius: 6px;
    border: none;
    font-size: 11px;
    font-weight: 700;
    background: var(--accent-global);
    color: #ffffff;
  }
</style>
