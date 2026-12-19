//! Rééchantillonnage et correction adaptative de dérive d'horloge (Section 4.1 & Étape 9).
//!
//! Deux cartes son ont toujours des horloges légèrement différentes (ex. ±50 ppm).
//! [`ClockDriftController`] observe le niveau de remplissage du `ringbuf` (cible 50 %)
//! et calcule un facteur de correction très doux (`±0.5 %`) appliqué soit par un
//! rééchantillonneur `rubato` (lorsque les fréquences nominales diffèrent, ex. 44,1 ↔ 48 kHz),
//! soit par une interpolation linéaire fractionnaire ultra-légère sans allocation.

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use crate::{Error, Result};

/// Contrôleur proportionnel doux de dérive d'horloge basé sur le remplissage d'un `ringbuf`.
#[derive(Clone, Debug)]
pub struct ClockDriftController {
    base_ratio: f64,
    current_ratio: f64,
    max_adjust: f64,
}

impl ClockDriftController {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let base_ratio = (out_rate.max(1) as f64) / (in_rate.max(1) as f64);
        Self {
            base_ratio,
            current_ratio: base_ratio,
            max_adjust: 0.005, // ±0.5 % max (inaudible, largement suffisant pour toute dérive quartz)
        }
    }

    /// Met à jour le ratio en fonction du taux de remplissage (`0.0..=1.0`, cible = `0.5`).
    #[inline]
    pub fn update(&mut self, fill_ratio: f64) -> f64 {
        let err = (fill_ratio.clamp(0.0, 1.0) - 0.5).clamp(-0.5, 0.5);
        // Si le tampon se remplit (> 0.5), on consomme légèrement plus vite (ratio < base).
        // Si le tampon se vide (< 0.5), on consomme légèrement moins vite (ratio > base).
        let adjust = (-err * 0.01).clamp(-self.max_adjust, self.max_adjust);
        let target = self.base_ratio * (1.0 + adjust);
        // Lissage exponentiel pour éviter toute variation brusque de hauteur tonale.
        self.current_ratio += (target - self.current_ratio) * 0.05;
        self.current_ratio
    }

    #[inline]
    pub fn ratio(&self) -> f64 {
        self.current_ratio
    }
}

/// Rééchantillonneur adaptatif basé sur `rubato::SincFixedIn` pour convertir entre
/// fréquences d'échantillonnage différentes (ex. 44,1 / 48 / 96 / 192 kHz) et absorber
/// la dérive d'horloge entre la capture et chaque sortie.
pub struct AdaptiveResampler {
    resampler: SincFixedIn<f32>,
    channels: usize,
    chunk_in_frames: usize,
    in_deinterleaved: Vec<Vec<f32>>,
    out_deinterleaved: Vec<Vec<f32>>,
    controller: ClockDriftController,
}

impl AdaptiveResampler {
    /// Initialise le rééchantillonneur **hors du callback audio**.
    pub fn new(in_rate: u32, out_rate: u32, channels: u16, chunk_in_frames: usize) -> Result<Self> {
        let ch = usize::from(channels.max(1));
        let chunk = chunk_in_frames.max(64);
        let controller = ClockDriftController::new(in_rate, out_rate);

        let params = SincInterpolationParameters {
            sinc_len: 64,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };

        let resampler = SincFixedIn::<f32>::new(
            controller.ratio(),
            1.1, // marge pour ajustement adaptatif
            params,
            chunk,
            ch,
        )
        .map_err(|e| Error::Audio(format!("rubato SincFixedIn::new : {e}")))?;

        let max_out = resampler.output_frames_max();
        let in_deinterleaved = vec![vec![0.0_f32; chunk]; ch];
        let out_deinterleaved = vec![vec![0.0_f32; max_out]; ch];

        Ok(Self {
            resampler,
            channels: ch,
            chunk_in_frames: chunk,
            in_deinterleaved,
            out_deinterleaved,
            controller,
        })
    }

    pub fn chunk_in_frames(&self) -> usize {
        self.chunk_in_frames
    }

    /// Ajuste le ratio selon le remplissage du `ringbuf` (`0.0..=1.0`).
    pub fn update_drift(&mut self, fill_ratio: f64) {
        let next_ratio = self.controller.update(fill_ratio);
        let _ = self.resampler.set_resample_ratio(next_ratio, true);
    }

    /// Rééchantillonne `chunk_in_frames` entrelacées dans `output_interleaved`.
    /// Retourne le nombre de frames écrites dans `output_interleaved`.
    /// Zéro allocation grâce aux tampons internes pré-alloués.
    pub fn process_interleaved(
        &mut self,
        input_interleaved: &[f32],
        output_interleaved: &mut [f32],
    ) -> Result<usize> {
        let expected = self.chunk_in_frames * self.channels;
        if input_interleaved.len() < expected {
            return Ok(0);
        }

        for f in 0..self.chunk_in_frames {
            let base = f * self.channels;
            for c in 0..self.channels {
                self.in_deinterleaved[c][f] = input_interleaved[base + c];
            }
        }

        let (_, out_frames) = self
            .resampler
            .process_into_buffer(&self.in_deinterleaved, &mut self.out_deinterleaved, None)
            .map_err(|e| Error::Audio(format!("rubato process : {e}")))?;

        let writable_frames = out_frames.min(output_interleaved.len() / self.channels);
        for f in 0..writable_frames {
            let base = f * self.channels;
            for c in 0..self.channels {
                output_interleaved[base + c] = self.out_deinterleaved[c][f];
            }
        }

        Ok(writable_frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_drift_controller_nudges_ratio_in_right_direction() {
        let mut ctrl = ClockDriftController::new(48_000, 48_000);
        assert!((ctrl.ratio() - 1.0).abs() < 1e-9);

        // Tampon trop plein -> ratio < 1.0 pour consommer plus vite
        let r_high = ctrl.update(0.9);
        assert!(r_high < 1.0);

        // Tampon presque vide -> ratio remonte au-dessus de 1.0
        let mut ctrl2 = ClockDriftController::new(48_000, 48_000);
        let r_low = ctrl2.update(0.1);
        assert!(r_low > 1.0);
    }

    #[test]
    fn adaptive_resampler_converts_44100_to_48000() {
        let mut rs = AdaptiveResampler::new(44_100, 48_000, 2, 256).unwrap();
        let input = vec![0.25_f32; 256 * 2];
        let mut output = vec![0.0_f32; 512 * 2];

        let out_frames = rs.process_interleaved(&input, &mut output).unwrap();
        // 256 * (48000 / 44100) ≈ 278 frames
        assert!(
            (240..=320).contains(&out_frames),
            "frames produites inattendues : {out_frames}"
        );
    }
}
