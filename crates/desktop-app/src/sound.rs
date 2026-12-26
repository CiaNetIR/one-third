//! Audio output: the synthesiser of the `audio` crate on a `cpal` stream.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use audio::Synth;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Running output stream. Without an audio device the game stays silent.
pub(crate) struct Sound {
    synth: Arc<Mutex<Synth>>,
    _stream: Option<cpal::Stream>,
}

impl Sound {
    /// Opens the default output device.
    pub(crate) fn open() -> Self {
        match open() {
            Ok((synth, stream)) => Self {
                synth,
                _stream: Some(stream),
            },
            Err(error) => {
                crate::log(&format!("no sound: {error}"));
                Self::silent()
            }
        }
    }

    /// Sound without a device.
    pub(crate) fn silent() -> Self {
        Self {
            synth: Arc::new(Mutex::new(Synth::new(48_000.0))),
            _stream: None,
        }
    }

    pub(crate) fn synth(&self) -> MutexGuard<'_, Synth> {
        self.synth.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn open() -> Result<(Arc<Mutex<Synth>>, cpal::Stream), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("there is no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let synth = Arc::new(Mutex::new(Synth::new(config.sample_rate().0 as f32)));
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => run::<f32>(&device, &config, &synth),
        cpal::SampleFormat::I16 => run::<i16>(&device, &config, &synth),
        cpal::SampleFormat::U16 => run::<u16>(&device, &config, &synth),
        cpal::SampleFormat::I32 => run::<i32>(&device, &config, &synth),
        other => return Err(format!("sample format {other} is not supported")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((synth, stream))
}

fn run<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    synth: &Arc<Mutex<Synth>>,
) -> Result<cpal::Stream, String> {
    let synth = Arc::clone(synth);
    let channels = usize::from(config.channels());
    let mut stereo = Vec::new();
    device
        .build_output_stream(
            &config.config(),
            move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
                stereo.resize(output.len() / channels * 2, 0.0);
                synth
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .render(&mut stereo);
                spread(&stereo, output, channels);
            },
            |error| crate::log(&format!("sound: {error}")),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Copies stereo frames to a device with any number of channels.
fn spread<T: cpal::SizedSample + cpal::FromSample<f32>>(
    stereo: &[f32],
    output: &mut [T],
    channels: usize,
) {
    for (frame, pair) in output.chunks_mut(channels).zip(stereo.chunks_exact(2)) {
        for (channel, sample) in frame.iter_mut().enumerate() {
            let value = match (channels, channel) {
                (1, _) => (pair[0] + pair[1]) * 0.5,
                (_, 0 | 1) => pair[channel],
                _ => 0.0,
            };
            *sample = T::from_sample(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_fits_mono_and_surround() {
        let stereo = [0.5, -0.25, 1.0, 0.0];
        let mut mono = [0.0_f32; 2];
        spread(&stereo, &mut mono, 1);
        assert_eq!(mono, [0.125, 0.5]);
        let mut surround = [9.0_f32; 12];
        spread(&stereo, &mut surround, 6);
        assert_eq!(surround[..6], [0.5, -0.25, 0.0, 0.0, 0.0, 0.0]);
    }
}
