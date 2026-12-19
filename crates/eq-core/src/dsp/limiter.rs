//! Limiteur soft-clip en fin de chaîne pour éviter la saturation numérique (Section 4.4).
//! Zéro allocation, zéro verrou : utilisable directement dans un callback audio.

/// Limiteur dynamique d'enveloppe transparent (attaque instantanée, relâchement doux ~80 ms)
/// avec mode échantillon `process_sample` de compatibilité.
/// Préserve la forme d'onde sans distorsion harmonique (« fuzz ») même lors de forts boosts EQ.
#[derive(Clone, Copy, Debug)]
pub struct SoftLimiter {
    /// Seuil linéaire à partir duquel la compression douce s'applique (ex. 0.85 ≈ -1.4 dBFS).
    threshold: f32,
    /// Plafond linéaire maximal jamais dépassé (ex. 0.96 ≈ -0.35 dBFS).
    ceiling: f32,
    /// Active ou désactive le limiteur (réglage par preset).
    pub enabled: bool,
    /// Enveloppe crête courante (état interne pour `process_frame`, zéro allocation).
    env: f32,
    /// Coefficient exponentiel de relâchement par frame (~80 ms).
    release_coeff: f32,
}

impl Default for SoftLimiter {
    fn default() -> Self {
        Self::new(0.85, 0.96)
    }
}

impl SoftLimiter {
    pub fn new(threshold: f32, ceiling: f32) -> Self {
        let threshold = threshold.clamp(0.1, 0.98);
        let ceiling = ceiling.clamp(threshold + 0.01, 1.0);
        // Relâchement doux par défaut ~220 ms à 48 kHz (évite tout effet de pompage).
        let release_coeff = (-1.0_f32 / (48_000.0 * 0.220)).exp();
        Self {
            threshold,
            ceiling,
            enabled: true,
            env: 0.0,
            release_coeff,
        }
    }

    /// Ajuste le temps de relâchement (~220 ms) à la fréquence d'échantillonnage réelle.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = (sample_rate.max(8_000)) as f32;
        self.release_coeff = (-1.0_f32 / (sr * 0.220)).exp();
    }

    /// Limite une frame multicanale complète (stéréo / 5.1 / 7.1) par réduction de gain
    /// d'enveloppe transparente (zéro allocation, zéro distorsion harmonique).
    #[inline]
    pub fn process_frame(&mut self, frame: &mut [f32]) -> bool {
        let mut peak = 0.0_f32;
        let mut had_non_finite = false;
        for s in frame.iter_mut() {
            if !s.is_finite() {
                *s = 0.0;
                had_non_finite = true;
            } else {
                let a = s.abs();
                if a > peak {
                    peak = a;
                }
            }
        }

        if !self.enabled {
            self.env = 0.0;
            return had_non_finite || peak > 1.0;
        }

        // Attaque instantanée (attrape toute crête), relâchement doux (~80 ms) sans pompage.
        if peak > self.env {
            self.env = peak;
        } else {
            self.env = peak + (self.env - peak) * self.release_coeff;
        }

        if self.env > self.ceiling {
            let gain = self.ceiling / self.env;
            for s in frame.iter_mut() {
                *s *= gain;
            }
            true
        } else {
            had_non_finite
        }
    }

    /// Traite un échantillon unique sans allocation.
    /// Retourne `(échantillon_traité, limiteur_déclenché)`.
    #[inline]
    pub fn process_sample(&self, sample: f32) -> (f32, bool) {
        if !sample.is_finite() {
            return (0.0, true);
        }
        if !self.enabled {
            return (sample, sample.abs() > 1.0);
        }

        let abs = sample.abs();
        if abs <= self.threshold {
            return (sample, false);
        }

        let headroom = self.ceiling - self.threshold;
        let excess = abs - self.threshold;
        let compressed = self.threshold + headroom * (excess / headroom).tanh();
        (compressed.copysign(sample), true)
    }

    /// Traite un buffer entrelacé en place. Retourne `true` si le limiteur s'est déclenché.
    #[inline]
    pub fn process_in_place(&self, buffer: &mut [f32]) -> bool {
        let mut clipped = false;
        for s in buffer.iter_mut() {
            let (out, trig) = self.process_sample(*s);
            *s = out;
            clipped |= trig;
        }
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_below_threshold() {
        let lim = SoftLimiter::default();
        for &x in &[-0.8, -0.5, 0.0, 0.25, 0.84] {
            let (y, triggered) = lim.process_sample(x);
            assert!(!triggered);
            assert!((y - x).abs() < 1e-6);
        }
    }

    #[test]
    fn bounds_large_signals_and_preserves_sign() {
        let lim = SoftLimiter::default();
        for &x in &[1.0, 2.0, 10.0, -1.5, -10.0] {
            let (y, triggered) = lim.process_sample(x);
            assert!(triggered);
            assert!(y.abs() <= 0.99 + 1e-6, "y={y} dépasse le plafond");
            assert_eq!(y.signum(), x.signum());
        }
    }

    #[test]
    fn sanitizes_non_finite_samples() {
        let lim = SoftLimiter::default();
        assert_eq!(lim.process_sample(f32::NAN), (0.0, true));
        assert_eq!(lim.process_sample(f32::INFINITY), (0.0, true));
        assert_eq!(lim.process_sample(f32::NEG_INFINITY), (0.0, true));
    }

    #[test]
    fn disabled_limiter_passes_through() {
        let mut lim = SoftLimiter::default();
        lim.enabled = false;
        let (y, trig) = lim.process_sample(1.5);
        assert_eq!(y, 1.5);
        assert!(trig);
    }
}
