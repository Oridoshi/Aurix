//! Chaîne de filtres biquad multicanaux temps réel (Section 4.3, 4.4 & 19.1).
//!
//! Règles temps réel strictes :
//! - Les coefficients sont calculés hors du thread audio ([`CompiledProfile::compile`]),
//!   puis publiés sans verrou via `ArcSwap<CompiledProfile>`.
//! - [`EqProcessor::process_interleaved`] ne fait **aucune allocation**, aucun `Mutex`,
//!   aucun log et aucun I/O.
//! - Un court fondu linéaire (~5 ms) est appliqué lors d'un changement de profil/coefficients
//!   pour éviter tout clic audible.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_swap::ArcSwap;
use biquad::{Biquad, Coefficients, DirectForm2Transposed, ToHertz, Type};

use crate::dsp::limiter::SoftLimiter;
use crate::dsp::mixmatrix::is_lfe_channel;
use crate::profile::{Band, BandKind, Profile};

/// Nombre maximal de bandes actives supportées par chaîne (pré-alloué sans allocation temps réel).
pub const MAX_BANDS: usize = 16;

/// Nombre interne de slots biquad : 16 bandes utilisateur + 2 effets FxSound (Clarté + Basses).
const INTERNAL_MAX_BANDS: usize = MAX_BANDS + 2;

/// Limite de gain par bande en dB (Section 4.4).
pub const MAX_BAND_GAIN_DB: f32 = 15.0;

static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);

/// Convertit des décibels en gain linéaire.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// Coefficients neutres (passe-tout unité) utilisés pour initialiser les slots inutilisés.
fn unity_coeffs() -> Coefficients<f32> {
    Coefficients {
        a1: 0.0,
        a2: 0.0,
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
    }
}

/// Calcule les coefficients biquad d'une [`Band`] pour une fréquence d'échantillonnage donnée.
/// Retourne `None` si la bande est désactivée ou hors bornes.
pub fn band_to_coefficients(band: &Band, sample_rate: f32) -> Option<Coefficients<f32>> {
    if !band.enabled || sample_rate <= 0.0 {
        return None;
    }

    // Clamp sécurisé pour garantir la stabilité des filtres biquad (Nyquist).
    let max_freq = (sample_rate * 0.45).max(20.0);
    let freq = band.freq_hz.clamp(20.0, max_freq);
    let gain_db = band.gain_db.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB);
    let q = band.q.clamp(0.1, 20.0);

    let filter_type = match band.kind {
        BandKind::Peaking => Type::PeakingEQ(gain_db),
        BandKind::LowShelf => Type::LowShelf(gain_db),
        BandKind::HighShelf => Type::HighShelf(gain_db),
        BandKind::LowPass => Type::LowPass,
        BandKind::HighPass => Type::HighPass,
        BandKind::Notch => Type::Notch,
    };

    Coefficients::<f32>::from_params(filter_type, sample_rate.hz(), freq.hz(), q).ok()
}

/// Instantané immuable des coefficients pré-calculés hors du thread audio.
/// Publié vers le callback audio via `ArcSwap<CompiledProfile>`.
#[derive(Clone, Debug)]
pub struct CompiledProfile {
    pub version: u64,
    pub preamp_linear: f32,
    pub lfe_gain_linear: f32,
    pub bypassed: bool,
    pub limiter_enabled: bool,
    pub night_mode: bool,
    /// Ambiance normalisée `0.0..=1.0` (élargissement stéréo + premières réflexions).
    pub ambience: f32,
    /// Boost dynamique normalisé `0.0..=1.0` (compression douce ascendante).
    pub dynamic_boost: f32,
    /// Inverse les canaux gauche et droit (L ↔ R).
    pub swap_lr: bool,
    /// Balance stéréo (`-1.0` gauche .. `0.0` centre .. `+1.0` droite).
    pub balance: f32,
    /// Atténuation Auto-Headroom linéaire appliquée APRÈS le Boost dynamique (avant le limiteur).
    pub headroom_linear: f32,
    pub band_count: usize,
    pub coeffs: [Coefficients<f32>; INTERNAL_MAX_BANDS],
}

impl CompiledProfile {
    /// Crée un profil neutre (plat, gain unité).
    pub fn flat() -> Self {
        Self {
            version: NEXT_VERSION.fetch_add(1, Ordering::Relaxed),
            preamp_linear: 1.0,
            lfe_gain_linear: 1.0,
            bypassed: false,
            limiter_enabled: true,
            night_mode: false,
            ambience: 0.0,
            dynamic_boost: 0.0,
            swap_lr: false,
            balance: 0.0,
            headroom_linear: 1.0,
            band_count: 0,
            coeffs: [unity_coeffs(); INTERNAL_MAX_BANDS],
        }
    }

