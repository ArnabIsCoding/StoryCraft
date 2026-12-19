use std::io::Cursor;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

const MAX_SAMPLES: usize = 12 * 1024 * 1024;

pub struct Recording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<i16>>>,
    rate: u32,
    channels: u16,
}

impl Recording {
    pub fn start() -> Result<Self, String> {
        let device = cpal::default_host().default_input_device().ok_or("No microphone is available")?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config = supported.config();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stream = match format {
            SampleFormat::F32 => stream::<f32>(&device, &config, samples.clone()),
            SampleFormat::I16 => stream::<i16>(&device, &config, samples.clone()),
            SampleFormat::U16 => stream::<u16>(&device, &config, samples.clone()),
            _ => return Err(format!("Unsupported microphone sample format {format}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { stream, samples, rate: config.sample_rate.0, channels: config.channels })
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        drop(self.stream);
        let samples = std::mem::take(&mut *self.samples.lock().map_err(|e| e.to_string())?);
        if samples.is_empty() {
            return Err("No audio was captured".into());
        }
        let mut bytes = Cursor::new(Vec::new());
        let spec = hound::WavSpec { channels: self.channels, sample_rate: self.rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(|e| e.to_string())?;
        for sample in samples {
            writer.write_sample(sample).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
        Ok(bytes.into_inner())
    }
}

fn stream<T: SizedSample>(device: &cpal::Device, config: &cpal::StreamConfig, samples: Arc<Mutex<Vec<i16>>>) -> Result<cpal::Stream, String>
where
    i16: FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if let Ok(mut samples) = samples.lock() {
                    let left = MAX_SAMPLES.saturating_sub(samples.len());
                    samples.extend(data.iter().take(left).map(|sample| i16::from_sample(*sample)));
                }
            },
            |e| eprintln!("Microphone: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}
