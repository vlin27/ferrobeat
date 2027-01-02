//! Sound card output and MIDI keyboard input.

use crate::controller::{Act, Hands};
use crate::engine::{Cmd, Engine, Remote, Shared, Song};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub struct Audio {
    _stream: cpal::Stream,
    _midi: Vec<midir::MidiInputConnection<()>>,
    pub remote: Remote,
    pub device: String,
    pub rate: u32,
    pub midi_ports: Vec<String>,
    /// Those that could not be opened, mostly because another program has them.
    pub midi_busy: Vec<String>,
    /// Set by the driver when the device goes away.
    pub failed: Arc<AtomicBool>,
}

pub fn devices() -> Vec<String> {
    let mut v: Vec<String> =
        cpal::default_host().output_devices().map(|d| d.map(|d| d.to_string()).collect()).unwrap_or_default();
    v.dedup();
    v
}

/// Opens the named device, or the system default when `name` is empty. `wake` is called when a knob was turned.
pub fn open(name: &str, buffer: Option<u32>, song: Song, shared: Arc<Shared>, wake: impl Fn() + Send + Sync + 'static) -> Result<Audio, String> {
    let host = cpal::default_host();
    let device = if name.is_empty() {
        host.default_output_device()
    } else {
        host.output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.to_string() == name)
            // The chosen device may be unplugged today.
            .or_else(|| host.default_output_device())
    }
    .ok_or("No audio output device was found.")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let mut config: cpal::StreamConfig = supported.into();
    // Left alone, a Linux sound server may queue two seconds of audio, which makes playing
    // live impossible. Windows and macOS pick a short buffer by themselves.
    let buffer = buffer.or(cfg!(target_os = "linux").then_some(512));
    if let Some(b) = buffer {
        config.buffer_size = cpal::BufferSize::Fixed(b);
    }
    let rate = config.sample_rate;
    let (engine, remote, midi_ring) = Engine::new(rate as f32, song, shared.clone());
    let failed = Arc::new(AtomicBool::new(false));
    use cpal::SampleFormat as F;
    let (f, s) = (failed.clone(), shared.clone());
    let stream = match supported.sample_format() {
        F::F32 => build::<f32>(&device, config, engine, f, s),
        F::I16 => build::<i16>(&device, config, engine, f, s),
        F::I32 => build::<i32>(&device, config, engine, f, s),
        F::I24 => build::<cpal::I24>(&device, config, engine, f, s),
        F::U8 => build::<u8>(&device, config, engine, f, s),
        F::U16 => build::<u16>(&device, config, engine, f, s),
        F::F64 => build::<f64>(&device, config, engine, f, s),
        other => return Err(format!("The device uses an unsupported sample format ({other}).")),
    }
    .map_err(|e| format!("Could not open the audio device: {e}"))?;
    stream.play().map_err(|e| e.to_string())?;
    let (_midi, midi_ports, midi_busy) = open_midi(midi_ring, shared, Arc::new(wake));
    Ok(Audio { _stream: stream, _midi, remote, device: device.to_string(), rate, midi_ports, midi_busy, failed })
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut engine: Engine,
    failed: Arc<AtomicBool>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error> {
    let ch = config.channels as usize;
    let rate = config.sample_rate as u64;
    let mut buf = vec![[0.0f32; 2]; 1024];
    device.build_output_stream(
        config,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let now = std::time::Instant::now();
            for (i, part) in data.chunks_mut(ch * 1024).enumerate() {
                let n = part.len() / ch;
                engine.process(&mut buf[..n]);
                if std::mem::take(&mut engine.just_started) {
                    let t = info.timestamp();
                    let ahead = t.playback.saturating_duration_since(t.callback).as_nanos() as u64;
                    let into = (i * 1024 + engine.late()) as u64 * 1_000_000_000 / rate;
                    shared.started.store(crate::record::clock(now) + ahead + into, Relaxed);
                }
                for (o, f) in part.chunks_mut(ch).zip(&buf) {
                    if ch == 1 {
                        o[0] = T::from_sample((f[0] + f[1]) * 0.5);
                    } else {
                        o[0] = T::from_sample(f[0]);
                        o[1] = T::from_sample(f[1]);
                        o[2..].fill(T::from_sample(0.0));
                    }
                }
            }
        },
        move |e| {
            use cpal::ErrorKind as K;
            // Anything else is a glitch the driver recovers from by itself.
            if matches!(e.kind(), K::DeviceNotAvailable | K::HostUnavailable | K::StreamInvalidated) {
                eprintln!("audio stream error: {e}");
                failed.store(true, Relaxed);
            }
        },
        None,
    )
}

/// The open connections, the names of their controllers, and the names of those that would not open.
type Ports = (Vec<midir::MidiInputConnection<()>>, Vec<String>, Vec<String>);

/// Listens to every connected MIDI keyboard and controller.
fn open_midi(ring: rtrb::Producer<Cmd>, shared: Arc<Shared>, wake: Arc<dyn Fn() + Send + Sync>) -> Ports {
    // Several ports may share the ring. Only MIDI threads take this lock, never the audio thread.
    let hands = Arc::new(Mutex::new((Hands::default(), ring)));
    let (mut conns, mut names, mut busy) = (vec![], vec![], vec![]);
    let Ok(list) = midir::MidiInput::new("Ferrobeat") else { return (conns, names, busy) };
    for port in list.ports() {
        let name = list.port_name(&port).unwrap_or_default();
        if name.contains("Midi Through") {
            continue;
        }
        let Ok(input) = midir::MidiInput::new("Ferrobeat") else { continue };
        let (hands, shared, wake) = (hands.clone(), shared.clone(), wake.clone());
        let c = input.connect(
            &port,
            "in",
            move |_, m, _| {
                if m.len() >= 3 && m[0] & 0xF0 == 0x90 && m[2] > 0 {
                    shared.last_key.store(m[1], Relaxed);
                }
                let Ok(mut h) = hands.lock() else { return };
                let (hands, ring) = &mut *h;
                hands.hear(m, shared.midi_channel.load(Relaxed), &mut |act| match act {
                    Act::Play(c) => drop(ring.push(c)),
                    Act::Knob(k) => {
                        shared.turned(k);
                        wake();
                    }
                });
            },
            (),
        );
        match c {
            Ok(c) => {
                conns.push(c);
                names.push(name);
            }
            Err(_) => busy.push(name),
        }
    }
    (conns, names, busy)
}
