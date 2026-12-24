use anyhow::{Result, ensure};
use rubato::{FftFixedInOut, Resampler};

pub(crate) const MODEL_RATE: u32 = 16_000;

pub(crate) fn for_model(samples: Vec<f32>, rate: u32) -> Result<Vec<f32>> {
    convert(samples, rate, MODEL_RATE)
}

pub(crate) fn convert(samples: Vec<f32>, rate: u32, wanted: u32) -> Result<Vec<f32>> {
    ensure!(
        (8_000..=192_000).contains(&rate),
        "Unsupported sample rate"
    );
    if rate == wanted || samples.is_empty() {
        return Ok(samples);
    }
    let length = (samples.len() as u64 * wanted as u64 / rate as u64) as usize;
    let mut resampler = FftFixedInOut::<f32>::new(rate as usize, wanted as usize, 1024, 1)?;
    let delay = resampler.output_delay();
    let chunk = resampler.input_frames_next();
    let mut input = vec![vec![0.0; chunk]];
    let mut output = resampler.output_buffer_allocate(true);
    let mut converted = Vec::with_capacity(length + delay + resampler.output_frames_max());
    let mut offset = 0;
    while converted.len() < length + delay {
        input[0].fill(0.0);
        let end = (offset + chunk).min(samples.len());
        if offset < end {
            input[0][..end - offset].copy_from_slice(&samples[offset..end]);
        }
        let (_, written) = resampler.process_into_buffer(&input, &mut output, None)?;
        converted.extend_from_slice(&output[0][..written]);
        offset = end;
    }
    converted.drain(..delay);
    converted.truncate(length);
    Ok(converted)
}

/// Brings sound to the models' rate as it comes.
pub(crate) struct Flow {
    resampler: Option<FftFixedInOut<f32>>,
    waiting: Vec<f32>,
    rate: u32,
}

impl Flow {
    pub(crate) fn new(rate: u32) -> Result<Self> {
        ensure!((8_000..=192_000).contains(&rate), "Unsupported sample rate");
        let resampler = (rate != MODEL_RATE)
            .then(|| {
                FftFixedInOut::new(rate as usize, MODEL_RATE as usize, rate as usize / 100, 1)
            })
            .transpose()?;
        Ok(Self {
            resampler,
            waiting: Vec::new(),
            rate,
        })
    }
    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }
    pub(crate) fn push(&mut self, samples: &[f32], out: &mut impl Extend<f32>) -> Result<()> {
        let Some(resampler) = &mut self.resampler else {
            out.extend(samples.iter().copied());
            return Ok(());
        };
        self.waiting.extend_from_slice(samples);
        let chunk = resampler.input_frames_next();
        let whole = self.waiting.len() / chunk * chunk;
        for part in self.waiting[..whole].chunks_exact(chunk) {
            out.extend(resampler.process(&[part], None)?.swap_remove(0));
        }
        self.waiting.drain(..whole);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(rate: u32, hz: f32) -> Vec<f32> {
        (0..rate)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }
    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }
    #[test]
    fn device_rates_preserve_duration_and_speech_band() {
        for rate in [8_000, 16_000, 24_000, 44_100, 48_000, 96_000] {
            let converted = for_model(tone(rate, 1_000.0), rate).unwrap();
            assert_eq!(converted.len(), MODEL_RATE as usize, "{rate}");
            let steady = &converted[1000..15000];
            let cycles = steady
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count();
            assert!((874..=876).contains(&cycles), "{rate}: {cycles}");
            assert!(
                (rms(steady) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01,
                "{rate}"
            );
        }
    }
    #[test]
    fn sound_brought_over_as_it_comes_keeps_its_pitch_and_length() {
        for rate in [16_000, 22_050, 44_100, 48_000] {
            let mut flow = Flow::new(rate).unwrap();
            let mut out: Vec<f32> = Vec::new();
            for part in tone(rate, 1_000.0).chunks(333) {
                flow.push(part, &mut out).unwrap();
            }
            assert!((15_600..=16_000).contains(&out.len()), "{rate}: {}", out.len());
            let steady = &out[2_000..14_000];
            let cycles = (steady.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0)).count();
            assert!((749..=751).contains(&cycles), "{rate}: {cycles}");
        }
    }
    #[test]
    fn downsampling_filters_frequencies_above_model_nyquist() {
        let converted = for_model(tone(48_000, 12_000.0), 48_000).unwrap();
        assert!(rms(&converted[1000..15000]) < 0.01);
    }
    #[test]
    fn short_capture_and_invalid_rates_are_bounded() {
        assert_eq!(for_model(vec![0.0; 147], 44_100).unwrap().len(), 53);
        assert!(for_model(Vec::new(), 48_000).unwrap().is_empty());
        assert!(for_model(vec![1.0], 0).is_err());
    }
}
