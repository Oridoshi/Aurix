<script lang="ts">
  import pkg from "../../package.json";
  import {
    ACCENT_PALETTE,
    aurix,
    THEME_CATALOG,
    type SpectrumStyle,
  } from "../lib/stores/aurix.svelte";
  import { t, type Locale, type TranslationKey } from "../lib/i18n";
  import ShortcutRecorder from "../lib/components/ShortcutRecorder.svelte";

  const darkThemes = THEME_CATALOG.filter((x) => x.group === "dark");
  const lightAndPastelThemes = THEME_CATALOG.filter((x) => x.group !== "dark");
  const spectrumOptions: { id: SpectrumStyle; label: string }[] = [
    { id: "bars", label: "Barres" },
    { id: "wave", label: "Courbe" },
    { id: "fill", label: "Dégradé" },
    { id: "off", label: "Masqué" },
  ];

  type SectionId = "general" | "appearance" | "audio" | "autopreset" | "shortcuts" | "cable" | "about";

  const sections: { id: SectionId; labelKey?: TranslationKey; labelFallback?: string }[] = [
    { id: "general", labelKey: "settings.sec.general" },
    { id: "appearance", labelKey: "settings.sec.appearance" },
    { id: "audio", labelKey: "settings.sec.audio" },
    { id: "autopreset", labelFallback: "Presets auto" },
    { id: "shortcuts", labelKey: "settings.sec.shortcuts" },
    { id: "cable", labelKey: "settings.sec.cable" },
    { id: "about", labelKey: "settings.sec.about" },
  ];

  let activeSection = $state<SectionId>("general");
  let newRuleExe = $state("");
  let newRulePreset = $state("");
  let ruleSearch = $state("");

  const filteredRules = $derived.by(() => {
    const q = ruleSearch.trim().toLowerCase();
    return aurix.appPresetRules
      .map((rule, idx) => ({ rule, idx }))
      .filter(
        ({ rule }) =>
          !q ||
          rule.label.toLowerCase().includes(q) ||
          rule.exe.toLowerCase().includes(q),
      );
  });

  function submitNewRule() {
    const exe = newRuleExe.trim();
    const preset = newRulePreset || aurix.availablePresetNames[0] || "Plat";
    if (!exe) return;
    aurix.addAppPresetRule(exe, preset);
    newRuleExe = "";
  }
</script>