    /// Compile un [`Profile`] en coefficients biquad prêts pour le thread audio (sans auto-headroom).
    pub fn compile(
        profile: &Profile,
        sample_rate: f32,
        lfe_gain_db: f32,
        bypassed: bool,
        limiter_enabled: bool,
    ) -> Self {
        Self::compile_with_options(
            profile,
            sample_rate,
            lfe_gain_db,
            bypassed,
            limiter_enabled,
            false,
        )
    }

    /// Compile un [`Profile`] avec option `auto_headroom` : lorsque `limiter_enabled` ET
    /// `auto_headroom` sont actifs, applique une atténuation douce automatique en amont
    /// proportionnelle aux boosts positifs (EQ + Clarté + Basses) pour éviter le pompage.
    pub fn compile_with_options(
        profile: &Profile,
        sample_rate: f32,
        lfe_gain_db: f32,
        bypassed: bool,
        limiter_enabled: bool,
        auto_headroom: bool,
    ) -> Self {
        let mut coeffs = [unity_coeffs(); INTERNAL_MAX_BANDS];
        let mut band_count = 0;
        let mut max_positive_band_db = 0.0_f32;

        for band in &profile.bands {
            if band_count >= MAX_BANDS {
                break;
            }
            if let Some(c) = band_to_coefficients(band, sample_rate) {
                coeffs[band_count] = c;
                band_count += 1;
                if matches!(
                    band.kind,
                    BandKind::Peaking | BandKind::LowShelf | BandKind::HighShelf
                ) && band.gain_db > max_positive_band_db
                {
                    max_positive_band_db = band.gain_db;
                }
            }
        }

        // Effet Clarté (0..10) : HighShelf doux à 3.8 kHz (jusqu'à +6 dB, propre sans agressivité).
        let clarity = profile.effects.clarity.clamp(0.0, 10.0);
        let clarity_db = if clarity > 0.01 && band_count < INTERNAL_MAX_BANDS {
            let db = (clarity * 0.6).min(MAX_BAND_GAIN_DB);
            let clarity_band = Band {
                kind: BandKind::HighShelf,
                freq_hz: 3800.0,
                gain_db: db,
                q: 0.7,
                enabled: true,
            };
            if let Some(c) = band_to_coefficients(&clarity_band, sample_rate) {
                coeffs[band_count] = c;
                band_count += 1;
            }
            db
        } else {
            0.0
        };

        // Effet Amplification des basses (0..10) : LowShelf profond à 80 Hz (jusqu'à +7.5 dB, propre).
        let bass_boost = profile.effects.bass_boost.clamp(0.0, 10.0);
        let bass_db = if bass_boost > 0.01 && band_count < INTERNAL_MAX_BANDS {
            let db = (bass_boost * 0.75).min(MAX_BAND_GAIN_DB);
            let bass_band = Band {
                kind: BandKind::LowShelf,
                freq_hz: 80.0,
                gain_db: db,
                q: 0.75,
                enabled: true,
            };
            if let Some(c) = band_to_coefficients(&bass_band, sample_rate) {
                coeffs[band_count] = c;
                band_count += 1;
            }
            db
        } else {
            0.0
        };

        // Auto-Headroom : si le limiteur du preset ET l'option globale Auto-Headroom sont actifs,
        // compense doucement les forts boosts positifs (jusqu'à -9 dB) pour que la basse n'écrase
        // pas le reste du spectre et que le limiteur ne pompe pas.
        let peak_boost_db = max_positive_band_db + clarity_db.max(bass_db);
        let headroom_offset_db = if limiter_enabled && auto_headroom && peak_boost_db > 2.0 {
            -((peak_boost_db - 2.0) * 0.55).min(9.0)
        } else {
            0.0
        };

        Self {
            version: NEXT_VERSION.fetch_add(1, Ordering::Relaxed),
            preamp_linear: db_to_linear(profile.preamp_db.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB)),
            lfe_gain_linear: db_to_linear(lfe_gain_db.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB)),
            bypassed,
            limiter_enabled,
            night_mode: profile.night_mode,
            ambience: (profile.effects.ambience / 10.0).clamp(0.0, 1.0),
            dynamic_boost: (profile.effects.dynamic_boost / 10.0).clamp(0.0, 1.0),
            swap_lr: profile.swap_lr,
            balance: profile.balance.clamp(-1.0, 1.0),
            headroom_linear: db_to_linear(headroom_offset_db),
            band_count,
            coeffs,
        }
    }
}

