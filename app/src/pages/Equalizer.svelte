<script lang="ts">
  import {
    aurix,
    BAND_KINDS,
    computeEqResponseDb,
    FREQ_LABELS,
    FREQS_10,
    type BandKind,
    type EqState,
  } from "../lib/stores/aurix.svelte";
  import { t } from "../lib/i18n";

  let canvasEl = $state<HTMLCanvasElement | undefined>(undefined);
  let draggingBandIdx = $state(-1);
  let showMenu = $state(false);
  let showNewPresetModal = $state(false);
  let showManageModal = $state(false);
  let newPresetName = $state("");
  let newPresetFromCurrent = $state(true);
  let editingPresetName = $state<string | null>(null);
  let editDraft = $state("");
  let confirmDeletePresetName = $state<string | null>(null);
  let draggedPresetName = $state<string | null>(null);
  let dragOverPresetName = $state<string | null>(null);
  let abSlot = $state<"A" | "B">("A");
  let abSnapshots = $state<{ A: EqState | null; B: EqState | null }>({ A: null, B: null });

  function cloneEq(eq: EqState): EqState {
    return {
      preamp: eq.preamp,
      bands: eq.bands.map((b) => ({ ...b })),
      effects: { ...(eq.effects ?? { clarity: 0, ambience: 0, dynamic_boost: 0, bass_boost: 0 }) },
      swapLr: Boolean(eq.swapLr),
      balance: eq.balance ?? 0,
      limiterEnabled: eq.limiterEnabled ?? true,
      nightMode: Boolean(eq.nightMode),
    };
  }

  function switchAb(target: "A" | "B") {
    if (!strip || target === abSlot) return;
    abSnapshots[abSlot] = cloneEq(strip.eq);
    abSlot = target;
    const next = abSnapshots[target];
    if (next) {
      aurix.applyEqSnapshotToSelectedStrip(next);
    } else {
      abSnapshots[target] = cloneEq(strip.eq);
    }
  }

  function copyAToB() {
    if (!strip) return;
    const other: "A" | "B" = abSlot === "A" ? "B" : "A";
    abSnapshots[other] = cloneEq(strip.eq);
    aurix.showToast(`Réglage ${abSlot} copié vers ${other}`);
  }

  const strip = $derived(aurix.getSelectedStrip());
  const fx = $derived(
    strip?.eq.effects ?? { clarity: 0, ambience: 0, dynamic_boost: 0, bass_boost: 0 },
  );
  const hasFx = $derived(
    fx.clarity > 0 || fx.ambience > 0 || fx.dynamic_boost > 0 || fx.bass_boost > 0,
  );
  const balance = $derived(strip?.eq.balance ?? 0);
  const limiterOn = $derived(strip?.eq.limiterEnabled ?? true);
  const hasUnsaved = $derived(
    Boolean(strip && (strip.dirty || strip.appliedProfile !== strip.savedProfile)),
  );

  function formatFreq(hz: number): string {
    if (hz >= 1000) {
      const k = hz / 1000;
      return Number.isInteger(k) ? `${k}k` : `${k.toFixed(1)}k`;
    }
    return String(Math.round(hz));
  }

  async function submitNewPreset() {
    if (!strip) return;
    const ok = await aurix.createCustomProfile(strip.id, newPresetName, newPresetFromCurrent);
    if (ok) {
      newPresetName = "";
      showNewPresetModal = false;
    }
  }

  async function commitRename(oldName: string) {
    const ok = await aurix.renameProfile(oldName, editDraft);
    if (ok) {
      editingPresetName = null;
      editDraft = "";
    }
  }

  const isClipping = $derived.by(() => {
    void aurix.eqVersion;
    if (!strip || aurix.bypass) return false;
    let peak = -18;
    for (let i = 0; i <= 40; i++) {
      const f = 20 * Math.pow(1000, i / 40);
      peak = Math.max(peak, computeEqResponseDb(strip.eq, f, false));
    }
    return peak > 6.5;
  });

  function freqToX(freq: number, w: number): number {
    return (Math.log10(freq / 20) / Math.log10(20000 / 20)) * w;
  }

  function xToFreq(x: number, w: number): number {
    const ratio = Math.max(0, Math.min(1, x / w));
    return 20 * Math.pow(1000, ratio);
  }

  function dbToY(db: number, h: number): number {
    return h / 2 - (db / 16) * (h * 0.44);
  }

  function yToDb(y: number, h: number): number {
    const db = ((h / 2 - y) / (h * 0.44)) * 16;
    return Math.max(-15, Math.min(15, Math.round(db * 2) / 2));
  }

  function onCanvasMouseDown(e: MouseEvent) {
    if (aurix.eqMode !== "parametric" || !canvasEl || !strip) return;
    const rect = canvasEl.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;

    let bestIdx = -1;
    let bestDist = 18;
    strip.eq.bands.forEach((b, i) => {
      if (!b.enabled) return;
      const bx = freqToX(b.freq, rect.width);
      const by = dbToY(b.gain, rect.height);
      const d = Math.hypot(mx - bx, my - by);
      if (d < bestDist) {
        bestDist = d;
        bestIdx = i;
      }
    });
    draggingBandIdx = bestIdx;
  }

  $effect(() => {
    function onMouseMove(e: MouseEvent) {
      if (draggingBandIdx < 0 || !canvasEl || !strip) return;
      const rect = canvasEl.getBoundingClientRect();
      aurix.updateBandProp(draggingBandIdx, "freq", Math.round(xToFreq(e.clientX - rect.left, rect.width)));
      aurix.updateBandProp(draggingBandIdx, "gain", yToDb(e.clientY - rect.top, rect.height));
    }
    function onMouseUp() {
      draggingBandIdx = -1;
    }

    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  });

  $effect(() => {
    if (!canvasEl) return;
    const canvas = canvasEl;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const specBars = new Float32Array(64);
    let rafId = 0;

    function resize() {
      const rect = canvas.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return;
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(rect.width * dpr);
      canvas.height = Math.round(rect.height * dpr);
      ctx!.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    const ro = new ResizeObserver(resize);
    ro.observe(canvas);
    resize();

    function drawFrame() {
      if (!document.hidden && aurix.activeTab === "equalizer" && strip) {
        const rect = canvas.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          const dpr = window.devicePixelRatio || 1;
          if (canvas.width !== Math.round(rect.width * dpr)) resize();

          const w = rect.width;
          const h = rect.height;
          const styles = getComputedStyle(document.documentElement);
          const gridLine = styles.getPropertyValue("--grid-line").trim();
          const gridZero = styles.getPropertyValue("--grid-zero").trim();
          const textMuted = styles.getPropertyValue("--text-muted").trim();
          const accent = aurix.bypass ? "#6B7280" : strip.accent;

          ctx!.clearRect(0, 0, w, h);

          // Grille horizontale (dB)
          for (const db of [-12, -6, 0, 6, 12]) {
            const y = dbToY(db, h);
            ctx!.strokeStyle = db === 0 ? gridZero : gridLine;
            ctx!.lineWidth = 1;
            ctx!.beginPath();
            ctx!.moveTo(0, y);
            ctx!.lineTo(w, y);
            ctx!.stroke();

            ctx!.fillStyle = textMuted;
            ctx!.font = "10px Segoe UI, sans-serif";
            ctx!.fillText(`${db > 0 ? "+" : ""}${db} dB`, 6, y - 4);
          }

          // Grille verticale (Hz)
          FREQS_10.forEach((f, idx) => {
            const x = freqToX(f, w);
            ctx!.strokeStyle = gridLine;
            ctx!.beginPath();
            ctx!.moveTo(x, 0);
            ctx!.lineTo(x, h);
            ctx!.stroke();

            ctx!.fillStyle = textMuted;
            ctx!.fillText(FREQ_LABELS[idx], x + 3, h - 6);
          });

          // Spectre temps réel en fond (vraies barres FFT issues de eq-core, selon style choisi)
          const specStyle = aurix.spectrumStyle;
          if (specStyle !== "off") {
            const barW = w / specBars.length;
            const live = aurix.liveSpectrum;
            for (let i = 0; i < specBars.length; i++) {
              const target =
                live && live.length >= specBars.length ? Math.max(0, Math.min(1, live[i])) : 0;
              specBars[i] += (target - specBars[i]) * 0.28;
            }

            if (specStyle === "bars") {
              ctx!.fillStyle = accent + "28";
              for (let i = 0; i < specBars.length; i++) {
                if (specBars[i] > 0.005) {
                  const bh = specBars[i] * h * 0.78;
                  ctx!.fillRect(i * barW + 1, h - bh, Math.max(1, barW - 2), bh);
                }
              }
            } else {
              // "wave" (courbe fluide) ou "fill" (dégradé plein)
              ctx!.beginPath();
              for (let i = 0; i < specBars.length; i++) {
                const x = (i + 0.5) * barW;
                const y = h - specBars[i] * h * 0.78;
                if (i === 0) ctx!.moveTo(x, y);
                else {
                  const px = (i - 0.5) * barW;
                  const py = h - specBars[i - 1] * h * 0.78;
                  ctx!.quadraticCurveTo(px, py, (px + x) / 2, (py + y) / 2);
                }
              }
              ctx!.lineTo(w, h - specBars[specBars.length - 1] * h * 0.78);
              if (specStyle === "wave") {
                ctx!.strokeStyle = accent + "66";
                ctx!.lineWidth = 1.6;
                ctx!.stroke();
              } else {
                ctx!.lineTo(w, h);
                ctx!.lineTo(0, h);
                ctx!.closePath();
                const sGrad = ctx!.createLinearGradient(0, h * 0.2, 0, h);
                sGrad.addColorStop(0, accent + "40");
                sGrad.addColorStop(1, accent + "05");
                ctx!.fillStyle = sGrad;
                ctx!.fill();
              }
            }
          }

          // Courbe EQ principale
          ctx!.beginPath();
          const pts = 180;
          for (let i = 0; i <= pts; i++) {
            const x = (i / pts) * w;
            const f = xToFreq(x, w);
            const db = computeEqResponseDb(strip.eq, f, aurix.bypass);
            const y = dbToY(db, h);
            if (i === 0) ctx!.moveTo(x, y);
            else ctx!.lineTo(x, y);
          }
          ctx!.strokeStyle = accent;
          ctx!.lineWidth = 2.5;
          ctx!.stroke();

          ctx!.lineTo(w, h / 2);
          ctx!.lineTo(0, h / 2);
          ctx!.closePath();
          const grad = ctx!.createLinearGradient(0, 0, 0, h);
          grad.addColorStop(0, accent + "33");
          grad.addColorStop(0.5, accent + "08");
          grad.addColorStop(1, accent + "33");
          ctx!.fillStyle = grad;
          ctx!.fill();

          // Points déplaçables en mode Paramétrique
          if (aurix.eqMode === "parametric") {
            strip.eq.bands.forEach((b, i) => {
              if (!b.enabled) return;
              const bx = freqToX(b.freq, w);
              const by = dbToY(b.gain, h);
              ctx!.beginPath();
              ctx!.arc(bx, by, draggingBandIdx === i ? 8 : 6, 0, Math.PI * 2);
              ctx!.fillStyle = accent;
              ctx!.fill();
              ctx!.lineWidth = 2;
              ctx!.strokeStyle = "#FFFFFF";
              ctx!.stroke();
            });
          }
        }
      }
      rafId = requestAnimationFrame(drawFrame);
    }

    rafId = requestAnimationFrame(drawFrame);
    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  });
