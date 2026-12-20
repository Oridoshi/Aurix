<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import appIcon from "../src-tauri/icons/icon.png";
  import pkg from "../package.json";
  import { aurix } from "./lib/stores/aurix.svelte";
  import { t } from "./lib/i18n";
  import Home from "./pages/Home.svelte";
  import Outputs from "./pages/Outputs.svelte";
  import Equalizer from "./pages/Equalizer.svelte";
  import Settings from "./pages/Settings.svelte";
  import AddOutputModal from "./lib/components/AddOutputModal.svelte";
  import AddAppModal from "./lib/components/AddAppModal.svelte";
  import UnsavedPresetModal from "./lib/components/UnsavedPresetModal.svelte";
  import CableWizard from "./lib/components/CableWizard.svelte";
  import ToastContainer from "./lib/components/ToastContainer.svelte";
  import TrayPopover from "./lib/components/TrayPopover.svelte";
  import OsdOverlay from "./lib/components/OsdOverlay.svelte";

  const viewMode = new URLSearchParams(window.location.search).get("view");
  let isMaximized = $state(false);

  onMount(() => {
    if (viewMode === "tray" || viewMode === "osd") return;
    void aurix.initEngine();
    let unlisten: (() => void) | undefined;
    try {
      const win = getCurrentWindow();
      void win.isMaximized().then((m) => (isMaximized = m)).catch(() => {});
      void win
        .onResized(() => {
          void win.isMaximized().then((m) => (isMaximized = m)).catch(() => {});
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // mode navigateur hors Tauri
    }
    return () => {
      unlisten?.();
    };
  });

  async function minimizeWindow() {
    try {
      await getCurrentWindow().minimize();
    } catch {
      aurix.showToast("Fenêtre réduite");
    }
  }

  async function toggleMaximizeWindow() {
    try {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      isMaximized = await win.isMaximized();
    } catch {
      isMaximized = !isMaximized;
      aurix.showToast("Plein écran basculé");
    }
  }

  async function closeWindow() {
    try {
      await getCurrentWindow().close();
    } catch {
      aurix.showToast("Aurix continue dans le tray Windows (0% UI)");
    }
  }
</script>

{#if viewMode === "tray"}
  <TrayPopover />
{:else if viewMode === "osd"}
  <OsdOverlay />
{:else}
<div class="app-root">
  <!-- 1. BARRE SUPÉRIEURE (52px) -->
  <header class="topbar" data-tauri-drag-region>
    <div class="topbar-left" data-tauri-drag-region>
      <div class="brand" data-tauri-drag-region>
        <img src={appIcon} alt="Aurix" class="brand-logo-img" draggable="false" />
        <span class="font-display brand-name">{t("app.name", aurix.locale)}</span>
      </div>

      <div class="topbar-pills">
        <button
          class="pill-btn"
          class:bypass-on={aurix.bypass}
          title={t("topbar.bypassTitle", aurix.locale)}
          onclick={() => aurix.toggleBypass()}
        >
          <span class="pill-dot"></span>
          <span>{t("topbar.bypass", aurix.locale)}</span>
        </button>

        <button
          class="pill-btn"
          title={t("topbar.vbcableTitle", aurix.locale)}
          onclick={() => (aurix.showWizardModal = true)}
        >
          <span
            class="pill-dot"
            style="background: {aurix.cable.installed && aurix.cable.is_default_output
              ? 'var(--status-ok)'
              : 'var(--status-warn)'};"
          ></span>
          <span>
            {t("topbar.vbcable", aurix.locale)}
            <strong class="pill-strong">
              {aurix.cable.installed && aurix.cable.is_default_output
                ? t("topbar.vbcableOk", aurix.locale)
                : aurix.cable.installed
                  ? "Par défaut ?"
                  : "À installer"}
            </strong>
          </span>
        </button>
      </div>
    </div>

    <div class="topbar-right">
      {#if aurix.updateAvailable}
        <button
          type="button"
          class="update-pill"
          title="Nouvelle version disponible : clique pour fermer, mettre à jour et relancer Aurix automatiquement"
          onclick={() => aurix.installAvailableUpdate()}
        >
          <span class="update-dot"></span>
          {#if aurix.updateStatus === "downloading"}
            Mise à jour {aurix.updateProgress}%…
          {:else}
            Mettre à jour l'app (v{aurix.updateAvailable.version})
          {/if}
        </button>
      {/if}
      <button
        class="gear-btn"
        class:active={aurix.activeTab === "settings"}
        title={t("topbar.settings", aurix.locale)}
        onclick={() =>
          aurix.activeTab === "settings" ? aurix.closeSettings() : aurix.switchTab("settings")}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
        </svg>
      </button>

      <div class="divider"></div>

      <button class="win-btn" title={t("topbar.minimize", aurix.locale)} onclick={minimizeWindow}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M5 12h14" />
        </svg>
      </button>
      <button
        class="win-btn"
        title={isMaximized ? "Restaurer la fenêtre" : t("topbar.maximize", aurix.locale)}
        onclick={toggleMaximizeWindow}
      >
        {#if isMaximized}
          <!-- Icône Windows « Restaurer » (deux carrés superposés) -->
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <rect x="4" y="8" width="12" height="12" rx="2" />
            <path d="M8 8V6a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2" />
          </svg>
        {:else}
          <!-- Icône Windows « Agrandir » (carré simple) -->
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <rect x="4" y="4" width="16" height="16" rx="2" />
          </svg>
        {/if}
      </button>
      <button class="win-btn close" title={t("topbar.closeToTray", aurix.locale)} onclick={closeWindow}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M18 6L6 18M6 6l12 12" />
        </svg>
      </button>
    </div>
  </header>

  <!-- 2. CORPS PRINCIPAL -->
  <div class="body-row">
    <aside class="sidebar">
      <nav class="nav">
        <button
          class="nav-btn"
          class:active={aurix.activeTab === "home"}
          onclick={() => aurix.switchTab("home")}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
            <polyline points="9 22 9 12 15 12 15 22" />
          </svg>
          <span>{t("nav.home", aurix.locale)}</span>
        </button>

        <button
          class="nav-btn"
          class:active={aurix.activeTab === "outputs"}
          onclick={() => aurix.switchTab("outputs")}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <rect x="3" y="3" width="4" height="18" rx="1" />
            <rect x="10" y="8" width="4" height="13" rx="1" />
            <rect x="17" y="5" width="4" height="16" rx="1" />
          </svg>
          <span>{t("nav.outputs", aurix.locale)}</span>
        </button>

        <button
          class="nav-btn"
          class:active={aurix.activeTab === "equalizer"}
          onclick={() => aurix.switchTab("equalizer")}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <line x1="4" y1="21" x2="4" y2="14" />
            <line x1="4" y1="10" x2="4" y2="3" />
            <line x1="12" y1="21" x2="12" y2="12" />
            <line x1="12" y1="8" x2="12" y2="3" />
            <line x1="20" y1="21" x2="20" y2="16" />
            <line x1="20" y1="12" x2="20" y2="3" />
            <line x1="1" y1="14" x2="7" y2="14" />
            <line x1="9" y1="8" x2="15" y2="8" />
            <line x1="17" y1="16" x2="23" y2="16" />
          </svg>
          <span>{t("nav.equalizer", aurix.locale)}</span>
        </button>
      </nav>

      <div class="sidebar-footer tabular">Aurix v{pkg.version}</div>
    </aside>

    <main class="main-area">
      {#if aurix.activeTab === "home"}
        <Home />
      {:else if aurix.activeTab === "outputs"}
        <Outputs />
      {:else if aurix.activeTab === "equalizer"}
        <Equalizer />
      {:else}
        <Settings />
      {/if}
    </main>
  </div>
</div>

<AddOutputModal />
<AddAppModal />
<UnsavedPresetModal />
<CableWizard />
<ToastContainer />
{/if}

<style>
  .app-root {
    height: calc(100vh / var(--ui-scale, 1));
    width: calc(100vw / var(--ui-scale, 1));
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .topbar {
    height: 52px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 16px;
    background: var(--bg-sidebar);
    border-bottom: 1px solid var(--border-subtle);
  }

  .topbar-left,
  .topbar-pills,
  .topbar-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .topbar-left {
    gap: 16px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .brand-logo-img {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    display: block;
    box-shadow: 0 0 12px rgba(255, 94, 26, 0.22);
  }

  .brand-name {
    font-weight: 800;
    letter-spacing: 0.06em;
    font-size: 15px;
  }

  .pill-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 12px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 600;
    transition: all 0.15s ease;
  }
  .pill-btn:hover {
    opacity: 0.92;
  }
  .pill-btn.bypass-on {
    background: rgba(255, 94, 26, 0.16);
    border-color: #ff5e1a;
    color: #ff5e1a;
  }

  .pill-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-muted);
  }
  .pill-btn.bypass-on .pill-dot {
    background: #ff5e1a;
    box-shadow: 0 0 8px #ff5e1a;
  }

  .pill-strong {
    color: var(--text-primary);
  }

  .gear-btn {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s ease;
  }
  .gear-btn.active {
    border-color: var(--accent-global);
    color: var(--accent-global);
  }

  .divider {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--border-subtle);
  }

  .win-btn {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .win-btn:hover {
    background: rgba(255, 255, 255, 0.06);
  }
  .win-btn.close:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .body-row {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .sidebar {
    width: 176px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 10px;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border-subtle);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-btn {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 14px;
    font-weight: 500;
    text-align: left;
    transition: all 0.15s ease;
  }
  .nav-btn:hover {
    color: var(--text-primary);
    background: var(--bg-surface-2);
  }
  .nav-btn.active {
    color: var(--text-primary);
    background: var(--bg-surface);
    border-color: var(--border-subtle);
  }
  .nav-btn.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 0 4px 4px 0;
    background: var(--accent-global);
  }

  .sidebar-footer {
    padding: 10px 8px 0;
    border-top: 1px solid var(--border-subtle);
    font-size: 10px;
    color: var(--text-muted);
  }

  .main-area {
    flex: 1;
    overflow-y: auto;
    padding: 20px;
    position: relative;
  }

  .update-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border-radius: 999px;
    border: 1px solid rgba(251, 191, 36, 0.65);
    background: rgba(245, 158, 11, 0.2);
    color: #fbbf24;
    font-size: 11.5px;
    font-weight: 700;
    box-shadow: 0 0 12px rgba(245, 158, 11, 0.22);
    transition: background 140ms ease, color 140ms ease, transform 120ms ease;
  }
  .update-pill:hover {
    background: #f59e0b;
    color: #11141d;
    transform: translateY(-1px);
  }
  .update-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #fbbf24;
    flex-shrink: 0;
  }
  .update-pill:hover .update-dot {
    background: #11141d;
  }
</style>
