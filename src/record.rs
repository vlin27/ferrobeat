//! Recording from a microphone or instrument to a WAV file.

use crate::engine::Shared;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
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
    stream: Option<Input>,
    writer: Option<std::thread::JoinHandle<Result<(), String>>>,
    stop: Arc<AtomicBool>,
    /// When the first sound in the file reached the microphone. Zero until then.
    first: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
    pub path: PathBuf,
    pub since: Instant,
}

/// Claims a new file "name 1.wav" in the person's music folder, or in a folder inside it.
pub fn new_file(folder: &str, name: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok_or("no home folder")?;
    let dir = PathBuf::from(home).join("Music").join("Ferrobeat").join(folder);
    let safe = |c: char| if c.is_alphanumeric() || " -_#".contains(c) { c } else { '_' };
    let name: String = name.chars().map(safe).take(80).collect();
    let name = name.trim();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for n in 1..100_000 {
        let p = dir.join(format!("{name} {n}.wav"));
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
    pub fn start(name: &str, folder: &str) -> Result<Take, String> {
        let (device, format, config) = input(name)?;
        let (mut tx, mut rx) = rtrb::RingBuffer::<f32>::new(config.sample_rate as usize * 2 * 5);
        let (first, lost, stop): (Arc<AtomicU64>, Arc<AtomicBool>, Arc<AtomicBool>) = Default::default();
        let (f, l) = (first.clone(), lost.clone());
        let gone = lost.clone();
        let stream = listen(&device, format, config, gone, move |sound, late| {
            if f.load(Relaxed) == 0 {
                let now = Instant::now();
                f.store(clock(now.checked_sub(late).unwrap_or(now)), Relaxed);
            }
            for v in sound {
                if tx.slots() < 2 {
                    l.store(true, Relaxed);
                    return;
                }
                let _ = tx.push(v[0]);
                let _ = tx.push(v[1]);
            }
        })?;

        let path = new_file(folder, "Recording").map_err(|e| format!("Could not create a recording: {e}"))?;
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
        Ok(Take { stream: Some(stream), writer: Some(writer), stop, first, lost, path, since: Instant::now() })
    }

    pub fn first(&self) -> Option<u64> {
        Some(self.first.load(Relaxed)).filter(|t| *t != 0)
    }

    /// Ends the take. True if every sound that came in reached the file.
    pub fn finish(&mut self) -> Result<bool, String> {
        if let Some(late) = self.stream.take().map(|s| s.late()) {
            let first = self.first.load(Relaxed);
            self.first.store(first.saturating_sub(late.as_nanos() as u64), Relaxed);
        }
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

/// Finds an input: the named one, or the system default when `name` is empty.
fn input(name: &str) -> Result<(cpal::Device, cpal::SampleFormat, cpal::StreamConfig), String> {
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
    Ok((device, supported.sample_format(), config))
}

type Sound<'a> = &'a mut dyn Iterator<Item = [f32; 2]>;

/// An open input. Dropping it closes it.
enum Input {
    Cpal {
        _stream: cpal::Stream,
    },
    #[cfg(target_os = "linux")]
    Pulse {
        stream: pulseaudio::RecordStream,
        late: Arc<AtomicU64>,
        done: Arc<AtomicBool>,
    },
}
#[cfg(target_os = "linux")]
impl Drop for Input {
    fn drop(&mut self) {
        use futures::FutureExt;
        if let Input::Pulse { stream, done, .. } = self {
            done.store(true, Relaxed);
            // Asks the server to close it, without waiting for the answer.
            let _ = stream.clone().delete().now_or_never();
        }
    }
}
impl Input {
    /// How much older the sound is than the times given with it.
    fn late(&self) -> Duration {
        match self {
            Input::Cpal { .. } => Duration::ZERO,
            #[cfg(target_os = "linux")]
            Input::Pulse { late, .. } => Duration::from_micros(late.load(Relaxed).min(500_000)),
        }
    }
}

/// Opens an input of PulseAudio or PipeWire. cpal gives the server room for a single block, so the
/// server throws sound away whenever the device delivers more than that at once.
#[cfg(target_os = "linux")]
fn pulse(
    source: &str,
    rate: u32,
    gone: Arc<AtomicBool>,
    mut take: impl FnMut(Sound, Duration) + Send + 'static,
) -> Result<Input, String> {
    use futures::executor::block_on;
    use pulseaudio::protocol::{self as p, stream::BufferAttr, stream::StreamFlags};
    const FRAME: usize = 8;
    let params = p::RecordStreamParams {
        sample_spec: p::SampleSpec { format: p::SampleFormat::Float32Le, channels: 2, sample_rate: rate },
        channel_map: p::ChannelMap::stereo(),
        source_name: Some(std::ffi::CString::new(source).map_err(|e| e.to_string())?),
        buffer_attr: BufferAttr { fragment_size: 512 * FRAME as u32, ..Default::default() },
        flags: StreamFlags { adjust_latency: true, ..Default::default() },
        ..Default::default()
    };
    // A block can end in the middle of a sample.
    let mut rest: Vec<u8> = Vec::with_capacity(1 << 18);
    let write = move |data: &[u8]| {
        rest.extend_from_slice(data);
        let whole = rest.len() / FRAME * FRAME;
        let long = Duration::from_secs_f64((whole / FRAME) as f64 / rate as f64);
        let one = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        take(&mut rest[..whole].chunks_exact(FRAME).map(|b| [one(b), one(&b[4..])]), long);
        rest.drain(..whole);
    };
    let open = || {
        let client = pulseaudio::Client::from_env(c"Ferrobeat")?;
        block_on(client.create_record_stream(params, write))
    };
    let stream = open().map_err(|e| format!("Could not open the input: {e}"))?;
    let (late, done): (Arc<AtomicU64>, Arc<AtomicBool>) = Default::default();
    let (s, l, d) = (stream.clone(), late.clone(), done.clone());
    // Asks now and then how old the sound is, which also shows when the input has disappeared.
    std::thread::spawn(move || {
        while !d.load(Relaxed) {
            match block_on(s.timing_info()) {
                Ok(t) => l.store(t.source_usec, Relaxed),
                Err(_) => return gone.store(true, Relaxed),
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    Ok(Input::Pulse { stream, late, done })
}

/// Opens an input and hands over its sound as stereo, with the age of the first sound in each block.
fn listen(
    device: &cpal::Device,
    format: cpal::SampleFormat,
    config: cpal::StreamConfig,
    gone: Arc<AtomicBool>,
    take: impl FnMut(Sound, Duration) + Send + 'static,
) -> Result<Input, String> {
    use cpal::SampleFormat as F;
    #[cfg(target_os = "linux")]
    if let Ok(id) = device.id()
        && id.host() == cpal::HostId::PulseAudio
    {
        return pulse(id.id(), config.sample_rate, gone, take);
    }
    let stream = match format {
        F::F32 => build::<f32>(device, config, gone, take),
        F::I16 => build::<i16>(device, config, gone, take),
        F::I32 => build::<i32>(device, config, gone, take),
        F::I24 => build::<cpal::I24>(device, config, gone, take),
        F::U8 => build::<u8>(device, config, gone, take),
        F::U16 => build::<u16>(device, config, gone, take),
        other => return Err(format!("The input uses an unsupported sample format ({other}).")),
    }
    .map_err(|e| format!("Could not open the input: {e}"))?;
    stream.play().map_err(|e| format!("Could not start the input: {e}"))?;
    Ok(Input::Cpal { _stream: stream })
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    gone: Arc<AtomicBool>,
    mut take: impl FnMut(Sound, Duration) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let ch = config.channels.max(1) as usize;
    device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let stereo = |f: &[T]| [f32::from_sample(f[0]), f32::from_sample(f[(ch > 1) as usize])];
            let t = info.timestamp();
            take(&mut data.chunks_exact(ch).map(stereo), t.callback.saturating_duration_since(t.capture));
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

/// An input that plays through the mixer while this exists.
pub struct Monitor {
    _stream: Input,
    shared: Arc<Shared>,
    pub gone: Arc<AtomicBool>,
}
impl Monitor {
    pub fn start(name: &str, to: Arc<Mutex<Producer<[f32; 2]>>>, shared: Arc<Shared>) -> Result<Monitor, String> {
        let (device, format, config) = input(name)?;
        let gone = Arc::new(AtomicBool::new(false));
        // Only one input has the lock at a time, so the audio driver never waits here.
        let stream = listen(&device, format, config, gone.clone(), move |sound, _| {
            if let Ok(mut to) = to.try_lock() {
                for v in sound {
                    let _ = to.push(v);
                }
            }
        })?;
        shared.mic_rate.store(config.sample_rate, Relaxed);
        Ok(Monitor { _stream: stream, shared, gone })
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.mic_rate.store(0, Relaxed);
    }
}