<section class="settings-screen">
  <div class="settings-header">
    <div>
      <h1 class="font-display screen-title">{t("settings.title", aurix.locale)}</h1>
      <p class="screen-sub">
        {t("settings.subtitle", aurix.locale)}
        <code class="code-pill font-mono">settings.json</code>
      </p>
    </div>
    <button class="back-btn" onclick={() => aurix.closeSettings()}>
      {t("settings.back", aurix.locale)}
    </button>
  </div>

  <div class="settings-layout">
    <nav class="sec-nav">
      {#each sections as sec}
        <button
          class="sec-nav-btn"
          class:active={activeSection === sec.id}
          onclick={() => {
            activeSection = sec.id;
            if (sec.id === "autopreset") void aurix.refreshDetectedApps();
          }}
        >
          {sec.labelKey ? t(sec.labelKey, aurix.locale) : sec.labelFallback}
        </button>
      {/each}
    </nav>

    <div class="sec-content">
      {#if activeSection === "general"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.sec.general", aurix.locale)}</h2>

          <div class="setting-row">
            <div>
              <div class="row-title tip-wrap">
                <span>{t("settings.language", aurix.locale)}</span>
                <span class="tip-icon">?</span>
                <span class="tip-bubble">Change instantanément la langue de toute l'interface et du menu de la zone de notification (tray).</span>
              </div>
              <div class="row-desc">{t("settings.languageDesc", aurix.locale)}</div>
            </div>
            <select
              class="setting-select"
              value={aurix.locale}
              onchange={(e) => aurix.setLocale(e.currentTarget.value as Locale)}
            >
              <option value="fr">Français</option>
              <option value="en">English</option>
            </select>
          </div>

          <div class="setting-row">
            <div>
              <div class="row-title tip-wrap">
                <span>{t("settings.autostart", aurix.locale)}</span>
                <span class="tip-icon">?</span>
                <span class="tip-bubble">Lance Aurix automatiquement en arrière-plan (réduit dans le tray) dès l'ouverture de session Windows pour activer ton EQ sans action manuelle.</span>
              </div>
              <div class="row-desc">{t("settings.autostartDesc", aurix.locale)}</div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.autostart}
              aria-label={t("settings.autostart", aurix.locale)}
              class="toggle-switch"
              class:on={aurix.autostart}
              onclick={() => {
                aurix.autostart = !aurix.autostart;
                void aurix.persistSettings();
              }}
            ></button>
          </div>

          <div class="setting-row">
            <div>
              <div class="row-title tip-wrap">
                <span>{t("settings.closeToTray", aurix.locale)}</span>
                <span class="tip-icon">?</span>
                <span class="tip-bubble">Activé : fermer la fenêtre libère 100 % de la RAM de l'interface tout en gardant le son égalisé actif. Désactivé : ferme complètement Aurix et restaure ta sortie Windows par défaut.</span>
              </div>
              <div class="row-desc">{t("settings.closeToTrayDesc", aurix.locale)}</div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.closeToTray}
              aria-label={t("settings.closeToTray", aurix.locale)}
              class="toggle-switch"
              class:on={aurix.closeToTray}
              onclick={() => {
                aurix.closeToTray = !aurix.closeToTray;
                void aurix.persistSettings();
              }}
            ></button>
          </div>
        </div>
      {:else if activeSection === "appearance"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.sec.appearance", aurix.locale)}</h2>

          <!-- Thèmes sombres -->
          <div class="theme-group-label">Thèmes sombres</div>
          <div class="theme-grid">
            {#each darkThemes as th (th.id)}
              <button
                type="button"
                class="theme-card"
                class:active={aurix.themePreset === th.id}
                onclick={() => aurix.setThemePreset(th.id)}
              >
                <span class="theme-swatch" style="background: {th.previewBg}; border-color: {th.previewSurface};">
                  <span class="swatch-surf" style="background: {th.previewSurface};"></span>
                  <span class="swatch-dot" style="background: {th.previewAccent};"></span>
                </span>
                <span class="theme-card-name">{th.name}</span>
              </button>
            {/each}
          </div>

          <!-- Thèmes clairs & pastels -->
          <div class="theme-group-label">Thèmes clairs & pastels</div>
          <div class="theme-grid">
            {#each lightAndPastelThemes as th (th.id)}
              <button
                type="button"
                class="theme-card"
                class:active={aurix.themePreset === th.id}
                onclick={() => aurix.setThemePreset(th.id)}
              >
                <span class="theme-swatch" style="background: {th.previewBg}; border-color: {th.previewSurface};">
                  <span class="swatch-surf" style="background: {th.previewSurface};"></span>
                  <span class="swatch-dot" style="background: {th.previewAccent};"></span>
                </span>
                <span class="theme-card-name">{th.name}</span>
              </button>
            {/each}
          </div>

          <!-- Créateur de thème personnalisé -->
          <div class="custom-theme-box" class:active={aurix.themePreset === "custom"}>
            <div class="custom-theme-head">
              <div>
                <div class="row-title">Thème personnalisé</div>
                <div class="row-desc">Choisis librement ton fond et tes surfaces (le texte s'adapte automatiquement au contraste).</div>
              </div>
              <button
                type="button"
                class="secondary-btn"
                onclick={() => aurix.setCustomThemeColors(aurix.customBg, aurix.customSurface)}
              >
                {aurix.themePreset === "custom" ? "Actif" : "Utiliser"}
              </button>
            </div>
            <div class="custom-pickers">
              <label class="color-field">
                <span>Fond</span>
                <input
                  type="color"
                  value={aurix.customBg}
                  oninput={(e) => aurix.setCustomThemeColors(e.currentTarget.value, aurix.customSurface)}
                />
              </label>
              <label class="color-field">
                <span>Surfaces</span>
                <input
                  type="color"
                  value={aurix.customSurface}
                  oninput={(e) => aurix.setCustomThemeColors(aurix.customBg, e.currentTarget.value)}
                />
              </label>
            </div>
          </div>

          <div class="sub-sep"></div>

          <!-- Couleur d'accent globale -->
          <div class="setting-row">
            <div>
              <div class="row-title">Couleur d'accent globale</div>
              <div class="row-desc">Appliquée aux boutons actifs, onglets et curseurs globaux.</div>
            </div>
            <div class="accent-row">
              {#each ACCENT_PALETTE as col (col.hex)}
                <button
                  type="button"
                  class="accent-swatch"
                  class:active={aurix.globalAccent.toLowerCase() === col.hex.toLowerCase()}
                  style="background: {col.hex};"
                  title={col.name}
                  onclick={() => aurix.setGlobalAccent(col.hex)}
                ></button>
              {/each}
              <label class="accent-picker" title="Couleur libre">
                <input
                  type="color"
                  value={aurix.globalAccent}
                  oninput={(e) => aurix.setGlobalAccent(e.currentTarget.value)}
                />
              </label>
            </div>
          </div>

          <!-- Échelle de l'interface -->
          <div class="setting-row">
            <div>
              <div class="row-title">Échelle de l'interface</div>
              <div class="row-desc">Adapte la taille globale de l'interface selon ton écran.</div>
            </div>
            <div class="theme-switch">
              {#each [90, 100, 110, 125] as pct}
                <button
                  type="button"
                  class="theme-btn tabular"
                  class:active={aurix.uiScalePercent === pct}
                  onclick={() => aurix.setUiScale(pct)}
                >
                  {pct}%
                </button>
              {/each}
            </div>
          </div>

          <!-- Style du spectre temps réel + Aperçu visuel -->
          <div class="setting-col-box">
            <div class="setting-row">
              <div>
                <div class="row-title">Style du spectre temps réel</div>
                <div class="row-desc">Affichage de l'analyseur FFT derrière la courbe d'égalisation.</div>
              </div>
              <div class="theme-switch">
                {#each spectrumOptions as opt (opt.id)}
                  <button
                    type="button"
                    class="theme-btn"
                    class:active={aurix.spectrumStyle === opt.id}
                    onclick={() => aurix.setSpectrumStyle(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
            </div>
            <div class="spec-preview-box">
              <svg viewBox="0 0 260 54" class="spec-preview-svg" preserveAspectRatio="none">
                <line x1="0" y1="27" x2="260" y2="27" stroke="var(--grid-zero)" stroke-width="1" />
                {#if aurix.spectrumStyle === "bars"}
                  {#each [14, 24, 34, 28, 40, 32, 22, 30, 36, 26, 18, 28, 20, 14, 10, 8] as bh, idx}
                    <rect
                      x={idx * 16 + 3}
                      y={54 - bh}
                      width="11"
                      height={bh}
                      rx="2"
                      fill="var(--accent-global)"
                      fill-opacity="0.32"
                    />
                  {/each}
                {:else if aurix.spectrumStyle === "wave"}
                  <path
                    d="M0 44 Q20 26 40 20 T80 14 T120 26 T160 18 T200 32 T260 44"
                    fill="none"
                    stroke="var(--accent-global)"
                    stroke-opacity="0.7"
                    stroke-width="2"
                  />
                {:else if aurix.spectrumStyle === "fill"}
                  <path
                    d="M0 44 Q20 26 40 20 T80 14 T120 26 T160 18 T200 32 T260 44 L260 54 L0 54 Z"
                    fill="var(--accent-global)"
                    fill-opacity="0.28"
                  />
                {/if}
                <!-- Courbe EQ témoin par-dessus -->
                <path
                  d="M0 24 C45 14, 85 30, 130 25 C175 20, 215 15, 260 22"
                  fill="none"
                  stroke="var(--accent-global)"
                  stroke-width="2"
                />
              </svg>
              <span class="preview-caption">
                {#if aurix.spectrumStyle === "bars"}
                  Barres FFT verticales
                {:else if aurix.spectrumStyle === "wave"}
                  Courbe fluide légère
                {:else if aurix.spectrumStyle === "fill"}
                  Onde pleine en dégradé
                {:else}
                  Spectre masqué (courbe EQ seule)
                {/if}
              </span>
            </div>
          </div>

          <!-- Mode compact + Aperçu comparatif -->
          <div class="setting-col-box">
            <div class="setting-row">
              <div>
                <div class="row-title">Mode compact</div>
                <div class="row-desc">Réduit les marges, la barre latérale et la largeur des colonnes du Mixeur pour afficher plus de canaux sans défiler.</div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={aurix.compactMode}
                aria-label="Activer le mode compact"
                class="toggle-switch"
                class:on={aurix.compactMode}
                onclick={() => aurix.toggleCompactMode()}
              ></button>
            </div>
            <div class="compact-preview-row">
              <button
                type="button"
                class="compact-mock"
                class:active={!aurix.compactMode}
                onclick={() => {
                  if (aurix.compactMode) aurix.toggleCompactMode();
                }}
              >
                <div class="mock-cols normal">
                  <span class="mock-strip"></span>
                  <span class="mock-strip"></span>
                </div>
                <span class="mock-label">Normal (276 px / canal)</span>
              </button>
              <button
                type="button"
                class="compact-mock"
                class:active={aurix.compactMode}
                onclick={() => {
                  if (!aurix.compactMode) aurix.toggleCompactMode();
                }}
              >
                <div class="mock-cols compact">
                  <span class="mock-strip"></span>
                  <span class="mock-strip"></span>
                  <span class="mock-strip"></span>
                </div>
                <span class="mock-label">Compact (212 px / canal)</span>
              </button>
            </div>
          </div>
        </div>
      {:else if activeSection === "audio"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.audioTitle", aurix.locale)}</h2>

          <div class="setting-row">
            <div class="row-title tip-wrap">
              <span>{t("settings.sampleRate", aurix.locale)}</span>
              <span class="tip-icon">?</span>
              <span class="tip-bubble">
                Nombre de mesures du signal audio par seconde (Hz).
                • 48 000 Hz (recommandé) : standard Windows, jeux, vidéos et Discord, léger et sans rééchantillonnage inutile.
                • Augmenter (96 000 Hz) : double la charge CPU sans gain audible sur la majorité des casques, utile uniquement pour des fichiers audio Hi-Res.
                • Réduire : allège le CPU mais coupe plus tôt les très hautes fréquences.
              </span>
            </div>
            <select
              class="setting-select tabular"
              bind:value={aurix.sampleRate}
              onchange={() => aurix.persistSettings()}
            >
              <option value="48000">48 000 Hz</option>
              <option value="96000">96 000 Hz</option>
            </select>
          </div>

          <div class="setting-row">
            <div class="row-title tip-wrap">
              <span>{t("settings.bufferSize", aurix.locale)}</span>
              <span class="tip-icon">?</span>
              <span class="tip-bubble">
                Taille du tampon audio traité à chaque cycle.
                • Réduire (128) : latence minimale (~2,7 ms), idéal pour les jeux compétitifs, mais risque de petits craquements si le PC est très chargé.
                • 256 (recommandé) : meilleur équilibre entre réactivité (~5,3 ms) et stabilité.
                • Augmenter (512) : son ultra-stable sur PC chargé, avec un très léger délai (~10,6 ms).
              </span>
            </div>
            <select
              class="setting-select tabular"
              bind:value={aurix.bufferSize}
              onchange={() => aurix.persistSettings()}
            >
              <option value="128">128 échantillons (~2.7 ms)</option>
              <option value="256">256 échantillons (~5.3 ms)</option>
              <option value="512">512 échantillons (~10.6 ms)</option>
            </select>
          </div>

          <div class="setting-row">
            <div>
              <div class="row-title tip-wrap">
                <span>Auto-Headroom (anti-écrasement des basses)</span>
                <span class="tip-icon">?</span>
                <span class="tip-bubble">
                  Actif sur tous les presets dont le Limiteur est activé.
                  • Activé (recommandé) : abaisse automatiquement le niveau en amont quand un preset cumule beaucoup de dB positifs (ex. +10 dB en basses + Amplification des basses), pour éviter que les coups de basse n'écrasent le reste du son ou ne fassent pomper le limiteur.
                  • Désactivé : aucune compensation automatique, le signal arrive brut dans le limiteur.
                </span>
              </div>
              <div class="row-desc">
                Compense automatiquement les forts boosts positifs quand le Limiteur du preset est activé.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.autoHeadroom}
              aria-label="Auto-Headroom"
              class="toggle-switch"
              class:on={aurix.autoHeadroom}
              onclick={() => {
                aurix.autoHeadroom = !aurix.autoHeadroom;
                void aurix.persistSettings();
              }}
            ></button>
          </div>

          <div class="setting-row">
            <div>
              <div class="row-title tip-wrap">
                <span>Mode avancé de l'égaliseur (façon FXSound)</span>
                <span class="tip-icon">?</span>
                <span class="tip-bubble">
                  Débloque l'édition directe de la fréquence (Hz) sous chaque curseur et l'ajout/suppression de bandes (1 à 16). Les courbes personnalisées restent actives même si tu désactives ce mode ensuite.
                </span>
              </div>
              <div class="row-desc">
                Permet de modifier la fréquence (Hz) de chaque slider et le nombre de bandes (1 à 16). Les réglages personnalisés sont conservés même si désactivé.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.advancedEqMode}
              aria-label="Mode avancé de l'égaliseur"
              class="toggle-switch"
              class:on={aurix.advancedEqMode}
              onclick={() => aurix.toggleAdvancedEqMode()}
            ></button>
          </div>
        </div>
      {:else if activeSection === "autopreset"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">Presets automatiques par jeu / application</h2>

          <div class="setting-row">
            <div>
              <div class="row-title">Activer le changement automatique</div>
              <div class="row-desc">
                Applique automatiquement un preset dès qu'un jeu ou une application listée est en cours d'exécution, puis restaure ton preset habituel à la fermeture. En cas de plusieurs apps ouvertes, la règle la plus haute (#1) est prioritaire.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.autoPresetEnabled}
              aria-label="Activer les presets automatiques"
              class="toggle-switch"
              class:on={aurix.autoPresetEnabled}
              onclick={() => aurix.toggleAutoPresetEnabled()}
            ></button>
          </div>

          <!-- Ajout rapide d'une règle -->
          <div class="rule-add-bar">
            <input
              type="text"
              class="rule-input font-mono"
              list="aurix-detected-exes"
              placeholder="ex. cs2.exe, warframe.x64.exe…"
              bind:value={newRuleExe}
              onkeydown={(e) => {
                if (e.key === "Enter") submitNewRule();
              }}
            />
            <datalist id="aurix-detected-exes">
              {#each aurix.detectedApps as app (app.exe)}
                <option value={app.exe}>{app.name}</option>
              {/each}
            </datalist>
            <select
              class="setting-select"
              value={newRulePreset || aurix.availablePresetNames[0] || "Plat"}
              onchange={(e) => (newRulePreset = e.currentTarget.value)}
            >
              {#each aurix.availablePresetNames as pname}
                <option value={pname}>{pname}</option>
              {/each}
            </select>
            <button type="button" class="primary-btn" onclick={submitNewRule}>
              + Ajouter
            </button>
          </div>

          {#if aurix.appPresetRules.length > 4}
            <input
              type="text"
              class="rule-search"
              placeholder="Filtrer les règles (nom ou .exe)…"
              bind:value={ruleSearch}
            />
          {/if}

          {#if filteredRules.length === 0}
            <div class="row-desc" style="padding: 8px 0;">
              Aucune règle configurée. Ajoute un jeu ou une app ci-dessus (tu peux choisir dans la liste des apps détectées ou taper le nom du `.exe`).
            </div>
          {:else}
            <div class="rules-list">
              {#each filteredRules as { rule, idx } (rule.exe)}
                <div class="rule-row" class:disabled={!rule.enabled}>
                  <span class="rule-rank tabular">#{idx + 1}</span>
                  <div class="rule-info">
                    <div class="rule-label">{rule.label}</div>
                    <div class="rule-exe font-mono">{rule.exe}</div>
                  </div>
                  <select
                    class="setting-select rule-preset-select"
                    value={rule.profile_id}
                    onchange={(e) => aurix.updateAppPresetRuleProfile(rule.exe, e.currentTarget.value)}
                  >
                    {#each aurix.backendProfiles as bp (bp.id)}
                      <option value={bp.id}>{bp.name}</option>
                    {/each}
                  </select>
                  <div class="rule-actions">
                    <button
                      type="button"
                      class="rule-icon-btn"
                      title="Monter en priorité"
                      disabled={idx === 0}
                      onclick={() => aurix.moveAppPresetRule(idx, -1)}
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      class="rule-icon-btn"
                      title="Descendre en priorité"
                      disabled={idx === aurix.appPresetRules.length - 1}
                      onclick={() => aurix.moveAppPresetRule(idx, 1)}
                    >
                      ↓
                    </button>
                    <button
                      type="button"
                      class="rule-icon-btn"
                      title={rule.enabled ? "Désactiver cette règle" : "Activer cette règle"}
                      onclick={() => aurix.toggleAppPresetRule(rule.exe)}
                    >
                      {rule.enabled ? "●" : "○"}
                    </button>
                    <button
                      type="button"
                      class="rule-icon-btn danger"
                      title="Supprimer cette règle"
                      onclick={() => aurix.removeAppPresetRule(rule.exe)}
                    >
                      ✕
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if activeSection === "shortcuts"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.sec.shortcuts", aurix.locale)}</h2>

          <div class="setting-row">
            <div>
              <div class="row-title">Notification OSD discrète</div>
              <div class="row-desc">
                Affiche un petit bandeau en coin d'écran (1,5 s, sans voler le focus) quand tu déclenches un raccourci clavier.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={aurix.notificationsEnabled}
              aria-label="Activer les notifications OSD"
              class="toggle-switch"
              class:on={aurix.notificationsEnabled}
              onclick={() => aurix.toggleNotifications()}
            ></button>
          </div>

          <div class="shortcut-row">
            <span>{t("settings.shortcutBypass", aurix.locale)}</span>
            <ShortcutRecorder
              value={aurix.shortcuts["bypass"]}
              onChange={(c) => aurix.setShortcutCombo("bypass", c)}
            />
          </div>
          <div class="shortcut-row">
            <span>Preset suivant</span>
            <ShortcutRecorder
              value={aurix.shortcuts["next_preset"]}
              onChange={(c) => aurix.setShortcutCombo("next_preset", c)}
            />
          </div>
          <div class="shortcut-row">
            <span>Preset précédent</span>
            <ShortcutRecorder
              value={aurix.shortcuts["prev_preset"]}
              onChange={(c) => aurix.setShortcutCombo("prev_preset", c)}
            />
          </div>
          <div class="shortcut-row">
            <span>{t("settings.shortcutOutput", aurix.locale)}</span>
            <ShortcutRecorder
              value={aurix.shortcuts["next_output"]}
              onChange={(c) => aurix.setShortcutCombo("next_output", c)}
            />
          </div>

          <div class="sub-sep"></div>
          <div class="row-title" style="margin-bottom: 4px;">Raccourcis par canal (Mute / Volume ±10 %)</div>
          <div class="row-desc" style="margin-bottom: 8px;">
            Clique sur un bouton puis appuie directement sur ta combinaison de touches (Échap pour annuler, ✕ pour effacer).
          </div>

          <div class="ch-shortcuts-list">
            {#each aurix.strips as s (s.id)}
              <div class="ch-sc-card">
                <div class="ch-sc-name">{aurix.getStripTitle(s)}</div>
                <div class="ch-sc-grid">
                  <div class="ch-sc-field">
                    <span>Mute</span>
                    <ShortcutRecorder
                      value={aurix.shortcuts[`strip_mute:${s.id}`]}
                      onChange={(c) => aurix.setShortcutCombo(`strip_mute:${s.id}`, c)}
                    />
                  </div>
                  <div class="ch-sc-field">
                    <span>Vol +</span>
                    <ShortcutRecorder
                      value={aurix.shortcuts[`strip_vol_up:${s.id}`]}
                      onChange={(c) => aurix.setShortcutCombo(`strip_vol_up:${s.id}`, c)}
                    />
                  </div>
                  <div class="ch-sc-field">
                    <span>Vol -</span>
                    <ShortcutRecorder
                      value={aurix.shortcuts[`strip_vol_down:${s.id}`]}
                      onChange={(c) => aurix.setShortcutCombo(`strip_vol_down:${s.id}`, c)}
                    />
                  </div>
                </div>
              </div>
            {/each}
          </div>
        </div>
      {:else if activeSection === "cable"}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.cableTitle", aurix.locale)}</h2>
          <p class="cable-status">
            {t("settings.cableStatus", aurix.locale)}
            <strong style="color: var(--status-ok);">{t("settings.cableActive", aurix.locale)}</strong>.
          </p>
          <div>
            <button class="primary-btn" onclick={() => (aurix.showWizardModal = true)}>
              {t("settings.relaunchWizard", aurix.locale)}
            </button>
          </div>
        </div>
      {:else}
        <div class="surface-card panel">
          <h2 class="font-display panel-title">{t("settings.sec.about", aurix.locale)}</h2>
          <div class="setting-row">
            <div>
              <div class="about-version font-display">Aurix v{pkg.version}</div>
              <div class="row-desc">Rust (eq-core) · Tauri 2 · Svelte 5</div>
            </div>
            <div style="display: flex; gap: 8px; flex-wrap: wrap;">
              {#if aurix.updateAvailable}
                <button
                  class="primary-btn"
                  disabled={aurix.updateStatus === "downloading"}
                  onclick={() => aurix.installAvailableUpdate()}
                >
                  {aurix.updateStatus === "downloading"
                    ? `Téléchargement ${aurix.updateProgress}%…`
                    : `Installer v${aurix.updateAvailable.version}`}
                </button>
              {:else}
                <button
                  class="secondary-btn"
                  disabled={aurix.updateStatus === "checking"}
                  onclick={() => aurix.checkForUpdates(false)}
                >
                  {aurix.updateStatus === "checking"
                    ? "Vérification…"
                    : aurix.updateStatus === "up-to-date"
                      ? "À jour ✓"
                      : "Vérifier les mises à jour"}
                </button>
              {/if}
              <button class="secondary-btn" onclick={() => aurix.exportFullBackup()}>
                Sauvegarder config
              </button>
              <button class="secondary-btn" onclick={() => aurix.importFullBackup()}>
                Restaurer config
              </button>
              <button class="secondary-btn" onclick={() => aurix.openConfigFolder()}>
                Dossier config
              </button>
              <button class="secondary-btn" onclick={() => aurix.exportDiagnosticLogs()}>
                {t("settings.exportLogs", aurix.locale)}
              </button>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .settings-screen {
    max-width: 1024px;
    margin: 0 auto;
  }

  .settings-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 20px;
  }

  .screen-title {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
  }

  .screen-sub {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .code-pill {
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--bg-surface-2);
  }

  .back-btn {
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .settings-layout {
    display: grid;
    grid-template-columns: 220px 1fr;
    gap: 20px;
  }

  .sec-nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .sec-nav-btn {
    text-align: left;
    padding: 8px 12px;
    border-radius: 8px;
    border: none;
    background: transparent;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
  }
  .sec-nav-btn.active {
    background: var(--bg-surface);
    color: var(--text-primary);
    font-weight: 600;
  }

  .panel {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .panel-title {
    margin: 0;
    font-size: 14px;
    font-weight: 700;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .row-title {
    font-size: 14px;
    font-weight: 500;
  }

  .tip-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: help;
  }

  .tip-icon {
    width: 15px;
    height: 15px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-2);
    color: var(--text-muted);
    font-size: 10px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .tip-bubble {
    position: absolute;
    left: 0;
    top: calc(100% + 8px);
    z-index: 40;
    width: 340px;
    max-width: 72vw;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated, #181b22);
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 400;
    line-height: 1.45;
    white-space: pre-line;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.45);
    opacity: 0;
    pointer-events: none;
    transform: translateY(-4px);
    transition: opacity 0.14s ease, transform 0.14s ease;
  }

  .tip-wrap:hover .tip-bubble {
    opacity: 1;
    transform: translateY(0);
  }

  .row-desc {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .setting-select {
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-primary);
    outline: none;
  }

  .theme-switch {
    display: flex;
    align-items: center;
    padding: 4px;
    border-radius: 8px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .theme-btn {
    padding: 4px 12px;
    border-radius: 6px;
    border: none;
    background: transparent;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  .theme-btn.active {
    background: var(--accent-global);
    color: #ffffff;
  }

  .shortcut-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    padding: 4px 0;
  }

  .rule-add-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .rule-input,
  .rule-search {
    flex: 1;
    min-width: 150px;
    padding: 6px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    color: var(--text-primary);
    font-size: 12px;
    outline: none;
  }
  .rule-input:focus,
  .rule-search:focus {
    border-color: var(--accent-global);
  }

  .rules-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rule-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }
  .rule-row.disabled {
    opacity: 0.52;
  }

  .rule-rank {
    font-size: 11px;
    font-weight: 700;
    color: var(--accent-global);
    width: 24px;
    flex-shrink: 0;
  }

  .rule-info {
    flex: 1;
    min-width: 0;
  }

  .rule-label {
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rule-exe {
    font-size: 10.5px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rule-preset-select {
    max-width: 170px;
  }

  .rule-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .rule-icon-btn {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-surface-2);
    color: var(--text-secondary);
    font-size: 11px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .rule-icon-btn:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--text-muted);
  }
  .rule-icon-btn:disabled {
    opacity: 0.35;
  }
  .rule-icon-btn.danger:hover {
    border-color: rgba(239, 68, 68, 0.5);
    color: #f87171;
  }

  .sub-sep {
    height: 1px;
    background: var(--border-subtle);
    margin: 6px 0;
  }

  .ch-shortcuts-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ch-sc-card {
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ch-sc-name {
    font-size: 12px;
    font-weight: 700;
  }

  .ch-sc-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }

  .ch-sc-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10.5px;
    color: var(--text-secondary);
  }

  .theme-group-label {
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .theme-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: 8px;
  }

  .theme-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    transition: border-color 140ms ease, transform 120ms ease;
  }
  .theme-card:hover {
    border-color: var(--text-muted);
    transform: translateY(-1px);
  }
  .theme-card.active {
    border-color: var(--accent-global);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent-global) 45%, transparent);
  }

  .theme-swatch {
    width: 100%;
    height: 30px;
    border-radius: 7px;
    border: 1px solid rgba(128, 128, 128, 0.25);
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 7px;
  }

  .swatch-surf {
    width: 55%;
    height: 14px;
    border-radius: 4px;
    border: 1px solid rgba(128, 128, 128, 0.2);
  }

  .swatch-dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
  }

  .theme-card-name {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .custom-theme-box {
    padding: 12px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .custom-theme-box.active {
    border-color: var(--accent-global);
  }

  .custom-theme-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .custom-pickers {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .color-field {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  .color-field input[type="color"] {
    width: 30px;
    height: 24px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    padding: 1px;
    cursor: pointer;
  }

  .accent-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .accent-swatch {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid transparent;
    padding: 0;
  }
  .accent-swatch.active {
    border-color: var(--text-primary);
    transform: scale(1.12);
  }

  .accent-picker input[type="color"] {
    width: 24px;
    height: 24px;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    background: transparent;
    padding: 0;
    cursor: pointer;
  }

  .setting-col-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .spec-preview-box {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--bg-app);
    border: 1px solid var(--border-subtle);
  }

  .spec-preview-svg {
    width: 210px;
    height: 44px;
    flex-shrink: 0;
    border-radius: 6px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
  }

  .preview-caption {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .compact-preview-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .compact-mock {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 9px 10px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-app);
    text-align: left;
  }
  .compact-mock.active {
    border-color: var(--accent-global);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent-global) 40%, transparent);
  }

  .mock-cols {
    display: flex;
    height: 30px;
    align-items: stretch;
  }
  .mock-cols.normal {
    gap: 8px;
  }
  .mock-cols.compact {
    gap: 4px;
  }

  .mock-strip {
    flex: 1;
    border-radius: 5px;
    background: var(--bg-surface-2);
    border: 1px solid var(--border-strong);
  }
  .compact-mock.active .mock-strip {
    border-color: color-mix(in srgb, var(--accent-global) 55%, var(--border-subtle));
  }

  .mock-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  .compact-mock.active .mock-label {
    color: var(--text-primary);
  }

  .cable-status {
    margin: 0;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .primary-btn {
    padding: 8px 16px;
    border-radius: 8px;
    border: none;
    font-size: 12px;
    font-weight: 600;
    background: var(--accent-global);
    color: #ffffff;
  }

  .secondary-btn {
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-2);
    color: var(--text-primary);
  }

  .about-version {
    font-size: 14px;
    font-weight: 700;
  }
</style>
