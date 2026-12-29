//! Recording from a microphone or instrument to a WAV file.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Nanoseconds on a clock that the input and output streams share. Never zero.
pub fn clock(t: Instant) -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(|| Instant::now() - Duration::from_secs(3600));
    t.saturating_duration_since(*start).as_nanos() as u64 | 1
}

pub fn devices() -> Vec<String> {
    let mut v: Vec<String> =
        cpal::default_host().input_devices().map(|d| d.map(|d| d.to_string()).collect()).unwrap_or_default();
    v.dedup();
    v
}

pub struct Take {
    stream: Option<cpal::Stream>,
    writer: Option<std::thread::JoinHandle<Result<(), String>>>,
    stop: Arc<AtomicBool>,
    /// When the first sound in the file reached the microphone. Zero until then.
    first: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
    pub path: PathBuf,
    pub since: Instant,
}

fn new_file() -> Result<PathBuf, String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok_or("no home folder")?;
    let dir = PathBuf::from(home).join("Music").join("Ferrobeat");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for n in 1..100_000 {
        let p = dir.join(format!("Recording {n}.wav"));
        // Claims the name, so nothing is ever overwritten.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("the recordings folder is full".into())
}

impl Take {
    /// Starts recording from the named device, or the system default when `name` is empty.
    pub fn start(name: &str) -> Result<Take, String> {
        let host = cpal::default_host();
        let device = if name.is_empty() {
            host.default_input_device()
        } else {
            host.input_devices().map_err(|e| e.to_string())?.find(|d| d.to_string() == name)
        }
        .ok_or("No microphone or other input was found.")?;
        let supported = device.default_input_config().map_err(|e| format!("Could not use the input: {e}"))?;
        let mut config: cpal::StreamConfig = supported.into();
        if cfg!(target_os = "linux") {
            config.buffer_size = cpal::BufferSize::Fixed(512);
        }
        let (tx, mut rx) = rtrb::RingBuffer::<f32>::new(config.sample_rate as usize * 2 * 5);
        let (first, lost, stop): (Arc<AtomicU64>, Arc<AtomicBool>, Arc<AtomicBool>) = Default::default();
        use cpal::SampleFormat as F;
        let (f, l) = (first.clone(), lost.clone());
        let stream = match supported.sample_format() {
            F::F32 => build::<f32>(&device, config, tx, f, l),
            F::I16 => build::<i16>(&device, config, tx, f, l),
            F::I32 => build::<i32>(&device, config, tx, f, l),
            F::I24 => build::<cpal::I24>(&device, config, tx, f, l),
            F::U8 => build::<u8>(&device, config, tx, f, l),
            F::U16 => build::<u16>(&device, config, tx, f, l),
            other => return Err(format!("The input uses an unsupported sample format ({other}).")),
        }
        .map_err(|e| format!("Could not open the input: {e}"))?;

        let path = new_file().map_err(|e| format!("Could not create a recording: {e}"))?;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: config.sample_rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
        let done = stop.clone();
        let writer = std::thread::spawn(move || {
            let mut saved = Instant::now();
            loop {
                let last = done.load(Relaxed);
                while let Ok(v) = rx.pop() {
                    wav.write_sample((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).map_err(|e| e.to_string())?;
                }
                if last {
                    return wav.finalize().map_err(|e| e.to_string());
                }
                // Keeps the file readable if the app dies in the middle of a take.
                if saved.elapsed() > Duration::from_secs(2) {
                    wav.flush().map_err(|e| e.to_string())?;
                    saved = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let t = Take { stream: Some(stream), writer: Some(writer), stop, first, lost, path, since: Instant::now() };
        t.stream.as_ref().map_or(Ok(()), |s| s.play()).map_err(|e| format!("Could not start the input: {e}"))?;
        Ok(t)
    }

    pub fn first(&self) -> Option<u64> {
        Some(self.first.load(Relaxed)).filter(|t| *t != 0)
    }

    /// Ends the take. True if every sound that came in reached the file.
    pub fn finish(&mut self) -> Result<bool, String> {
        self.stream = None;
        self.stop.store(true, Relaxed);
        if let Some(w) = self.writer.take() {
            w.join().map_err(|_| "the writer crashed".to_string()).flatten()?;
        }
        Ok(!self.lost.load(Relaxed))
    }
}
impl Drop for Take {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut tx: rtrb::Producer<f32>,
    first: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let ch = config.channels.max(1) as usize;
    let gone = lost.clone();
    device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            if first.load(Relaxed) == 0 {
                let t = info.timestamp();
                let now = Instant::now();
                let late = t.callback.saturating_duration_since(t.capture);
                first.store(clock(now.checked_sub(late).unwrap_or(now)), Relaxed);
            }
            for f in data.chunks_exact(ch) {
                if tx.slots() < 2 {
                    lost.store(true, Relaxed);
                    return;
                }
                let _ = tx.push(f32::from_sample(f[0]));
                let _ = tx.push(f32::from_sample(f[(ch > 1) as usize]));
            }
        },
        move |e| {
            use cpal::ErrorKind as K;
            if matches!(e.kind(), K::DeviceNotAvailable | K::HostUnavailable | K::StreamInvalidated) {
                gone.store(true, Relaxed);
            }
        },
        None,
    )
}
