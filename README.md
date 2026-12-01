# Aurix

Égaliseur audio système pour Windows (dans l'esprit de FXSound) avec gestion des sorties audio par appareil, liste de priorité et multi-sortie (dans l'esprit de SteelSeries Sonar / GG).

> **Statut actuel** : Étape 1 terminée — workspace Cargo, squelette `eq-core` et application Tauri 2 + Svelte 5 fonctionnels.

## Fonctions principales (objectif V1)

- Égaliser **tout le son du PC** via un câble virtuel (VB-Cable).
- **Un profil par appareil de sortie** (casque, enceintes, Bluetooth, home cinéma stéréo / 5.1 / 7.1), avec mode **aperçu** avant enregistrement.
- **Deux modes d'EQ** sur un même modèle : graphique (10 bandes) et paramétrique.
- **Liste de priorité des sorties** : les nouveaux appareils sont ajoutés en bas pour éviter que le son ne bascule tout seul.
- **Multi-sortie simultanée** : plusieurs appareils en même temps, chacun avec son EQ, son volume et son délai (compensation de latence Bluetooth).
- **Exécution légère en arrière-plan** : icône de tray, démarrage avec Windows, fenêtre fermée = webview détruite, analyseur de spectre actif uniquement fenêtre ouverte.
- **Presets** intégrés + import/export JSON, **raccourcis clavier globaux**, interface en **français et anglais**, thèmes **sombre et clair**.

## Prérequis

- **Windows 10 (22H2) ou Windows 11**
- **Rust** (édition 2024, `rustc` et `cargo`)
- **Node.js** (v20+ recommandé) et `npm`
- **Prérequis Tauri 2 sous Windows** : Visual Studio Build Tools (C++), WebView2 (préinstallé sur Windows 10/11 récents)
- **VB-Cable** (de VB-Audio) pour le routage audio système lors de l'utilisation (un assistant d'installation sera intégré à l'étape 14)

## Installation et lancement

```powershell
# Cloner le dépôt
git clone <url-du-depot>
cd CustomEqualizer

# Installer les dépendances du front (Svelte 5 + Vite + Tauri CLI)
cd app
npm install

# Lancer l'application en mode développement
npm run tauri dev
# (ou `cargo tauri dev` depuis `app/` si `tauri-cli` est installé globalement)
```

### Vérification et tests

```powershell
# Depuis la racine du dépôt
cargo check --workspace
cargo test --workspace

# Vérification TypeScript / Svelte et build du front
cd app
npm run check
npm run build
```

### Construire l'installateur Windows

```powershell
cd app
npm run tauri build
```

## Utilisation