/// Canal partagé sans verrou entre le thread contrôle et un callback audio.
pub type SharedProfile = Arc<ArcSwap<CompiledProfile>>;

/// Crée un [`SharedProfile`] initialisé à partir d'un [`CompiledProfile`].
pub fn shared_profile(initial: CompiledProfile) -> SharedProfile {
    Arc::new(ArcSwap::from_pointee(initial))
}

/// Banc de filtres pré-alloué pour un seul canal audio.
#[derive(Clone)]
struct ChannelBank {
    filters: [DirectForm2Transposed<f32>; INTERNAL_MAX_BANDS],
    band_count: usize,
    preamp_linear: f32,
    lfe_gain_linear: f32,
    bypassed: bool,
}

impl ChannelBank {
    fn from_compiled(p: &CompiledProfile) -> Self {
        let mut filters = [DirectForm2Transposed::<f32>::new(unity_coeffs()); INTERNAL_MAX_BANDS];
        for (slot, coeff) in filters.iter_mut().zip(p.coeffs.iter()).take(p.band_count) {
            *slot = DirectForm2Transposed::<f32>::new(*coeff);
        }
        Self {
            filters,
            band_count: p.band_count,
            preamp_linear: p.preamp_linear,
            lfe_gain_linear: p.lfe_gain_linear,
            bypassed: p.bypassed,
        }
    }

    fn load_compiled(&mut self, p: &CompiledProfile) {
        self.band_count = p.band_count;
        self.preamp_linear = p.preamp_linear;
        self.lfe_gain_linear = p.lfe_gain_linear;
        self.bypassed = p.bypassed;
        for (slot, coeff) in self.filters.iter_mut().zip(p.coeffs.iter()).take(p.band_count) {
            *slot = DirectForm2Transposed::<f32>::new(*coeff);
        }
    }

    #[inline]
    fn process_speaker_sample(&mut self, mut x: f32) -> f32 {
        if self.bypassed {
            return x;
        }
        x *= self.preamp_linear;
        for filter in self.filters.iter_mut().take(self.band_count) {
            x = filter.run(x);
        }
        x
    }

    #[inline]
    fn process_lfe_sample(&self, x: f32) -> f32 {
        if self.bypassed {
            return x;
        }
        x * self.lfe_gain_linear
    }
}

/// Processeur EQ multicanal (stéréo, 5.1, 7.1 ou nombre de canaux quelconque) avec
/// double banc par canal pour fondu anti-clic et limiteur soft-clip en fin de chaîne.
pub struct EqProcessor {
    channels: u16,
    shared: SharedProfile,
    active_version: u64,
    /// Deux bancs par canal (`banks[0]` et `banks[1]`) pour basculer sans copie ni allocation.
    banks: [Vec<ChannelBank>; 2],
    active_bank: usize,
    /// Progression du fondu en frames (`0..crossfade_frames`).
    fade_pos: usize,
    crossfade_frames: usize,
    fading: bool,
    limiter: SoftLimiter,
    // Effets temps réel FxSound (pré-alloués hors callback audio, zéro allocation en lecture).
    bypassed: bool,
    night_mode: bool,
    ambience: f32,
    dynamic_boost: f32,
    swap_lr: bool,
    balance: f32,
    headroom_linear: f32,
    dyn_env: f32,
    dyn_attack: f32,
    dyn_release: f32,
    night_env: f32,
    night_attack: f32,
    night_release: f32,
    amb_buf_l: Vec<f32>,
    amb_buf_r: Vec<f32>,
    amb_pos_l: usize,
    amb_pos_r: usize,
}

