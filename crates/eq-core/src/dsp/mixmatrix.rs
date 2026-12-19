//! Matrices de mixage multicanaux entre le format de la source et celui de chaque sortie
//! (Section 19.1 : stéréo, 5.1, 7.1, mono, ou nombre de canaux quelconque).
//!
//! Ordre standard Windows / SMPTE :
//! - 2 ch (Stéréo) : `[0: FL, 1: FR]`
//! - 6 ch (5.1)    : `[0: FL, 1: FR, 2: FC, 3: LFE, 4: BL, 5: BR]`
//! - 8 ch (7.1)    : `[0: FL, 1: FR, 2: FC, 3: LFE, 4: BL, 5: BR, 6: SL, 7: SR]`

use std::f32::consts::FRAC_1_SQRT_2;

/// Index du canal caisson de basses (LFE) en 5.1 et 7.1 (ordre Windows / SMPTE).
pub const LFE_CHANNEL_INDEX: usize = 3;

/// Retourne `true` si l'index correspond au canal LFE pour ce nombre de canaux.
#[inline]
pub fn is_lfe_channel(channels: u16, ch_idx: usize) -> bool {
    channels >= 6 && ch_idx == LFE_CHANNEL_INDEX
}

/// Matrice de mixage linéaire pré-calculée (construite hors du callback audio).
#[derive(Clone, Debug)]
pub struct MixMatrix {
    in_channels: usize,
    out_channels: usize,
    /// Stockage ligne par ligne : `weights[out_ch * in_channels + in_ch]`.
    weights: Vec<f32>,
}

impl MixMatrix {
    /// Construit la matrice adaptée entre `in_channels` et `out_channels`.
    pub fn new(in_channels: u16, out_channels: u16) -> Self {
        let in_ch = usize::from(in_channels.max(1));
        let out_ch = usize::from(out_channels.max(1));
        let mut weights = vec![0.0_f32; out_ch * in_ch];

        let mut set = |out_idx: usize, in_idx: usize, gain: f32| {
            if out_idx < out_ch && in_idx < in_ch {
                weights[out_idx * in_ch + in_idx] = gain;
            }
        };

        match (in_ch, out_ch) {
            // Identité : même nombre de canaux.
            (n, m) if n == m => {
                for i in 0..n {
                    set(i, i, 1.0);
                }
            }
            // Mono -> Stéréo / Surround : envoie sur FL et FR (ou FC si présent).
            (1, 2) => {
                set(0, 0, 1.0);
                set(1, 0, 1.0);
            }
            (1, 6) | (1, 8) => {
                // En 5.1 / 7.1, le mono va sur FL et FR à -3 dB pour préserver l'énergie.
                set(0, 0, FRAC_1_SQRT_2);
                set(1, 0, FRAC_1_SQRT_2);
            }
            // Stéréo -> Mono.
            (2, 1) => {
                set(0, 0, 0.5);
                set(0, 1, 0.5);
            }
            // Stéréo -> 5.1 ou 7.1 : conserve l'image stéréo sur FL et FR, LFE silencieux par défaut.
            (2, 6) | (2, 8) => {
                set(0, 0, 1.0);
                set(1, 1, 1.0);
            }
            // 5.1 -> Stéréo (downmix standard ITU-R BS.775).
            (6, 2) => {
                // FL + 0.707*FC + 0.707*BL
                set(0, 0, 1.0);
                set(0, 2, FRAC_1_SQRT_2);
                set(0, 4, FRAC_1_SQRT_2);
                // FR + 0.707*FC + 0.707*BR
                set(1, 1, 1.0);
                set(1, 2, FRAC_1_SQRT_2);
                set(1, 5, FRAC_1_SQRT_2);
            }
            // 7.1 -> Stéréo (downmix standard avec canaux latéraux SL/SR).
            (8, 2) => {
                set(0, 0, 1.0);
                set(0, 2, FRAC_1_SQRT_2);
                set(0, 4, FRAC_1_SQRT_2);
                set(0, 6, FRAC_1_SQRT_2);

                set(1, 1, 1.0);
                set(1, 2, FRAC_1_SQRT_2);
                set(1, 5, FRAC_1_SQRT_2);
                set(1, 7, FRAC_1_SQRT_2);
            }
            // 7.1 -> 5.1 : replie les latéraux (SL/SR) dans les arrières (BL/BR) à -3 dB.
            (8, 6) => {
                set(0, 0, 1.0); // FL
                set(1, 1, 1.0); // FR
                set(2, 2, 1.0); // FC
                set(3, 3, 1.0); // LFE
                set(4, 4, FRAC_1_SQRT_2); // BL
                set(4, 6, FRAC_1_SQRT_2); // SL -> BL
                set(5, 5, FRAC_1_SQRT_2); // BR
                set(5, 7, FRAC_1_SQRT_2); // SR -> BR
            }
            // 5.1 -> 7.1 : copie directe des 6 canaux, SL/SR silencieux.
            (6, 8) => {
                for i in 0..6 {
                    set(i, i, 1.0);
                }
            }
            // Repli générique : copie 1:1 jusqu'au minimum des deux formats.
            (n, m) => {
                let common = n.min(m);
                for i in 0..common {
                    set(i, i, 1.0);
                }
            }
        }

        Self {
            in_channels: in_ch,
            out_channels: out_ch,
            weights,
        }
    }

