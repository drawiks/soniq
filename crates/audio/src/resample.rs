pub(crate) struct LinearResampler {
    input_rate: u32,
    output_rate: u32,
    step: f64,
    position: f64,
    buffer_start: u64,
    history: Option<(f32, f32)>,
}

impl LinearResampler {
    pub(crate) fn new(input_rate: u32, output_rate: u32) -> Self {
        let input_rate = input_rate.max(1);
        let output_rate = output_rate.max(1);
        Self {
            input_rate,
            output_rate,
            step: input_rate as f64 / output_rate as f64,
            position: 0.0,
            buffer_start: 0,
            history: None,
        }
    }

    pub(crate) fn process(&mut self, stereo: &[f32]) -> Vec<f32> {
        let frames = stereo.len() / 2;
        if frames == 0 {
            return Vec::new();
        }
        let end = self.buffer_start + frames as u64;
        if self.input_rate == self.output_rate {
            self.history = Some((stereo[stereo.len() - 2], stereo[stereo.len() - 1]));
            self.buffer_start = end;
            return stereo.to_vec();
        }
        let estimate = (frames as f64 * self.output_rate as f64 / self.input_rate as f64) + 2.0;
        let mut output = Vec::with_capacity(estimate as usize * 2);
        loop {
            let index = self.position.floor() as u64;
            if index + 1 >= end {
                break;
            }
            let fraction = (self.position - index as f64) as f32;
            let first = self.sample_at(index, stereo);
            let second = self.sample_at(index + 1, stereo);
            output.push(first.0 + (second.0 - first.0) * fraction);
            output.push(first.1 + (second.1 - first.1) * fraction);
            self.position += self.step;
        }
        self.history = Some((stereo[stereo.len() - 2], stereo[stereo.len() - 1]));
        self.buffer_start = end;
        output
    }

    fn sample_at(&self, index: u64, current: &[f32]) -> (f32, f32) {
        if index < self.buffer_start {
            return self.history.unwrap_or((0.0, 0.0));
        }
        let frame = (index - self.buffer_start) as usize;
        let offset = frame * 2;
        current
            .get(offset..offset + 2)
            .map_or((0.0, 0.0), |samples| (samples[0], samples[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_is_identity() {
        let input: Vec<f32> = (0..64).map(|value| value as f32 / 64.0).collect();
        let mut resampler = LinearResampler::new(48_000, 48_000);
        assert_eq!(resampler.process(&input), input);
    }

    #[test]
    fn upsample_preserves_timing_across_buffers() {
        let input_rate = 44_100;
        let output_rate = 48_000;
        let mut resampler = LinearResampler::new(input_rate, output_rate);
        let mut output = Vec::new();
        for block in 0..10 {
            let start = block * 1024;
            let mut input = Vec::with_capacity(2048);
            for frame in start..start + 1024 {
                let value = (frame as f32 * 0.01).sin();
                input.extend_from_slice(&[value, value]);
            }
            output.extend(resampler.process(&input));
        }
        let frames = output.len() / 2;
        assert!((11_140..=11_146).contains(&frames));
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn downmix_rates_do_not_panic_on_short_blocks() {
        let mut resampler = LinearResampler::new(96_000, 44_100);
        let mut frames = 0;
        for block in 0..6 {
            let value = (block as f32).sin();
            let output = resampler.process(&[value; 20]);
            frames += output.len() / 2;
        }
        assert!(frames > 0);
        assert!(frames < 60);
    }
}
