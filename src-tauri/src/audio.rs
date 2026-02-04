use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct AudioRecorder {
    stream: Option<cpal::Stream>,
    is_recording: bool,
    writer: Arc<Mutex<Option<hound::WavWriter<BufWriter<File>>>>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            stream: None,
            is_recording: false,
            writer: Arc::new(Mutex::new(None)),
        }
    }

    pub fn start_recording(&mut self, output_path: PathBuf) -> Result<(), anyhow::Error> {
        let host = cpal::default_host();

        let device = match host.default_input_device() {
            Some(d) => d,
            None => {
                return Err(anyhow::anyhow!(
                    "No input device found. Please check your microphone settings."
                ))
            }
        };

        println!(
            "Using input device: {}",
            device.name().unwrap_or("Unknown".to_string())
        );

        let config = match device.default_input_config() {
            Ok(c) => c,
            Err(e) => return Err(anyhow::anyhow!("Failed to get default input config: {}", e)),
        };

        let spec = hound::WavSpec {
            channels: config.channels(),
            sample_rate: config.sample_rate(),
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };

        let writer = hound::WavWriter::create(output_path, spec)?;
        let writer = Arc::new(Mutex::new(Some(writer)));
        let writer_clone = writer.clone();

        let err_fn = |err| eprintln!("an error occurred on stream: {}", err);
        let stream = device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &_| {
                if let Ok(mut guard) = writer_clone.lock() {
                    if let Some(writer) = guard.as_mut() {
                        for &sample in data {
                            writer.write_sample(sample).ok();
                        }
                    }
                }
            },
            err_fn,
            None,
        )?;

        stream.play()?;
        self.stream = Some(stream);
        self.is_recording = true;
        self.writer = writer;
        Ok(())
    }

    pub fn stop_recording(&mut self) -> Result<(), anyhow::Error> {
        if let Some(stream) = self.stream.take() {
            drop(stream);
        }

        if let Ok(mut guard) = self.writer.lock() {
            if let Some(writer) = guard.take() {
                writer.finalize()?;
            }
        }

        self.is_recording = false;
        Ok(())
    }
}
