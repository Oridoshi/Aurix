<script lang="ts">
  import { aurix } from "../stores/aurix.svelte";
  import { t } from "../i18n";

  let step = $state(1);

  function close() {
    aurix.showWizardModal = false;
    step = 1;
  }

  function move(delta: number) {
    const next = step + delta;
    if (next < 1) return;
    if (next > 4) {
      close();
      aurix.showToast("Configuration VB-Cable vérifiée avec succès");
      return;
    }
    step = next;
  }

  function playTestTone() {
    try {
      const AudioCtx = window.AudioContext;
      const ctx = new AudioCtx();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(440, ctx.currentTime);
      osc.frequency.exponentialRampToValueAtTime(660, ctx.currentTime + 0.35);
      gain.gain.setValueAtTime(0.12, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.45);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start();
      osc.stop(ctx.currentTime + 0.45);
      aurix.showToast("Signal de test joué");
    } catch {
      aurix.showToast("Audio non disponible dans cet aperçu");
    }
  }
</script>

{#if aurix.showWizardModal}
  <div class="modal-backdrop" role="dialog" aria-modal="true">
    <div class="wizard-card surface-card">
      <div class="wizard-header">
        <h3 class="font-display wizard-title">{t("wizard.title", aurix.locale)}</h3>
        <button class="close-btn" onclick={close}>✕</button>
      </div>

      <div class="steps-grid">
        <div class="step-pill" class:active={step === 1}>{t("wizard.step1", aurix.locale)}</div>
        <div class="step-pill" class:active={step === 2}>{t("wizard.step2", aurix.locale)}</div>
        <div class="step-pill" class:active={step === 3}>{t("wizard.step3", aurix.locale)}</div>
        <div class="step-pill" class:active={step === 4}>{t("wizard.step4", aurix.locale)}</div>
      </div>

      <div class="wizard-body">
        {#if step === 1}
          {#if aurix.cable.installed}
            <p><strong style="color: var(--status-ok);">✓ VB-Cable détecté</strong> sur ce PC ({aurix.cable.render_device_name ?? "CABLE Input"} &amp; {aurix.cable.capture_device_name ?? "CABLE Output"}).</p>
            <p>Aurix capture tout le son Windows via ce câble virtuel pour appliquer un égaliseur indépendant par sortie.</p>
          {:else}
            <p><strong style="color: var(--status-warn);">▲ VB-Cable non détecté</strong> sur ce PC.</p>
            <p>Aurix s'appuie sur le pilote gratuit <strong>VB-Cable</strong> de VB-Audio (non redistribué par Aurix). L'installation peut demander les droits administrateur et un redémarrage.</p>
            <div style="display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px;">
              <button
                class="primary-btn"
                disabled={aurix.cableInstalling}
                onclick={() => aurix.runAutoInstallCable()}
              >
                {aurix.cableInstalling ? "Installation en cours..." : "Installer automatiquement VB-Cable"}
              </button>
              <button class="secondary-btn" onclick={() => aurix.launchCableInstall()}>
                Site officiel VB-Audio
              </button>
              <button class="secondary-btn" onclick={() => aurix.refreshCableStatus()}>
                Vérifier à nouveau
              </button>
            </div>
          {/if}
        {:else if step === 2}
          <p><strong>Comment fonctionne le routage :</strong></p>
          <p class="route-box font-mono">Apps Windows → CABLE Input → Aurix DSP → Vos sorties</p>
        {:else if step === 3}
          <p>Définissez <strong>CABLE Input (VB-Audio Virtual Cable)</strong> comme périphérique de lecture par défaut dans les paramètres Son de Windows.</p>
          <p>
            Statut actuel :
            {#if aurix.cable.is_default_output}
              <strong style="color: var(--status-ok);">✓ CABLE Input est bien défini par défaut.</strong>
            {:else}
              <strong style="color: var(--status-warn);">▲ CABLE Input n'est pas encore défini par défaut.</strong>
            {/if}
          </p>
          <p>Aurix exclut automatiquement le câble virtuel de vos sorties pour éviter toute boucle audio.</p>
        {:else}
          <p>Testez votre chaîne audio pour vérifier que le son passe bien par Aurix :</p>
          <button class="primary-btn" onclick={playTestTone}>
            {t("wizard.playTest", aurix.locale)}
          </button>
        {/if}
      </div>

      <div class="wizard-footer">
        <button
          class="secondary-btn"
          style="visibility: {step === 1 ? 'hidden' : 'visible'};"
          onclick={() => move(-1)}
        >
          {t("wizard.prev", aurix.locale)}
        </button>
        <button class="primary-btn" onclick={() => move(1)}>
          {step === 4 ? t("wizard.finish", aurix.locale) : t("wizard.next", aurix.locale)}
        </button>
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

  .wizard-card {
    width: 100%;
    max-width: 512px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .wizard-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .wizard-title {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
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

  .steps-grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
    font-size: 11px;
    font-weight: 600;
    text-align: center;
  }

  .step-pill {
    padding: 6px 4px;
    border-radius: 8px;
    background: var(--bg-surface-2);
    color: var(--text-secondary);
  }

  .step-pill.active {
    background: var(--accent-global);
    color: #ffffff;
  }

  .wizard-body {
    min-height: 110px;
    font-size: 12px;
    line-height: 1.6;
    color: var(--text-secondary);
  }
  .wizard-body p {
    margin: 0 0 8px;
  }
  .wizard-body strong {
    color: var(--text-primary);
  }

  .route-box {
    font-size: 11px;
    padding: 10px;
    border-radius: 8px;
    background: var(--bg-app);
    color: var(--text-primary);
  }

  .wizard-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .secondary-btn {
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 500;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
  }

  .primary-btn {
    padding: 6px 16px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    border: none;
    background: var(--accent-global);
    color: #ffffff;
  }
</style>
