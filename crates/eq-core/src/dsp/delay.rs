//! Ligne à retard multicanal réglable par sortie (0 à 300 ms) pour compenser la latence
//! Bluetooth en mode multi-sortie (Section 4.1 & 9).
//! Pré-allouée hors thread audio : zéro allocation dans `process_interleaved`.

/// Délai maximal supporté en millisecondes.
pub const MAX_DELAY_MS: f32 = 300.0;

/// Ligne à retard circulaire multicanal (buffers entrelacés).
pub struct DelayLine {
    channels: usize,
    sample_rate: u32,
    max_delay_frames: usize,
    /// Tampon circulaire pré-alloué de `(max_delay_frames + 1) * channels` échantillons.
    ring: Vec<f32>,
    write_frame: usize,
    delay_frames: usize,
}

impl DelayLine {
    /// Crée une ligne à retard pré-allouée **hors du callback audio**.
    pub fn new(channels: u16, sample_rate: u32, initial_delay_ms: f32) -> Self {
        let ch = usize::from(channels.max(1));
        let sr = sample_rate.max(1);
        let max_delay_frames = ((sr as f32) * (MAX_DELAY_MS / 1000.0)).ceil() as usize;
        let capacity_frames = max_delay_frames + 1;

        let mut line = Self {
            channels: ch,
            sample_rate: sr,
            max_delay_frames,
            ring: vec![0.0_f32; capacity_frames * ch],
            write_frame: 0,
            delay_frames: 0,
        };
        line.set_delay_ms(initial_delay_ms);
        line
    }

    /// Met à jour le délai en millisecondes (sans allocation).
    #[inline]
    pub fn set_delay_ms(&mut self, delay_ms: f32) {
        let clamped = delay_ms.clamp(0.0, MAX_DELAY_MS);
        let frames = ((self.sample_rate as f32) * (clamped / 1000.0)).round() as usize;
        self.delay_frames = frames.min(self.max_delay_frames);
    }

    pub fn delay_frames(&self) -> usize {
        self.delay_frames
    }

    /// Applique le délai en place sur un buffer entrelacé sans allocation.
    #[inline]
    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        if self.delay_frames == 0 {
            return;
        }

        let cap_frames = self.max_delay_frames + 1;
        let frames = buffer.len() / self.channels;

        for f in 0..frames {
            let read_frame = (self.write_frame + cap_frames - self.delay_frames) % cap_frames;
            let buf_base = f * self.channels;
            let write_base = self.write_frame * self.channels;
            let read_base = read_frame * self.channels;

            for c in 0..self.channels {
                let incoming = buffer[buf_base + c];
                self.ring[write_base + c] = incoming;
                buffer[buf_base + c] = self.ring[read_base + c];
            }

            self.write_frame = (self.write_frame + 1) % cap_frames;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_line_shifts_impulse_by_exact_frames() {
        let sr = 48_000;
        // 10 ms à 48 kHz = 480 frames
        let mut line = DelayLine::new(2, sr, 10.0);
        assert_eq!(line.delay_frames(), 480);

        let mut buf = vec![0.0_f32; 600 * 2];
        buf[0] = 1.0; // Impulsion canal L à frame 0
        buf[1] = -0.5; // Impulsion canal R à frame 0

        line.process_interleaved(&mut buf);

        assert_eq!(buf[0], 0.0);
        assert_eq!(buf[1], 0.0);
        assert_eq!(buf[480 * 2], 1.0);
        assert_eq!(buf[480 * 2 + 1], -0.5);
    }

    #[test]
    fn zero_delay_is_bypassed() {
        let mut line = DelayLine::new(2, 48_000, 0.0);
        let mut buf = [0.25_f32, -0.75, 0.5, 0.1];
        let orig = buf;
        line.process_interleaved(&mut buf);
        assert_eq!(buf, orig);
    }
}
