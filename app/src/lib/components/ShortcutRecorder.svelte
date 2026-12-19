<script lang="ts">
  interface Props {
    value: string | null | undefined;
    placeholder?: string;
    onChange: (combo: string | null) => void;
  }

  let { value, placeholder = "Définir…", onChange }: Props = $props();
  let recording = $state(false);

  const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta"]);

  function formatKeyName(e: KeyboardEvent): string | null {
    if (MODIFIER_KEYS.has(e.key)) return null;
    switch (e.key) {
      case "ArrowUp":
        return "Up";
      case "ArrowDown":
        return "Down";
      case "ArrowLeft":
        return "Left";
      case "ArrowRight":
        return "Right";
      case " ":
        return "Space";
      default:
        break;
    }
    if (/^F([1-9]|1[0-2])$/i.test(e.key)) return e.key.toUpperCase();
    if (e.code.startsWith("Key") && e.code.length === 4) return e.code.slice(3).toUpperCase();
    if (e.code.startsWith("Digit") && e.code.length === 6) return e.code.slice(5);
    if (e.key.length === 1) return e.key.toUpperCase();
    return null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === "Escape") {
      recording = false;
      return;
    }
    if (e.key === "Backspace" || e.key === "Delete") {
      recording = false;
      onChange(null);
      return;
    }

    const mainKey = formatKeyName(e);
    if (!mainKey) return;

    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Super");
    parts.push(mainKey);

    recording = false;
    onChange(parts.join("+"));
  }
</script>

<div class="rec-wrap">
  <button
    type="button"
    class="rec-btn font-mono"
    class:recording
    class:empty={!value && !recording}
    onkeydown={handleKeyDown}
    onblur={() => (recording = false)}
    onclick={() => (recording = !recording)}
    title={recording ? "Appuie sur ta combinaison de touches (Échap pour annuler)" : "Cliquer puis appuyer sur une combinaison de touches"}
  >
    {#if recording}
      Appuie sur tes touches…
    {:else if value}
      {value}
    {:else}
      {placeholder}
    {/if}
  </button>
  {#if value && !recording}
    <button
      type="button"
      class="rec-clear"
      title="Effacer ce raccourci"
      onclick={() => onChange(null)}
    >
      ✕
    </button>
  {/if}
</div>

<style>
  .rec-wrap {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .rec-btn {
    padding: 4px 10px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 600;
    min-width: 112px;
    text-align: center;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .rec-btn:hover {
    border-color: var(--accent-global);
  }
  .rec-btn.empty {
    color: var(--text-muted);
    font-weight: 500;
  }
  .rec-btn.recording {
    border-color: var(--accent-global);
    background: color-mix(in srgb, var(--accent-global) 18%, var(--bg-surface-2));
    color: var(--accent-global);
    outline: none;
  }

  .rec-clear {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .rec-clear:hover {
    border-color: rgba(239, 68, 68, 0.5);
    color: #f87171;
  }
</style>