    pub fn in_channels(&self) -> u16 {
        self.in_channels as u16
    }

    pub fn out_channels(&self) -> u16 {
        self.out_channels as u16
    }

    /// Retourne `true` si la matrice est une simple identité (aucun remixage requis).
    pub fn is_identity(&self) -> bool {
        if self.in_channels != self.out_channels {
            return false;
        }
        for r in 0..self.out_channels {
            for c in 0..self.in_channels {
                let expected = if r == c { 1.0 } else { 0.0 };
                if (self.weights[r * self.in_channels + c] - expected).abs() > 1e-6 {
                    return false;
                }
            }
        }
        true
    }

    /// Mixe une frame unique (`input.len() >= in_channels`, `output.len() >= out_channels`).
    /// Zéro allocation.
    #[inline]
    pub fn mix_frame(&self, input: &[f32], output: &mut [f32]) {
        for (out_ch, out_sample) in output.iter_mut().take(self.out_channels).enumerate() {
            let row_offset = out_ch * self.in_channels;
            let mut sum = 0.0_f32;
            for (in_ch, &in_sample) in input.iter().take(self.in_channels).enumerate() {
                sum += self.weights[row_offset + in_ch] * in_sample;
            }
            *out_sample = sum;
        }
    }

    /// Mixe un buffer entrelacé complet sans allocation.
    /// Retourne le nombre de frames traitées.
    pub fn mix_buffer(&self, input: &[f32], output: &mut [f32]) -> usize {
        let frames = (input.len() / self.in_channels).min(output.len() / self.out_channels);
        for f in 0..frames {
            let in_slice = &input[f * self.in_channels..(f + 1) * self.in_channels];
            let out_slice = &mut output[f * self.out_channels..(f + 1) * self.out_channels];
            self.mix_frame(in_slice, out_slice);
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_matrix_copies_all_channels() {
        let m = MixMatrix::new(6, 6);
        assert!(m.is_identity());
        let input = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        let mut output = [0.0; 6];
        m.mix_frame(&input, &mut output);
        assert_eq!(output, input);
    }

    #[test]
    fn downmix_51_to_stereo_follows_itu_r_bs775() {
        let m = MixMatrix::new(6, 2);
        // [FL, FR, FC, LFE, BL, BR]
        let input = [0.5, 0.2, 1.0, 0.9, 0.4, 0.6];
        let mut out = [0.0; 2];
        m.mix_frame(&input, &mut out);

        let expected_l = 0.5 + FRAC_1_SQRT_2 * 1.0 + FRAC_1_SQRT_2 * 0.4;
        let expected_r = 0.2 + FRAC_1_SQRT_2 * 1.0 + FRAC_1_SQRT_2 * 0.6;
        assert!((out[0] - expected_l).abs() < 1e-5);
        assert!((out[1] - expected_r).abs() < 1e-5);
    }

    #[test]
    fn downmix_71_to_51_folds_side_channels_into_back() {
        let m = MixMatrix::new(8, 6);
        // [FL, FR, FC, LFE, BL, BR, SL, SR]
        let input = [0.1, 0.2, 0.3, 0.4, 1.0, 0.0, 0.0, 1.0];
        let mut out = [0.0; 6];
        m.mix_frame(&input, &mut out);

        assert!((out[0] - 0.1).abs() < 1e-6);
        assert!((out[1] - 0.2).abs() < 1e-6);
        assert!((out[2] - 0.3).abs() < 1e-6);
        assert!((out[3] - 0.4).abs() < 1e-6);
        assert!((out[4] - FRAC_1_SQRT_2).abs() < 1e-5);
        assert!((out[5] - FRAC_1_SQRT_2).abs() < 1e-5);
    }

    #[test]
    fn upmix_stereo_to_51_routes_front_and_leaves_lfe_silent() {
        let m = MixMatrix::new(2, 6);
        let input = [0.75, -0.5];
        let mut out = [0.0; 6];
        m.mix_frame(&input, &mut out);
        assert_eq!(out, [0.75, -0.5, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn lfe_index_detection() {
        assert!(!is_lfe_channel(2, 0));
        assert!(!is_lfe_channel(2, 1));
        assert!(!is_lfe_channel(6, 2));
        assert!(is_lfe_channel(6, 3));
        assert!(is_lfe_channel(8, 3));
    }
}
