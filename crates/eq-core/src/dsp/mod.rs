//! Traitement numérique du signal (DSP) : chaîne de biquads multicanaux, matrices de mixage,
//! limiteur soft-clip, ligne à retard et spectre FFT.

pub mod biquad_chain;
pub mod delay;
pub mod limiter;
pub mod mixmatrix;
pub mod spectrum;

pub use biquad_chain::{
    CompiledProfile, EqProcessor, MAX_BAND_GAIN_DB, MAX_BANDS, SharedProfile, db_to_linear,
    shared_profile,
};
pub use delay::{DelayLine, MAX_DELAY_MS};
pub use limiter::SoftLimiter;
pub use mixmatrix::{LFE_CHANNEL_INDEX, MixMatrix, is_lfe_channel};
pub use spectrum::{FFT_SIZE, SPECTRUM_BINS, SpectrumAnalyzer};
