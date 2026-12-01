<script lang="ts">
  import { onMount } from "svelte";
  import { getBypass, setBypass } from "./lib/api";
  import { t, type Locale, type TranslationKey } from "./lib/i18n";

  type TabId = "home" | "outputs" | "equalizer" | "settings";

  const tabs: { id: TabId; labelKey: TranslationKey }[] = [
    { id: "home", labelKey: "nav.home" },
    { id: "outputs", labelKey: "nav.outputs" },
    { id: "equalizer", labelKey: "nav.equalizer" },
    { id: "settings", labelKey: "nav.settings" },
  ];

  let locale: Locale = $state("fr");
  let activeTab: TabId = $state("home");
  let bypassed = $state(false);
  let engineConnected = $state(false);

  onMount(async () => {
    try {
      bypassed = await getBypass();
      engineConnected = true;
    } catch {
      engineConnected = false;
    }
  });

  async function toggleBypass() {
    const next = !bypassed;
    bypassed = next;
    if (engineConnected) {
      try {
        await setBypass(next);
      } catch {
        bypassed = !next;
      }
    }
  }
</script>

<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <div class="brand-mark"></div>
      <div>
        <div class="brand-name">{t("app.name", locale)}</div>
        <div class="brand-sub">{t("app.subtitle", locale)}</div>
      </div>
    </div>

    <nav class="nav">
      {#each tabs as tab}
        <button
          class="nav-item"
          class:active={activeTab === tab.id}
          onclick={() => (activeTab = tab.id)}
        >
          {t(tab.labelKey, locale)}
        </button>
      {/each}
    </nav>

    <div class="sidebar-footer">
      <button
        class="bypass-btn"
        class:is-active={!bypassed}
        onclick={toggleBypass}
      >
        <span class="dot"></span>
        {bypassed ? t("bypass.bypassed", locale) : t("bypass.active", locale)}
      </button>
    </div>
  </aside>

  <main class="content">
    <section class="card">
      <h1>{t(tabs.find((x) => x.id === activeTab)!.labelKey, locale)}</h1>
      <p class="muted">{t("skeleton.ready", locale)}</p>
      <div class="status-row">
        <span class="muted">{t("skeleton.engineStatus", locale)}</span>
        <span class="badge" class:ok={engineConnected}>
          {engineConnected
            ? t("skeleton.connected", locale)
            : t("skeleton.browserPreview", locale)}
        </span>
      </div>
    </section>
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 220px 1fr;
    height: 100%;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    padding: 20px 14px;
    background: var(--bg-surface);
    border-right: 1px solid var(--border-subtle);
    gap: 24px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 6px;
  }

  .brand-mark {
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    background: linear-gradient(135deg, var(--accent-primary), var(--accent-pink));
  }

  .brand-name {
    font-weight: 700;
    font-size: 16px;
    letter-spacing: 0.02em;
  }

  .brand-sub {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
  }

  .nav-item {
    text-align: left;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    transition: background-color 120ms ease, color 120ms ease;
  }

  .nav-item:hover {
    background: var(--bg-surface-hover);
    color: var(--text-primary);
  }

  .nav-item.active {
    background: var(--bg-surface-hover);
    color: var(--text-primary);
    border-color: var(--border-subtle);
  }

  .sidebar-footer {
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
  }

  .bypass-btn {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    font-weight: 600;
  }

  .bypass-btn.is-active {
    box-shadow: var(--status-active-glow);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-secondary);
  }

  .bypass-btn.is-active .dot {
    background: var(--accent-primary);
  }

  .content {
    padding: 28px;
    overflow: auto;
  }

  .card {
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: 24px;
    max-width: 640px;
  }

  .card h1 {
    margin: 0 0 8px;
    font-size: 20px;
  }

  .muted {
    color: var(--text-secondary);
    margin: 0 0 16px;
  }

  .status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 14px;
    border-top: 1px solid var(--border-subtle);
  }

  .badge {
    font-size: 12px;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .badge.ok {
    color: var(--accent-green);
    border-color: rgb(52 211 153 / 0.4);
  }
</style>
