# Aurix — Égaliseur Audio Système & Mixeur par Application (Windows)

**Aurix** est une application Windows légère et temps réel combinant la qualité DSP d'un égaliseur système (inspiré de *FxSound*) et la souplesse d'un mixeur par application / multi-sorties (inspiré de *SteelSeries Sonar*), développée en **Rust (`eq-core`) + Tauri 2 + Svelte 5**.

---

## Fonctionnalités principales

- **Moteur audio temps réel 100 % Rust (`eq-core`)**
  - Priorité noyau Windows **MMCSS `"Pro Audio"`** + capture **WASAPI Process Loopback** événementielle (`EVENTCALLBACK`), rééchantillonnage linéaire continu sans clic et zéro allocation/verrou dans les callbacks audio.
  - **0 Mo de RAM UI au repos** : fermer la fenêtre détruit la WebView tout en laissant le moteur audio et le tray actifs (~10–15 Mo de RAM).
- **Égaliseur & Effets DSP**
  - Mode **Graphique** (10 bandes, jusqu'à 16 bandes avec fréquences Hz éditables en Mode Avancé) et **Paramétrique** (courbe interactive glisser-déposer).
  - **4 effets temps réel** : Clarté, Ambiance, Boost dynamique, Amplification des basses.
  - **Limiteur dynamique transparent** par preset + **Auto-Headroom** + **Mode Nuit** (compression douce dialogues/explosions).
  - **Balance G/D**, **Inverser G/D**, **Tester G/D**, **Comparateur A/B** et **Spectre FFT** temps réel (4 styles).
  - Import de presets **Aurix `.json`**, **FxSound `.fac`** et **AutoEQ / EqualizerAPO `.txt`**.
- **Mixeur par application & Multi-sorties**
  - Isolation des applications par tranche avec EQ, volume, mute et **Ducking automatique** activable (ex. baisse Spotify/jeu quand Discord parle).
  - Vraies icônes Windows 32×32 (incluant les apps Microsoft Store comme Spotify), liste de priorité des sorties avec bascule automatique et gestion de VB-Cable.
- **Automatisation, Raccourcis & Confort**
  - **Presets automatiques par jeu / application** (liste priorisée).
  - **Raccourcis clavier globaux & par canal** avec capture directe des touches + **bandeau OSD discret**.
  - **Mini-panneau rapide dans le Tray** (clic gauche = contrôle rapide détruit au blur, double-clic = grande fenêtre, clic droit = menu natif).
  - **12 thèmes intégrés** (6 sombres + 6 clairs & pastels) + **créateur de thème personnalisé**, couleur d'accent libre, échelle UI, mode compact, sauvegarde/restauration complète et **mises à jour automatiques signées** via GitHub Releases.

---

## Prérequis (Windows)

- **Windows 10 (build 20348+) / Windows 11** (requis pour WASAPI Process Loopback).
- **[VB-Cable](https://vb-audio.com/Cable/)** (proposé et installable automatiquement au premier lancement d'Aurix).

## Développement & Build

```powershell
# Tests unitaires du moteur Rust (eq-core)
cargo test --workspace

# Vérification TypeScript / Svelte 5
cd app
npm install
npm run check

# Build de production (installeurs NSIS & MSI)
npm run tauri build
```

## Publier une nouvelle version (Mise à jour automatique)

1. Génère une paire de clés Ed25519 (`npx tauri signer generate`) et ajoute le contenu de la clé privée dans les secrets GitHub Actions sous le nom **`TAURI_SIGNING_PRIVATE_KEY`**.
2. Incrémente la version dans `Cargo.toml`, `app/package.json` et `app/src-tauri/tauri.conf.json`.
3. Pousse un tag Git (`git tag v1.0.1 && git push origin v1.0.1`) : GitHub Actions compile, signe et publie automatiquement la release avec `latest.json`.