</script>

{#if strip}
  <section class="eq-screen">
    <!-- Barre d'outils -->
    <div class="surface-card toolbar">
      <div class="toolbar-left">
        <div class="select-group">
          <span class="accent-dot" style="background: {strip.accent};"></span>
          <select
            class="toolbar-select bold"
            value={strip.id}
            onchange={(e) => (aurix.selectedStripId = e.currentTarget.value)}
          >
            {#each aurix.strips as s (s.id)}
              {@const dev = aurix.getDeviceById(s.deviceId)}
              <option value={s.id}>
                {s.label
                  ? `${s.label} (${dev ? dev.name : ""})`
                  : `${dev ? dev.name : ""}${s.isPrimary ? " — Principal" : ""}`}
              </option>
            {/each}
          </select>
        </div>

        <div class="select-group">
          <span class="toolbar-label">{t("eq.preset", aurix.locale)}</span>
          <select
            class="toolbar-select"
            value={strip.appliedProfile}
            onchange={(e) => aurix.requestSwitchPreset(strip.id, e.currentTarget.value)}
          >
            {#each aurix.availablePresetNames as p}
              <option value={p}>{p}</option>
            {/each}
          </select>
          {#if strip.dirty}
            <span class="unsaved-dot" title="Modifications non enregistrées">● Non enregistré</span>
          {/if}
        </div>
      </div>

      <div class="toolbar-right">
        {#if hasUnsaved}
          <button
            class="secondary-btn"
            title="Annuler les modifications et revenir au profil enregistré"
            onclick={() => aurix.cancelStripPreview(strip.id)}
          >
            Annuler
          </button>
          <button
            class="save-btn"
            style="background: {strip.accent};"
            onclick={() => aurix.saveStripAssignment(strip.id)}
          >
            {t("eq.save", aurix.locale)}
          </button>
        {/if}

        <div class="menu-wrap">
          <button
            type="button"
            class="hamburger-btn"
            title="Actions sur les presets"
            onclick={() => (showMenu = !showMenu)}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
              <line x1="4" y1="7" x2="20" y2="7" />
              <line x1="4" y1="12" x2="20" y2="12" />
              <line x1="4" y1="17" x2="20" y2="17" />
            </svg>
          </button>

          {#if showMenu}
            <div class="menu-dropdown surface-card">
              <button
                type="button"
                class="menu-item"
                onclick={() => {
                  showMenu = false;
                  newPresetName = "";
                  newPresetFromCurrent = Boolean(strip.dirty);
                  showNewPresetModal = true;
                }}
              >
                + Nouveau preset
              </button>
              <button
                type="button"
                class="menu-item"
                onclick={() => {
                  showMenu = false;
                  void aurix.duplicateStripProfile(strip.id);
                }}
              >
                Dupliquer
              </button>
              <button
                type="button"
                class="menu-item"
                onclick={() => {
                  showMenu = false;
                  editingPresetName = null;
                  showManageModal = true;
                }}
              >
                Gérer / Organiser…
              </button>
              <div class="menu-sep"></div>
              <button
                type="button"
                class="menu-item"
                onclick={() => {
                  showMenu = false;
                  void aurix.importPresetsFromFile();
                }}
              >
                Importer (.json / .fac / .txt)
              </button>
              <button
                type="button"
                class="menu-item"
                onclick={() => {
                  showMenu = false;
                  void aurix.exportCurrentPresetToFile(strip.id);
                }}
              >
                Exporter (.json)
              </button>
              <div class="menu-sep"></div>
              <button
                type="button"
                class="menu-item danger"
                disabled={aurix.availablePresetNames.length <= 1}
                onclick={() => {
                  showMenu = false;
                  void aurix.deleteCurrentProfile(strip.id);
                }}
              >
                Supprimer ce preset
              </button>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Mode + Pré-ampli + Clip -->
    <div class="surface-card controls-bar">
      <div class="mode-switch">
        <button
          class="mode-btn"
          style="background: {aurix.eqMode === 'graphic' ? strip.accent : 'transparent'}; color: {aurix.eqMode === 'graphic' ? '#FFFFFF' : 'var(--text-secondary)'};"
          onclick={() => aurix.setEqMode("graphic")}
        >
          {t("eq.graphic", aurix.locale)}
        </button>
        <button
          class="mode-btn"
          style="background: {aurix.eqMode === 'parametric' ? strip.accent : 'transparent'}; color: {aurix.eqMode === 'parametric' ? '#FFFFFF' : 'var(--text-secondary)'};"
          onclick={() => aurix.setEqMode("parametric")}
        >
          {t("eq.parametric", aurix.locale)}
        </button>
      </div>

      <div class="controls-right">
        <!-- Comparateur A / B instantané -->
        <div class="ab-group" title="Comparer deux réglages EQ en 1 clic">
          <button
            type="button"
            class="ab-btn"
            class:active={abSlot === "A"}
            style="--ab-accent: {strip.accent};"
            onclick={() => switchAb("A")}
          >
            A
          </button>
          <button
            type="button"
            class="ab-btn"
            class:active={abSlot === "B"}
            style="--ab-accent: {strip.accent};"
            onclick={() => switchAb("B")}
          >
            B
          </button>
          <button
            type="button"
            class="ab-copy-btn"
            title={abSlot === "A" ? "Copier A vers B" : "Copier B vers A"}
            onclick={copyAToB}
          >
            {abSlot === "A" ? "A→B" : "B→A"}
          </button>
        </div>

        <div class="preamp-group">
          <span class="preamp-label">{t("eq.preamp", aurix.locale)}</span>
          <input
            type="range"
            min="-12"
            max="12"
            step="0.5"
            value={strip.eq.preamp}
            class="aurix-slider"
            style="--slider-accent: {strip.accent};"
            oninput={(e) => aurix.updatePreamp(Number(e.currentTarget.value))}
          />
          <span class="preamp-val tabular">
            {strip.eq.preamp >= 0 ? "+" : ""}{strip.eq.preamp.toFixed(1)} dB
          </span>
        </div>

        <div
          class="clip-indicator tabular"
          class:protected={isClipping && limiterOn}
          class:clipping={isClipping && !limiterOn}
          title={!isClipping
            ? "Gain cumulé dans la zone normale."
            : limiterOn
              ? "Fort boost EQ détecté : le Limiteur actif protège le son contre la saturation."
              : "Fort boost EQ sans Limiteur actif : risque de saturation. Active le Limiteur ou baisse le Pré-ampli."}
        >
          <span class="clip-dot"></span>
          <span>
            {#if !isClipping}
              Niveau OK
            {:else if limiterOn}
              Gain élevé · Protégé
            {:else}
              Risque de saturation
            {/if}
          </span>
        </div>
      </div>
    </div>

    <!-- Grand Canvas EQ + Spectre -->
    <div class="surface-card canvas-card">
      <div class="canvas-wrap">
        <canvas
          bind:this={canvasEl}
          class="eq-canvas"
          onmousedown={onCanvasMouseDown}
        ></canvas>
      </div>
      {#if aurix.eqMode === "parametric"}
        <div class="parametric-hint">{t("eq.parametricHint", aurix.locale)}</div>
      {/if}
    </div>

    <!-- Effets audio façon FxSound (Clarté, Ambiance, Boost dynamique, Amplification des basses) -->
    <div class="surface-card fx-panel">
      <div class="fx-header">
        <span class="fx-title">Effets audio</span>
        <div class="fx-header-actions">
          <div class="balance-pill" title="Balance Gauche / Droite (double-clic pour recentrer)">
            <button
              type="button"
              class="bal-side"
              class:active={balance < -0.01}
              style="--bal-accent: {strip.accent};"
              onclick={() => aurix.updateBalance(Math.max(-1, balance - 0.1))}
            >
              G
            </button>
            <input
              type="range"
              min="-1"
              max="1"
              step="0.05"
              value={balance}
              class="aurix-slider balance-slider"
              style="--slider-accent: {strip.accent};"
              ondblclick={() => aurix.updateBalance(0)}
              oninput={(e) => aurix.updateBalance(Number(e.currentTarget.value))}
            />
            <button
              type="button"
              class="bal-side"
              class:active={balance > 0.01}
              style="--bal-accent: {strip.accent};"
              onclick={() => aurix.updateBalance(Math.min(1, balance + 0.1))}
            >
              D
            </button>
            <button
              type="button"
              class="bal-readout tabular"
              title="Cliquer pour recentrer la balance"
              onclick={() => aurix.updateBalance(0)}
            >
              {balance === 0
                ? "C"
                : balance < 0
                  ? `G${Math.round(-balance * 100)}%`
                  : `D${Math.round(balance * 100)}%`}
            </button>
          </div>
          <button
            type="button"
            class="swap-lr-btn"
            class:active={strip.eq.limiterEnabled ?? true}
            style="--swap-accent: {strip.accent};"
            title="Limiteur dynamique transparent : empêche la saturation des graves et aigus lors de forts boosts EQ"
            onclick={() => aurix.toggleStripLimiter()}
          >
            Limiteur
          </button>
          <button
            type="button"
            class="swap-lr-btn"
            class:active={Boolean(strip.eq.nightMode)}
            style="--swap-accent: {strip.accent};"
            title="Mode Nuit : remonte doucement les dialogues faibles et adoucit les explosions/pics (idéal YouTube & films le soir)"
            onclick={() => aurix.toggleNightMode()}
          >
            Mode Nuit
          </button>
          <button
            type="button"
            class="swap-lr-btn"
            class:active={Boolean(strip.eq.swapLr)}
            style="--swap-accent: {strip.accent};"
            title="Inverser les canaux gauche et droit pour ce preset"
            onclick={() => aurix.toggleSwapLr()}
          >
            ⇄ Inverser G / D
          </button>
          <button
            type="button"
            class="swap-lr-btn"
            style="--swap-accent: {strip.accent};"
            title="Joue un bip doux à gauche puis à droite pour vérifier le casque et l'inversion G/D"
            onclick={() => aurix.playLrTestForSelectedStrip()}
          >
            Tester G / D
          </button>
          {#if hasFx}
            <button type="button" class="fx-reset-btn" onclick={() => aurix.resetEffects()}>
              Réinitialiser
            </button>
          {/if}
        </div>
      </div>
      <div class="fx-grid">
        <div class="fx-item">
          <div class="fx-item-head">
            <span class="fx-label">Clarté</span>
            <span class="fx-val tabular" style="color: {fx.clarity > 0 ? strip.accent : 'var(--text-muted)'};">
              {fx.clarity.toFixed(1)}
            </span>
          </div>
          <input
            type="range"
            min="0"
            max="10"
            step="0.5"
            value={fx.clarity}
            class="aurix-slider"
            style="--slider-accent: {strip.accent};"
            oninput={(e) => aurix.updateEffect("clarity", Number(e.currentTarget.value))}
          />
        </div>

        <div class="fx-item">
          <div class="fx-item-head">
            <span class="fx-label">Ambiance</span>
            <span class="fx-val tabular" style="color: {fx.ambience > 0 ? strip.accent : 'var(--text-muted)'};">
              {fx.ambience.toFixed(1)}
            </span>
          </div>
          <input
            type="range"
            min="0"
            max="10"
            step="0.5"
            value={fx.ambience}
            class="aurix-slider"
            style="--slider-accent: {strip.accent};"
            oninput={(e) => aurix.updateEffect("ambience", Number(e.currentTarget.value))}
          />
        </div>

        <div class="fx-item">
          <div class="fx-item-head">
            <span class="fx-label">Boost dynamique</span>
            <span class="fx-val tabular" style="color: {fx.dynamic_boost > 0 ? strip.accent : 'var(--text-muted)'};">
              {fx.dynamic_boost.toFixed(1)}
            </span>
          </div>
          <input
            type="range"
            min="0"
            max="10"
            step="0.5"
            value={fx.dynamic_boost}
            class="aurix-slider"
            style="--slider-accent: {strip.accent};"
            oninput={(e) => aurix.updateEffect("dynamic_boost", Number(e.currentTarget.value))}
          />
        </div>

        <div class="fx-item">
          <div class="fx-item-head">
            <span class="fx-label">Amplification des basses</span>
            <span class="fx-val tabular" style="color: {fx.bass_boost > 0 ? strip.accent : 'var(--text-muted)'};">
              {fx.bass_boost.toFixed(1)}
            </span>
          </div>
          <input
            type="range"
            min="0"
            max="10"
            step="0.5"
            value={fx.bass_boost}
            class="aurix-slider"
            style="--slider-accent: {strip.accent};"
            oninput={(e) => aurix.updateEffect("bass_boost", Number(e.currentTarget.value))}
          />
        </div>
      </div>
    </div>

    <!-- Mode Graphique : sliders verticaux (10 par défaut, 1..16 + Hz éditables en Mode Avancé) -->
    {#if aurix.eqMode === "graphic"}
      <div class="surface-card graphic-panel">
        {#if aurix.advancedEqMode}
          <div class="adv-bar">
            <span class="adv-label">Mode avancé · {strip.eq.bands.length} / 16 bandes (fréquences Hz éditables)</span>
            <button
              type="button"
              class="secondary-btn"
              disabled={strip.eq.bands.length >= 16}
              onclick={() => aurix.addBandToSelectedStrip()}
            >
              + Ajouter une bande
            </button>
          </div>
        {/if}
        <div class="graphic-grid">
          {#each strip.eq.bands as b, i}
            <div class="band-col">
              {#if aurix.advancedEqMode && strip.eq.bands.length > 1}
                <button
                  type="button"
                  class="remove-band-btn"
                  title="Retirer cette bande"
                  onclick={() => aurix.removeBandFromSelectedStrip(i)}
                >
                  ✕
                </button>
              {/if}
              <span
                class="band-gain tabular"
                style="color: {b.gain === 0 ? 'var(--text-muted)' : strip.accent};"
              >
                {b.gain > 0 ? "+" : ""}{b.gain.toFixed(1)}
              </span>
              <div class="v-slider-wrap">
                <input
                  type="range"
                  min="-15"
                  max="15"
                  step="0.5"
                  value={b.gain}
                  class="aurix-vslider"
                  style="--slider-accent: {strip.accent};"
                  oninput={(e) => aurix.updateBandGain(i, Number(e.currentTarget.value))}
                />
              </div>
              {#if aurix.advancedEqMode}
                <label class="freq-pill" style="--pill-accent: {strip.accent};" title="Fréquence de cette bande (Hz)">
                  <input
                    type="number"
                    min="20"
                    max="20000"
                    step="any"
                    value={Math.round(b.freq)}
                    class="freq-input tabular"
                    onchange={(e) =>
                      aurix.updateBandProp(
                        i,
                        "freq",
                        Math.max(20, Math.min(20000, Number(e.currentTarget.value) || b.freq)),
                      )}
                  />
                  <span class="freq-unit">Hz</span>
                </label>
              {:else}
                <span class="band-freq tabular">{formatFreq(b.freq)}</span>
              {/if}
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <!-- Mode Paramétrique : Tableau compact -->
      <div class="surface-card parametric-panel">
        <table class="param-table">
          <thead>
            <tr>
              <th>#</th>
              <th>{t("eq.colType", aurix.locale)}</th>
              <th>{t("eq.colFreq", aurix.locale)}</th>
              <th>{t("eq.colGain", aurix.locale)}</th>
              <th>{t("eq.colQ", aurix.locale)}</th>
              <th class="right">{t("eq.colEnabled", aurix.locale)}</th>
            </tr>
          </thead>
          <tbody>
            {#each strip.eq.bands as b, i}
              <tr style="opacity: {b.enabled ? 1 : 0.45};">
                <td class="idx-cell tabular" style="color: {strip.accent};">{i + 1}</td>
                <td>
                  <select
                    class="table-input"
                    value={b.kind}
                    onchange={(e) => aurix.updateBandProp(i, "kind", e.currentTarget.value as BandKind)}
                  >
                    {#each BAND_KINDS as k}
                      <option value={k}>{k}</option>
                    {/each}
                  </select>
                </td>
                <td>
                  <input
                    type="number"
                    min="20"
                    max="20000"
                    step="10"
                    value={Math.round(b.freq)}
                    class="table-input num-w tabular"
                    onchange={(e) => aurix.updateBandProp(i, "freq", Number(e.currentTarget.value))}
                  />
                </td>
                <td>
                  <input
                    type="number"
                    min="-15"
                    max="15"
                    step="0.5"
                    value={b.gain.toFixed(1)}
                    class="table-input num-sm tabular"
                    onchange={(e) => aurix.updateBandProp(i, "gain", Number(e.currentTarget.value))}
                  />
                </td>
                <td>
                  <input
                    type="number"
                    min="0.3"
                    max="10"
                    step="0.1"
                    value={b.q.toFixed(1)}
                    class="table-input num-sm tabular"
                    onchange={(e) => aurix.updateBandProp(i, "q", Number(e.currentTarget.value))}
                  />
                </td>
                <td class="right">
                  <input
                    type="checkbox"
                    checked={b.enabled}
                    class="band-check"
                    style="accent-color: {strip.accent};"
                    onchange={(e) => aurix.updateBandProp(i, "enabled", e.currentTarget.checked)}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <!-- Modale : Créer un nouveau preset avec nom personnalisé -->
  {#if showNewPresetModal}
    <div class="modal-backdrop" role="dialog" aria-modal="true">
      <div class="modal-card surface-card">
        <div class="modal-header">
          <h3 class="font-display modal-title">Nouveau preset</h3>
          <button class="close-btn" onclick={() => (showNewPresetModal = false)}>✕</button>
        </div>

        <div class="modal-field">
          <label for="new-preset-name" class="field-label">Nom du preset</label>
          <input
            id="new-preset-name"
            type="text"
            bind:value={newPresetName}
            placeholder="Ex : FPS Compétitif, Techno, Podcast..."
            class="field-input"
            onkeydown={(e) => {
              if (e.key === "Enter") void submitNewPreset();
            }}
          />
        </div>

        <label class="check-row">
          <input type="checkbox" bind:checked={newPresetFromCurrent} />
          <span>Copier la courbe actuelle (sinon partir d'une courbe plate)</span>
        </label>

        <div class="modal-footer">
          <button class="secondary-btn" onclick={() => (showNewPresetModal = false)}>Annuler</button>
          <button
            class="save-btn"
            style="background: {strip.accent};"
            onclick={() => submitNewPreset()}
          >
            Créer
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Modale : Gérer / Organiser les presets (renommer + réordonner) -->
  {#if showManageModal}
    <div class="modal-backdrop" role="dialog" aria-modal="true">
      <div class="modal-card surface-card manage-card">
        <div class="modal-header">
          <h3 class="font-display modal-title">Gérer &amp; organiser les presets</h3>
          <button class="close-btn" onclick={() => (showManageModal = false)}>✕</button>
        </div>

        <div class="manage-list">
          {#each aurix.availablePresetNames as pName, idx (pName)}
            <div
              class="manage-row"
              class:manage-dragging={draggedPresetName === pName}
              class:manage-drag-over={dragOverPresetName === pName}
              draggable={editingPresetName !== pName && confirmDeletePresetName !== pName}
              role="listitem"
              ondragstart={(e) => {
                draggedPresetName = pName;
                if (e.dataTransfer) {
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", pName);
                }
              }}
              ondragend={() => {
                draggedPresetName = null;
                dragOverPresetName = null;
              }}
              ondragover={(e) => {
                if (!draggedPresetName || draggedPresetName === pName) return;
                e.preventDefault();
                dragOverPresetName = pName;
              }}
              ondragleave={() => {
                if (dragOverPresetName === pName) dragOverPresetName = null;
              }}
              ondrop={(e) => {
                e.preventDefault();
                dragOverPresetName = null;
                if (draggedPresetName && draggedPresetName !== pName) {
                  void aurix.reorderProfileByName(draggedPresetName, pName);
                }
                draggedPresetName = null;
              }}
            >
              {#if editingPresetName === pName}
                <input
                  type="text"
                  bind:value={editDraft}
                  class="field-input manage-input"
                  onkeydown={(e) => {
                    if (e.key === "Enter") void commitRename(pName);
                    if (e.key === "Escape") editingPresetName = null;
                  }}
                />
                <button class="secondary-btn" onclick={() => commitRename(pName)}>✓</button>
                <button class="secondary-btn" onclick={() => (editingPresetName = null)}>✕</button>
              {:else if confirmDeletePresetName === pName}
                <span class="confirm-del-label">Supprimer « {pName} » ?</span>
                <div class="manage-actions">
                  <button
                    class="danger-confirm-btn"
                    onclick={async () => {
                      confirmDeletePresetName = null;
                      await aurix.deleteProfileByName(pName);
                    }}
                  >
                    Supprimer
                  </button>
                  <button
                    class="secondary-btn"
                    onclick={() => (confirmDeletePresetName = null)}
                  >
                    Annuler
                  </button>
                </div>
              {:else}
                <span class="manage-grip font-mono">⋮⋮</span>
                <span class="manage-name">{pName}</span>
                <div class="manage-actions">
                  <button
                    class="mini-btn"
                    title="Monter"
                    disabled={idx === 0}
                    onclick={() => aurix.moveProfileOrder(pName, -1)}
                  >
                    ↑
                  </button>
                  <button
                    class="mini-btn"
                    title="Descendre"
                    disabled={idx === aurix.availablePresetNames.length - 1}
                    onclick={() => aurix.moveProfileOrder(pName, 1)}
                  >
                    ↓
                  </button>
                  <button
                    class="mini-btn"
                    title="Renommer"
                    onclick={() => {
                      confirmDeletePresetName = null;
                      editingPresetName = pName;
                      editDraft = pName;
                    }}
                  >
                    ✎
                  </button>
                  <button
                    class="mini-btn danger"
                    title="Supprimer ce preset"
                    disabled={aurix.availablePresetNames.length <= 1}
                    onclick={() => {
                      editingPresetName = null;
                      confirmDeletePresetName = pName;
                    }}
                  >
                    ✕
                  </button>
                </div>
              {/if}
            </div>
          {/each}
        </div>

        <div class="modal-footer">
          <button class="secondary-btn" onclick={() => (showManageModal = false)}>Fermer</button>
        </div>
      </div>
    </div>
  {/if}
{/if}

<style>
  .eq-screen {
    max-width: 1152px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .toolbar {
    padding: 14px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .toolbar-left,
  .toolbar-right,
  .select-group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .accent-dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .toolbar-label {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .toolbar-select {
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 13px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    outline: none;
    cursor: pointer;
  }
  .toolbar-select.bold {
    font-weight: 600;
  }

  .save-btn {
    padding: 6px 12px;
    border-radius: 8px;
    border: none;
    font-size: 12px;
    font-weight: 600;
    color: #ffffff;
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

  .controls-bar {
    padding: 10px 16px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .mode-switch {
    display: flex;
    align-items: center;
    padding: 4px;
    border-radius: 8px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .mode-btn {
    padding: 4px 14px;
    border-radius: 6px;
    border: none;
    font-size: 12px;
    font-weight: 600;
    transition: all 0.15s ease;
  }

  .controls-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 20px;
  }

  .preamp-group {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 224px;
  }

  .preamp-label {
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    color: var(--text-secondary);
  }

  .preamp-val {
    font-size: 12px;
    font-weight: 600;
    width: 56px;
    text-align: right;
  }

  .clip-indicator {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-muted);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
  }

  .clip-indicator.protected {
    background: rgba(245, 158, 11, 0.16);
    border-color: #f59e0b;
    color: #f59e0b;
  }

  .clip-indicator.clipping {
    background: rgba(239, 68, 68, 0.16);
    border-color: #ef4444;
    color: #ef4444;
  }

  .clip-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
  }

  .canvas-card {
    padding: 12px;
    position: relative;
    overflow: hidden;
  }

  .canvas-wrap {
    width: 100%;
    height: 272px;
    position: relative;
  }

  .eq-canvas {
    width: 100%;
    height: 100%;
    display: block;
    border-radius: 8px;
    cursor: crosshair;
  }

  .parametric-hint {
    position: absolute;
    top: 20px;
    right: 20px;
    font-size: 11px;
    padding: 4px 10px;
    border-radius: 6px;
    pointer-events: none;
    background: rgba(0, 0, 0, 0.6);
    color: #e8eaf0;
    backdrop-filter: blur(4px);
  }

  .graphic-panel {
    padding: 16px;
  }

  .adv-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .adv-label {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .fx-panel {
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .fx-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .fx-header-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .balance-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
  }

  .bal-side {
    padding: 0 2px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 10.5px;
    font-weight: 700;
  }
  .bal-side.active {
    color: var(--bal-accent, var(--accent-global));
  }

  .balance-slider {
    width: 78px;
  }

  .bal-readout {
    min-width: 34px;
    padding: 1px 4px;
    border-radius: 4px;
    border: none;
    background: var(--bg-app);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: 700;
    text-align: center;
  }
  .bal-readout:hover {
    color: var(--text-primary);
  }

  .swap-lr-btn {
    padding: 3px 10px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
    transition: all 0.15s ease;
  }
  .swap-lr-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }
  .swap-lr-btn.active {
    background: var(--swap-accent, var(--accent-global));
    border-color: var(--swap-accent, var(--accent-global));
    color: #fff;
  }

  .fx-title {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .fx-reset-btn {
    padding: 3px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 600;
  }
  .fx-reset-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .fx-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 14px;
  }

  .fx-item {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-radius: 10px;
    background: var(--bg-surface-2);
    border: 1px solid var(--border-subtle);
  }

  .fx-item-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .fx-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fx-val {
    font-size: 11px;
    font-weight: 700;
  }

  .graphic-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(56px, 1fr));
    gap: 8px;
    align-items: center;
    justify-items: center;
  }

  .band-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .remove-band-btn {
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
  .remove-band-btn:hover {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .band-gain {
    font-size: 11px;
    font-weight: 700;
  }

  .band-freq {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .freq-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 3px 6px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    transition: border-color 0.15s ease, box-shadow 0.15s ease, background 0.15s ease;
    cursor: text;
  }
  .freq-pill:hover {
    border-color: var(--border-strong);
    background: var(--bg-elevated);
  }
  .freq-pill:focus-within {
    border-color: var(--pill-accent, var(--accent-global));
    background: var(--bg-app);
    box-shadow: 0 0 0 2px rgba(255, 94, 26, 0.22);
  }

  .freq-input {
    width: 38px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 10.5px;
    font-weight: 600;
    text-align: right;
    outline: none;
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .freq-input::-webkit-outer-spin-button,
  .freq-input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .freq-unit {
    font-size: 9px;
    font-weight: 600;
    color: var(--text-muted);
    user-select: none;
  }

  .parametric-panel {
    padding: 16px;
    overflow-x: auto;
  }

  .param-table {
    width: 100%;
    border-collapse: collapse;
    text-align: left;
    font-size: 12px;
  }

  .param-table th {
    padding: 8px;
    font-weight: 600;
    color: var(--text-secondary);
    border-bottom: 1px solid var(--border-subtle);
  }

  .param-table td {
    padding: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .param-table .right {
    text-align: right;
  }

  .idx-cell {
    font-weight: 700;
  }

  .table-input {
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    font-size: 12px;
    outline: none;
  }

  .num-w {
    width: 80px;
  }

  .num-sm {
    width: 64px;
  }

  .band-check {
    width: 16px;
    height: 16px;
    cursor: pointer;
  }

  .unsaved-dot {
    font-size: 11px;
    font-weight: 700;
    color: var(--status-warn);
  }

  .menu-wrap {
    position: relative;
  }

  .hamburger-btn {
    width: 34px;
    height: 32px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .hamburger-btn:hover {
    border-color: var(--border-strong);
  }

  .menu-dropdown {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    min-width: 196px;
    padding: 6px;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .menu-item {
    width: 100%;
    text-align: left;
    padding: 7px 10px;
    border-radius: 7px;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 500;
  }
  .menu-item:hover:not(:disabled) {
    background: var(--bg-surface-2);
  }
  .menu-item.danger {
    color: #f87171;
  }
  .menu-item.danger:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.14);
  }
  .menu-item:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .menu-sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border-subtle);
  }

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
    max-width: 400px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .manage-card {
    max-width: 440px;
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-title {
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

  .modal-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .field-input {
    width: 100%;
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    color: var(--text-primary);
    outline: none;
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .manage-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 280px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .manage-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    cursor: grab;
    transition: border-color 0.12s ease, opacity 0.12s ease;
  }
  .manage-row:active {
    cursor: grabbing;
  }
  .manage-row.manage-dragging {
    opacity: 0.4;
    border-style: dashed;
  }
  .manage-row.manage-drag-over {
    border-color: var(--accent-global);
    background: var(--bg-elevated);
  }

  .manage-grip {
    font-size: 11px;
    color: var(--text-muted);
  }

  .manage-name {
    font-size: 12px;
    font-weight: 600;
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .manage-input {
    flex: 1;
    padding: 4px 8px;
  }

  .manage-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .mini-btn {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-primary);
    font-size: 11px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .mini-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .mini-btn.danger {
    color: #f87171;
  }
  .mini-btn.danger:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.18);
    border-color: rgba(239, 68, 68, 0.45);
  }

  .confirm-del-label {
    font-size: 12px;
    font-weight: 600;
    color: #f87171;
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .danger-confirm-btn {
    padding: 4px 10px;
    border-radius: 7px;
    border: 1px solid rgba(239, 68, 68, 0.5);
    background: rgba(239, 68, 68, 0.2);
    color: #fca5a5;
    font-size: 11px;
    font-weight: 700;
  }
  .danger-confirm-btn:hover {
    background: rgba(239, 68, 68, 0.32);
    color: #fff;
  }

  .modal-footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .ab-group {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border-radius: 8px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .ab-btn {
    padding: 3px 9px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 700;
  }
  .ab-btn.active {
    background: var(--ab-accent);
    color: #ffffff;
  }

  .ab-copy-btn {
    padding: 3px 7px;
    border-radius: 6px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    font-weight: 600;
  }
  .ab-copy-btn:hover {
    color: var(--text-primary);
    background: var(--bg-surface-2);
  }
</style>