impl EqProcessor {
    /// Initialise le processeur **hors du callback audio** pour un nombre de canaux quelconque.
    pub fn new(channels: u16, sample_rate: u32, shared: SharedProfile) -> Self {
        let ch = channels.max(1);
        let sr = sample_rate.max(8_000) as f32;
        let initial = shared.load();
        let bank_a: Vec<ChannelBank> = (0..ch).map(|_| ChannelBank::from_compiled(&initial)).collect();
        let bank_b = bank_a.clone();

        // Fondu d'environ 5 ms (minimum 64 frames) pour éviter tout clic au changement de profil.
        let crossfade_frames = ((sample_rate as usize) / 200).max(64);
        let mut limiter = SoftLimiter::default();
        limiter.set_sample_rate(sample_rate);
        limiter.enabled = initial.limiter_enabled;

        // Lignes à retard courtes (~19 ms G, ~25 ms D) pré-allouées pour l'effet Ambiance.
        let amb_len_l = ((sr * 0.019) as usize).max(64);
        let amb_len_r = ((sr * 0.025) as usize).max(80);
        // Enveloppe Boost dynamique : attaque ~5 ms, relâchement ~120 ms.
        let dyn_attack = 1.0 - (-1.0 / (sr * 0.005)).exp();
        let dyn_release = 1.0 - (-1.0 / (sr * 0.120)).exp();
        // Enveloppe Mode Nuit : attaque ~20 ms, relâchement ~350 ms (compression transparente).
        let night_attack = 1.0 - (-1.0 / (sr * 0.020)).exp();
        let night_release = 1.0 - (-1.0 / (sr * 0.350)).exp();

        Self {
            channels: ch,
            shared,
            active_version: initial.version,
            banks: [bank_a, bank_b],
            active_bank: 0,
            fade_pos: 0,
            crossfade_frames,
            fading: false,
            limiter,
            bypassed: initial.bypassed,
            night_mode: initial.night_mode,
            ambience: initial.ambience,
            dynamic_boost: initial.dynamic_boost,
            swap_lr: initial.swap_lr,
            balance: initial.balance,
            headroom_linear: initial.headroom_linear,
            dyn_env: 0.0,
            dyn_attack,
            dyn_release,
            night_env: 0.0,
            night_attack,
            night_release,
            amb_buf_l: vec![0.0_f32; amb_len_l],
            amb_buf_r: vec![0.0_f32; amb_len_r],
            amb_pos_l: 0,
            amb_pos_r: 0,
        }
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Vérifie si de nouveaux coefficients ont été publiés via `ArcSwap` (sans verrou, sans allocation).
    fn poll_updates(&mut self) {
        let latest = self.shared.load();
        if latest.version == self.active_version {
            return;
        }

        // Si un fondu était déjà en cours, on valide d'abord le banc cible comme nouveau courant.
        if self.fading {
            self.active_bank = 1 - self.active_bank;
        }

        let target_bank = 1 - self.active_bank;
        for ch_bank in &mut self.banks[target_bank] {
            ch_bank.load_compiled(&latest);
        }

        self.active_version = latest.version;
        self.limiter.enabled = latest.limiter_enabled;
        self.bypassed = latest.bypassed;
        self.night_mode = latest.night_mode;
        self.ambience = latest.ambience;
        self.dynamic_boost = latest.dynamic_boost;
        self.swap_lr = latest.swap_lr;
        self.balance = latest.balance;
        self.headroom_linear = latest.headroom_linear;
        self.fade_pos = 0;
        self.fading = true;
    }

    /// Applique Ambiance (élargissement stéréo + premières réflexions) et Boost dynamique
    /// sur une frame complète, puis passe dans le `SoftLimiter` final. Zéro allocation.
    #[inline]
    fn apply_fx_and_limit_frame(&mut self, frame: &mut [f32]) -> bool {
        if !self.bypassed {
            // 1. Auto-Headroom appliqué sur le signal EQ pour ramener l'enveloppe dans la plage 0..1
            //    avant les effets dynamiques.
            if self.headroom_linear < 0.999 {
                for s in frame.iter_mut() {
                    *s *= self.headroom_linear;
                }
            }

            // 2. Ambiance (M/S widening + premières réflexions croisées courtes).
            if self.ambience > 0.005 && frame.len() >= 2 {
                let amb = self.ambience;
                let l = frame[0];
                let r = frame[1];
                let mid = 0.5 * (l + r);
                let side = 0.5 * (l - r) * (1.0 + amb * 0.55);
                let wl = mid + side;
                let wr = mid - side;

                let dl = self.amb_buf_l[self.amb_pos_l];
                let dr = self.amb_buf_r[self.amb_pos_r];
                // Feedback doux (0.28) pour un léger relief de pièce sans bouillie.
                self.amb_buf_l[self.amb_pos_l] = wl + dr * 0.28;
                self.amb_buf_r[self.amb_pos_r] = wr + dl * 0.28;
                self.amb_pos_l = (self.amb_pos_l + 1) % self.amb_buf_l.len();
                self.amb_pos_r = (self.amb_pos_r + 1) % self.amb_buf_r.len();

                let wet = amb * 0.14;
                frame[0] = wl + dr * wet;
                frame[1] = wr + dl * wet;
            }

            // 3. Boost dynamique (loudness dynamique façon FxSound : jusqu'à +8 dB sur les
            //    passages faibles/moyens et +4 dB de punch sur les crêtes, tenu par le limiteur).
            if self.dynamic_boost > 0.005 {
                let mut peak = 0.0_f32;
                for &s in frame.iter() {
                    let a = s.abs();
                    if a > peak {
                        peak = a;
                    }
                }
                let coeff = if peak > self.dyn_env {
                    self.dyn_attack
                } else {
                    self.dyn_release
                };
                self.dyn_env += (peak - self.dyn_env) * coeff;
                let norm_env = self.dyn_env.clamp(0.0, 1.0);
                // Courbe musicale en dB : +8 dB à faible niveau -> +4 dB sur signal fort.
                let boost_db = self.dynamic_boost * (8.0 - 4.0 * norm_env);
                let makeup = db_to_linear(boost_db);
                for s in frame.iter_mut() {
                    *s *= makeup;
                }
            }

            // 3b. Mode Nuit : compression douce ascendante/descendante pour dialogues clairs
            //     et explosions adoucies (zéro remontée du bruit de fond sous -46 dBFS).
            if self.night_mode {
                let mut peak = 0.0_f32;
                for &s in frame.iter() {
                    let a = s.abs();
                    if a > peak {
                        peak = a;
                    }
                }
                let coeff = if peak > self.night_env {
                    self.night_attack
                } else {
                    self.night_release
                };
                self.night_env += (peak - self.night_env) * coeff;
                let env = self.night_env;
                let gain = if env < 0.005 {
                    1.0_f32
                } else if env < 0.18 {
                    // Remonte doucement les dialogues faibles (jusqu'à +6 dB) avec fondu au plancher.
                    let t = ((env - 0.005) / 0.025).clamp(0.0, 1.0);
                    let target = (0.18 / env).powf(0.45).min(2.0);
                    1.0 + (target - 1.0) * t
                } else if env > 0.35 {
                    // Adoucit les pics/explosions (ratio ~3:1 au-dessus de -9 dBFS).
                    let compressed = 0.35 + (env - 0.35) / 3.0;
                    (compressed / env).clamp(0.25, 1.0)
                } else {
                    1.0_f32
                };
                for s in frame.iter_mut() {
                    *s *= gain;
                }
            }

            // 4. Balance Gauche / Droite (-1.0 = gauche, 0.0 = centre, +1.0 = droite).
            if self.balance.abs() > 0.001 && frame.len() >= 2 {
                if self.balance < 0.0 {
                    frame[1] *= (1.0 + self.balance).clamp(0.0, 1.0);
                } else {
                    frame[0] *= (1.0 - self.balance).clamp(0.0, 1.0);
                }
            }

            // 2c. Inversion physique Gauche / Droite (L ↔ R) en toute fin de chaîne
            //     (ainsi 100 % Gauche + Inverser bascule bien vers l'oreille droite).
            if self.swap_lr && frame.len() >= 2 {
                frame.swap(0, 1);
            }
        }

        // 3. Limiteur dynamique d'enveloppe transparent (zéro distorsion harmonique).
        self.limiter.process_frame(frame)
    }

    /// Traite un buffer entrelacé en place (`buffer.len()` multiple de `channels`).
    /// Retourne `true` si le limiteur / clip s'est déclenché sur ce buffer.
    ///
    /// **Temps réel strict** : aucune allocation, aucun `Mutex`, aucun log, aucun I/O.
    pub fn process_interleaved(&mut self, buffer: &mut [f32]) -> bool {
        self.poll_updates();

        let ch_count = usize::from(self.channels);
        let frames = buffer.len() / ch_count;
        let mut clipped = false;

        if !self.fading {
            for f in 0..frames {
                let base = f * ch_count;
                {
                    let bank = &mut self.banks[self.active_bank];
                    for c in 0..ch_count {
                        let input = buffer[base + c];
                        buffer[base + c] = if is_lfe_channel(self.channels, c) {
                            bank[c].process_lfe_sample(input)
                        } else {
                            bank[c].process_speaker_sample(input)
                        };
                    }
                }
                clipped |= self.apply_fx_and_limit_frame(&mut buffer[base..base + ch_count]);
            }
            return clipped;
        }

        // Fondu linéaire entre l'ancien banc (`active_bank`) et le nouveau (`1 - active_bank`).
        let cur_idx = self.active_bank;
        let nxt_idx = 1 - cur_idx;

        for f in 0..frames {
            let base = f * ch_count;
            if self.fading {
                let alpha = (self.fade_pos as f32) / (self.crossfade_frames as f32);
                let inv = 1.0 - alpha;

                {
                    let (first, second) = self.banks.split_at_mut(1);
                    let (cur_banks, nxt_banks) = if cur_idx == 0 {
                        (&mut first[0], &mut second[0])
                    } else {
                        (&mut second[0], &mut first[0])
                    };
                    for c in 0..ch_count {
                        let input = buffer[base + c];
                        let (old_s, new_s) = if is_lfe_channel(self.channels, c) {
                            (
                                cur_banks[c].process_lfe_sample(input),
                                nxt_banks[c].process_lfe_sample(input),
                            )
                        } else {
                            (
                                cur_banks[c].process_speaker_sample(input),
                                nxt_banks[c].process_speaker_sample(input),
                            )
                        };
                        buffer[base + c] = old_s * inv + new_s * alpha;
                    }
                }

                self.fade_pos += 1;
                if self.fade_pos >= self.crossfade_frames {
                    self.fading = false;
                    self.active_bank = nxt_idx;
                }
            } else {
                let nxt_banks = &mut self.banks[nxt_idx];
                for c in 0..ch_count {
                    let input = buffer[base + c];
                    buffer[base + c] = if is_lfe_channel(self.channels, c) {
                        nxt_banks[c].process_lfe_sample(input)
                    } else {
                        nxt_banks[c].process_speaker_sample(input)
                    };
                }
            }
            clipped |= self.apply_fx_and_limit_frame(&mut buffer[base..base + ch_count]);
        }

        clipped
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::f32::consts::TAU;

    use super::*;
    use crate::profile::{EqMode, FxEffects, ProfileId};

    const SR: u32 = 48_000;

    fn make_profile(preamp_db: f32, bands: Vec<Band>) -> Profile {
        Profile {
            id: ProfileId("test".into()),
            name: "Test".into(),
            preamp_db,
            mode: EqMode::Parametric,
            bands,
            effects: FxEffects::default(),
            swap_lr: false,
            balance: 0.0,
            limiter_enabled: true,
            night_mode: false,
            channel_overrides: HashMap::new(),
        }
    }

    /// Mesure le gain en dB d'un processeur sur une sinusoïde pure de fréquence `freq_hz`
    /// (amplitude faible 0.1 pour rester loin du seuil du limiteur).
    fn measure_gain_db(profile: &Profile, freq_hz: f32) -> f32 {
        let compiled = CompiledProfile::compile(profile, SR as f32, 0.0, false, true);
        let shared = shared_profile(compiled);
        let mut proc = EqProcessor::new(1, SR, shared);

        let total_samples = SR as usize; // 1 seconde
        let settle = total_samples / 2;
        let amp = 0.1_f32;
        let mut buf: Vec<f32> = (0..total_samples)
            .map(|n| amp * (TAU * freq_hz * (n as f32) / (SR as f32)).sin())
            .collect();

        let in_rms = rms(&buf[settle..]);
        proc.process_interleaved(&mut buf);
        let out_rms = rms(&buf[settle..]);

        20.0 * (out_rms / in_rms).log10()
    }

    fn rms(slice: &[f32]) -> f32 {
        let sum_sq: f32 = slice.iter().map(|&x| x * x).sum();
        (sum_sq / slice.len() as f32).sqrt()
    }

    #[test]
    fn peaking_filter_boosts_and_cuts_at_center_frequency() {
        let boost = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::Peaking,
                freq_hz: 1000.0,
                gain_db: 6.0,
                q: 1.4,
                enabled: true,
            }],
        );
        let g_center = measure_gain_db(&boost, 1000.0);
        let g_low = measure_gain_db(&boost, 100.0);
        let g_high = measure_gain_db(&boost, 10_000.0);