1. Installer **VB-Cable** (depuis le site officiel de VB-Audio ; l'assistant d'Aurix guidera cette étape dès l'étape 14).
2. Définir **« CABLE Input »** comme périphérique de sortie par défaut dans les paramètres son de Windows.
   - *Home cinéma en HDMI (5.1 / 7.1)* : Windows n'expose généralement le 5.1 ou le 7.1 que si le format par défaut de l'appareil HDMI est configuré sur ce format dans les propriétés audio Windows.
3. Dans Aurix, choisir les sorties réelles, organiser la liste de priorité, et créer ou assigner un profil d'égalisation par appareil.

## Architecture

### Chemin du son

```text
Applications Windows
  │ (périphérique par défaut Windows = « CABLE Input »)
  ▼
VB-Cable (câble virtuel)
  │
  ▼
Capture cpal sur « CABLE Output » (source unique)
  │
  ├─► ringbuf A ─► [rééchantillonnage] ─► [mixmatrix] ─► [EQ profil A] ─► [délai] ─► [volume] ─► sortie A
  ├─► ringbuf B ─► [rééchantillonnage] ─► [mixmatrix] ─► [EQ profil B] ─► [délai] ─► [volume] ─► sortie B
  └─► ringbuf C ─► ...
```

### Organisation des dossiers

- `crates/eq-core/` : moteur audio portable (DSP, profils, stockage, routage, rééchantillonnage, thread `engine`).
  - `crates/eq-core/src/platform/` : trait `Platform` et types communs (`mod.rs`), implémentation Windows WASAPI (`windows.rs`), stub Linux (`linux.rs`).
- `app/` : interface utilisateur **Svelte 5 + TypeScript + Vite** (sans bibliothèque UI lourde, variables CSS dans `src/styles/tokens.css`, traductions dans `src/lib/i18n/`).
- `app/src-tauri/` : enveloppe **Tauri 2** (commandes, tray, raccourcis globaux, état).

### Règles strictes

- **Aucune logique audio dans `app/src-tauri/`** : il ne fait que relayer les commandes vers `eq-core` et les événements vers le front.
- **Tout le code Windows (`windows::...`) reste confiné dans `crates/eq-core/src/platform/windows.rs`**.
- **Aucune allocation, aucun `Mutex`, aucun log ni I/O dans un callback audio**.
- Les appareils sont toujours identifiés par leur **ID stable WASAPI**, jamais par leur nom.

## Configuration

Les fichiers de configuration sont stockés dans le dossier `app_config_dir` fourni par Tauri (sous Windows : `%APPDATA%\com.aurix.equalizer\`) :

- `settings.json` : démarrage auto, raccourcis, langue, thème, appareil source, préférences audio/UI.
- `profiles.json` : profils d'égalisation.
- `assignments.json` : correspondance `DeviceId -> ProfileId`.
- `routing.json` : liste de priorité, bus (`Principal` en V1), sorties actives (profil, volume, délai).

## Raccourcis clavier par défaut

Les raccourcis globaux (tous modifiables et désactivables) seront ajoutés à l'étape 13 :

- Activer / désactiver l'EQ (bypass)
- Preset suivant / précédent
- Passer à la sortie suivante dans la liste de priorité
- Monter / baisser le volume de la sortie principale

## Avertissements connus

- **Windows SmartScreen** : tant que l'installateur n'est pas signé par un certificat de signature de code, Windows peut afficher *« Windows a protégé votre ordinateur »*. Cliquez sur **« Informations complémentaires »** puis **« Exécuter quand même »**.
- **Licence VB-Cable** : VB-Cable est un logiciel de VB-Audio soumis à ses propres conditions de licence. Aurix n'embarque pas le pilote dans son installateur et ne le redistribue pas ; il guide l'utilisateur vers l'installateur officiel avec son consentement.

## Problèmes courants

- **Pas de son** : vérifier que « CABLE Input » est bien défini comme périphérique de sortie par défaut de Windows et qu'au moins une sortie réelle est active dans Aurix.
- **Écho ou boucle audio** : ne jamais sélectionner le câble virtuel comme sortie dans Aurix (Aurix l'exclut automatiquement de la liste des sorties).
- **Sortie Bluetooth en retard** : ajuster le délai (ligne à retard) des autres sorties ou de la sortie concernée dans les réglages multi-sortie.
- **Un appareil n'apparaît pas** : vérifier qu'il n'est pas masqué/désactivé dans Windows ; un appareil branché récemment apparaît en bas de la liste de priorité.

## Feuille de route

- [x] **Étape 1** — Workspace Cargo, squelette `eq-core`, projet Tauri 2 + Svelte 5 qui compile et démarre
- [ ] **Étape 2** — Plateforme Windows : `list_outputs_wasapi()`, exemple `list`, `find_cpal_device`, `open_output`
- [ ] **Étape 3** — DSP : chaîne de biquads multicanaux, matrices de mixage, preamp, limiteur + tests unitaires
- [ ] **Étape 4** — Profils et stockage : `Profile`, `Store`, import/export, migrations + tests
- [ ] **Étape 5** — Une sortie, un profil : lecture d'un signal de test avec EQ dans le callback `cpal`
- [ ] **Étape 6** — Capture du câble virtuel (`CABLE Output` → EQ → sortie réelle)
- [ ] **Étape 7** — Profils par appareil : assignations, aperçu, enregistrement
- [ ] **Étape 8** — Watcher et liste de priorité : `IMMNotificationClient`, debounce, reconstruction du flux
- [ ] **Étape 9** — Multi-sortie : un `ringbuf` par sortie, rééchantillonnage `rubato`, correction de dérive, délai, volume
- [ ] **Étape 10** — Interface complète : Accueil, Sorties, Égaliseur, Paramètres (i18n FR/EN, thèmes sombre/clair)
- [ ] **Étape 11** — Analyseur de spectre FFT (canal Tauri + `<canvas>`, actif uniquement fenêtre ouverte)
- [ ] **Étape 12** — Tray, instance unique, démarrage automatique, fenêtre fermée = webview détruite
- [ ] **Étape 13** — Raccourcis clavier globaux
- [ ] **Étape 14** — Assistant VB-Cable
- [ ] **Étape 15** — Finition : gestion d'erreurs, journaux, installateur Windows (MSI/NSIS), icône, tests matériel
- [ ] **Après V1** — Mixeur par application (multi-bus), import Equalizer APO, portage Linux (PipeWire)

## Licence et crédits

- **Licence** : voir le fichier [LICENSE](LICENSE).
- **Dépendances principales** : Rust, Tauri 2, Svelte 5, `cpal`, `windows` (`=0.58.0`), `crossbeam-channel`, `serde`, `thiserror`, `tracing` (puis `biquad`, `realfft`, `rubato`, `ringbuf`, `arc-swap`).
- **VB-Cable** : pilote audio virtuel développé par **VB-Audio Software** (non redistribué avec Aurix).
