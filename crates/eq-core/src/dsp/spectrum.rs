//! Analyseur de spectre FFT temps réel (Section 4.2 & Étape 11).
//! Actif **uniquement** lorsque la fenêtre UI est ouverte (zéro coût CPU fenêtre fermée).

use std::f32::consts::TAU;
use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

/// Nombre de barres de spectre logarithmiques envoyées au front (20 Hz -> 20 kHz).
pub const SPECTRUM_BINS: usize = 64;

/// Taille de fenêtre FFT (2048 échantillons ≈ 42 ms à 48 kHz).
pub const FFT_SIZE: usize = 2048;

/// Analyseur FFT pré-alloué (exécuté sur le thread spectre, jamais dans un callback audio).
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    time_buf: Vec<f32>,
    freq_buf: Vec<realfft::num_complex::Complex<f32>>,
    scratch: Vec<realfft::num_complex::Complex<f32>>,
    smoothed: [f32; SPECTRUM_BINS],
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let freq_buf = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();

        // Fenêtre de Hann pour limiter les fuites spectrales.
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (TAU * i as f32 / (FFT_SIZE - 1) as f32).cos()))
            .collect();

        Self {
            fft,
            window,
            time_buf: vec![0.0_f32; FFT_SIZE],
            freq_buf,
            scratch,
            smoothed: [0.0; SPECTRUM_BINS],
        }
    }

    /// Calcule les `SPECTRUM_BINS` barres normalisées (`0.0..=1.0`) à partir de `FFT_SIZE`
    /// échantillons mono (ou moyennés).
    pub fn analyze(&mut self, mono_samples: &[f32], sample_rate: u32) -> [f32; SPECTRUM_BINS] {
        let len = mono_samples.len().min(FFT_SIZE);
        for i in 0..len {
            self.time_buf[i] = mono_samples[i] * self.window[i];
        }
        if len < FFT_SIZE {
            self.time_buf[len..].fill(0.0);
        }

        if self
            .fft
            .process_with_scratch(&mut self.time_buf, &mut self.freq_buf, &mut self.scratch)
            .is_err()
        {
            return self.smoothed;
        }

        let sr = sample_rate.max(1) as f32;
        let bin_hz = sr / (FFT_SIZE as f32);
        let max_bin = self.freq_buf.len().saturating_sub(1);

        for b in 0..SPECTRUM_BINS {
            let t0 = b as f32 / SPECTRUM_BINS as f32;
            let t1 = (b + 1) as f32 / SPECTRUM_BINS as f32;
            let f0 = 20.0 * 1000.0_f32.powf(t0);
            let f1 = 20.0 * 1000.0_f32.powf(t1);

            let idx0 = ((f0 / bin_hz).floor() as usize).clamp(1, max_bin);
            let idx1 = ((f1 / bin_hz).ceil() as usize).clamp(idx0, max_bin);

            let mut peak = 0.0_f32;
            for k in idx0..=idx1 {
                let mag = self.freq_buf[k].norm() / (FFT_SIZE as f32 * 0.5);
                if mag > peak {
                    peak = mag;
                }
            }

            // Conversion dBFS (-72 dB .. 0 dB) -> 0.0 .. 1.0
            let db = 20.0 * peak.max(1e-6).log10();
            let norm = ((db + 72.0) / 72.0).clamp(0.0, 1.0);
            // Attaque rapide, relâchement doux
            let alpha = if norm > self.smoothed[b] { 0.45 } else { 0.18 };
            self.smoothed[b] += (norm - self.smoothed[b]) * alpha;
        }

        self.smoothed
    }
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_detects_1khz_sine_peak() {
        let mut analyzer = SpectrumAnalyzer::new();
        let sr = 48_000u32;
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|n| 0.5 * (TAU * 1000.0 * n as f32 / sr as f32).sin())
            .collect();

        // Quelques passes pour laisser le lissage monter
        let mut bins = [0.0; SPECTRUM_BINS];
        for _ in 0..8 {
            bins = analyzer.analyze(&samples, sr);
        }

        let (peak_idx, &peak_val) = bins
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();

        // 1 kHz sur échelle log 20..20000 Hz : log10(1000/20)/log10(1000) = 1.699/3 ≈ 0.566 -> bin ~36
        assert!(
            (34..=38).contains(&peak_idx),
            "pic attendu autour du bin 36, obtenu bin {peak_idx}"
        );
        assert!(peak_val > 0.7, "amplitude du pic trop faible : {peak_val}");
    }
}