        assert!((g_center - 6.0).abs() < 0.25, "attendu ~+6 dB, obtenu {g_center}");
        assert!(g_low.abs() < 0.3, "100 Hz ne devrait pas bouger : {g_low}");
        assert!(g_high.abs() < 0.3, "10 kHz ne devrait pas bouger : {g_high}");

        let cut = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::Peaking,
                freq_hz: 1000.0,
                gain_db: -6.0,
                q: 1.4,
                enabled: true,
            }],
        );
        let g_cut = measure_gain_db(&cut, 1000.0);
        assert!((g_cut + 6.0).abs() < 0.25, "attendu ~-6 dB, obtenu {g_cut}");
    }

    #[test]
    fn low_shelf_and_high_shelf_responses() {
        let low_shelf = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::LowShelf,
                freq_hz: 200.0,
                gain_db: 6.0,
                q: 0.707,
                enabled: true,
            }],
        );
        assert!((measure_gain_db(&low_shelf, 40.0) - 6.0).abs() < 0.5);
        assert!(measure_gain_db(&low_shelf, 4000.0).abs() < 0.3);

        let high_shelf = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::HighShelf,
                freq_hz: 4000.0,
                gain_db: 6.0,
                q: 0.707,
                enabled: true,
            }],
        );
        assert!((measure_gain_db(&high_shelf, 14_000.0) - 6.0).abs() < 0.8);
        assert!(measure_gain_db(&high_shelf, 200.0).abs() < 0.3);
    }

    #[test]
    fn low_pass_high_pass_and_notch_responses() {
        let lp = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::LowPass,
                freq_hz: 500.0,
                gain_db: 0.0,
                q: 0.707,
                enabled: true,
            }],
        );
        assert!(measure_gain_db(&lp, 100.0).abs() < 0.3);
        assert!(measure_gain_db(&lp, 4000.0) < -20.0);

        let hp = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::HighPass,
                freq_hz: 2000.0,
                gain_db: 0.0,
                q: 0.707,
                enabled: true,
            }],
        );
        assert!(measure_gain_db(&hp, 8000.0).abs() < 0.3);
        assert!(measure_gain_db(&hp, 200.0) < -20.0);

        let notch = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::Notch,
                freq_hz: 1000.0,
                gain_db: 0.0,
                q: 4.0,
                enabled: true,
            }],
        );
        assert!(measure_gain_db(&notch, 1000.0) < -25.0);
        assert!(measure_gain_db(&notch, 200.0).abs() < 0.3);
    }

    #[test]
    fn preamp_and_gain_clamping() {
        let preamp_only = make_profile(-6.0, vec![]);
        let g = measure_gain_db(&preamp_only, 1000.0);
        assert!((g + 6.0).abs() < 0.1);

        // +30 dB doit être plafonné à +15 dB.
        let extreme = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::Peaking,
                freq_hz: 1000.0,
                gain_db: 30.0,
                q: 1.4,
                enabled: true,
            }],
        );
        let g_clamped = measure_gain_db(&extreme, 1000.0);
        assert!(
            (g_clamped - 15.0).abs() < 0.4,
            "attendu ~+15 dB (clamped), obtenu {g_clamped}"
        );
    }

    #[test]
    fn multichannel_51_treats_lfe_independently() {
        // Profil avec -12 dB de preamp sur les enceintes, mais +6 dB dédié au caisson (LFE).
        let profile = make_profile(-12.0, vec![]);
        let compiled = CompiledProfile::compile(&profile, SR as f32, 6.0, false, true);
        let shared = shared_profile(compiled);
        let mut proc = EqProcessor::new(6, SR, shared);

        // 1 frame de 6 canaux à 0.1
        let mut frame = [0.1_f32; 6];
        proc.process_interleaved(&mut frame);

        let expected_speaker = 0.1 * db_to_linear(-12.0);
        let expected_lfe = 0.1 * db_to_linear(6.0);

        for (c, &sample) in frame.iter().enumerate() {
            if c == 3 {
                assert!(
                    (sample - expected_lfe).abs() < 1e-4,
                    "LFE attendu {expected_lfe}, obtenu {sample}"
                );
            } else {
                assert!(
                    (sample - expected_speaker).abs() < 1e-4,
                    "canal {c} attendu {expected_speaker}, obtenu {sample}"
                );
            }
        }
    }

    #[test]
    fn lock_free_arc_swap_crossfades_without_click() {
        let flat = CompiledProfile::flat();
        let shared = shared_profile(flat);
        let mut proc = EqProcessor::new(2, SR, Arc::clone(&shared));

        // 1er buffer en plat (signal DC constant 0.2 pour détecter tout saut brutal).
        let mut buf1 = vec![0.2_f32; 256 * 2];
        proc.process_interleaved(&mut buf1);
        let last_before = buf1[buf1.len() - 2];

        // Publication d'un nouveau profil à +6 dB via ArcSwap.
        let boosted = make_profile(6.0, vec![]);
        shared.store(Arc::new(CompiledProfile::compile(
            &boosted, SR as f32, 0.0, false, true,
        )));

        let mut buf2 = vec![0.2_f32; 512 * 2];
        proc.process_interleaved(&mut buf2);

        // Le tout premier échantillon du fondu (alpha = 0) doit être continu avec `last_before`.
        assert!((buf2[0] - last_before).abs() < 1e-3);
        // En fin de buffer (après le fondu de ~240 frames), on atteint le nouveau niveau +6 dB.
        let expected_after = 0.2 * db_to_linear(6.0);
        assert!((buf2[buf2.len() - 2] - expected_after).abs() < 1e-3);
    }

    #[test]
    fn fx_effects_clarity_bass_dynamic_and_ambience() {
        // Clarté booste les aigus (8 kHz)
        let mut p_clarity = make_profile(0.0, vec![]);
        p_clarity.effects.clarity = 8.0;
        assert!(measure_gain_db(&p_clarity, 8000.0) > 3.0);

        // Amplification des basses booste les graves (50 Hz)
        let mut p_bass = make_profile(0.0, vec![]);
        p_bass.effects.bass_boost = 8.0;
        assert!(measure_gain_db(&p_bass, 50.0) > 4.0);

        // Boost dynamique relève un signal faible (1 kHz)
        let mut p_dyn = make_profile(0.0, vec![]);
        p_dyn.effects.dynamic_boost = 8.0;
        assert!(measure_gain_db(&p_dyn, 1000.0) > 2.0);

        // Ambiance élargit un signal stéréo asymétrique sans NaN ni saturation
        let mut p_amb = make_profile(0.0, vec![]);
        p_amb.effects.ambience = 7.0;
        let compiled = CompiledProfile::compile(&p_amb, SR as f32, 0.0, false, true);
        let mut proc = EqProcessor::new(2, SR, shared_profile(compiled));
        let mut buf = vec![0.0_f32; 2048 * 2];
        for i in 0..2048 {
            buf[i * 2] = 0.2 * (TAU * 440.0 * (i as f32) / (SR as f32)).sin();
            buf[i * 2 + 1] = 0.0;
        }
        proc.process_interleaved(&mut buf);
        // Le canal droit reçoit désormais des réflexions/largeur stéréo
        let right_energy: f32 = buf.iter().skip(1).step_by(2).map(|x| x.abs()).sum();
        assert!(right_energy > 1.0);
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn swap_lr_exchanges_left_and_right_channels() {
        let mut p = make_profile(0.0, vec![]);
        p.swap_lr = true;
        let compiled = CompiledProfile::compile(&p, SR as f32, 0.0, false, true);
        let mut proc = EqProcessor::new(2, SR, shared_profile(compiled));
        let mut buf = vec![0.25_f32, -0.5_f32, 0.1_f32, 0.4_f32];
        proc.process_interleaved(&mut buf);
        assert!((buf[0] - (-0.5)).abs() < 1e-5);
        assert!((buf[1] - 0.25).abs() < 1e-5);
        assert!((buf[2] - 0.4).abs() < 1e-5);
        assert!((buf[3] - 0.1).abs() < 1e-5);
    }

    #[test]
    fn balance_attenuates_opposite_channel() {
        let mut p_left = make_profile(0.0, vec![]);
        p_left.balance = -1.0;
        let mut proc_l = EqProcessor::new(
            2,
            SR,
            shared_profile(CompiledProfile::compile(&p_left, SR as f32, 0.0, false, true)),
        );
        let mut buf_l = vec![0.4_f32, 0.4_f32];
        proc_l.process_interleaved(&mut buf_l);
        assert!((buf_l[0] - 0.4).abs() < 1e-5);
        assert!(buf_l[1].abs() < 1e-5);

        let mut p_right = make_profile(0.0, vec![]);
        p_right.balance = 0.5;
        let mut proc_r = EqProcessor::new(
            2,
            SR,
            shared_profile(CompiledProfile::compile(&p_right, SR as f32, 0.0, false, true)),
        );
        let mut buf_r = vec![0.4_f32, 0.4_f32];
        proc_r.process_interleaved(&mut buf_r);
        assert!((buf_r[0] - 0.2).abs() < 1e-5);
        assert!((buf_r[1] - 0.4).abs() < 1e-5);
    }

    #[test]
    fn auto_headroom_reduces_preamp_only_when_enabled_with_limiter() {
        let mut p = make_profile(
            0.0,
            vec![Band {
                kind: BandKind::Peaking,
                freq_hz: 100.0,
                gain_db: 10.0,
                q: 1.4,
                enabled: true,
            }],
        );
        p.effects.bass_boost = 6.0;

        let with_hr = CompiledProfile::compile_with_options(&p, SR as f32, 0.0, false, true, true);
        let without_hr =
            CompiledProfile::compile_with_options(&p, SR as f32, 0.0, false, true, false);
        let no_limiter =
            CompiledProfile::compile_with_options(&p, SR as f32, 0.0, false, false, true);

        assert!(with_hr.headroom_linear < 0.7, "auto-headroom doit atténuer en amont du limiteur");
        assert!((without_hr.headroom_linear - 1.0).abs() < 1e-5);
        assert!((no_limiter.headroom_linear - 1.0).abs() < 1e-5);
    }
}
