//! VST3 plugins: finding them, loading them and running them inside the engine.
//!
//! The main thread loads, configures and destroys plugins. The audio thread only tries their lock,
//! and plays silence for a moment if the main thread is holding it.

use crate::dsp::Voice;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use vst3_host::audio::BusAudioBuffers;
use vst3_host::plugin::ControlLink;
use vst3_host::{Parameter, Plugin, PluginWindow, Vst3Host};

/// The engine never asks a plugin for more frames than this at once.
pub const BLOCK: usize = 128;

// ---- finding ----

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Found {
    pub name: String,
    pub vendor: String,
    pub path: String,
    pub class_id: String,
    pub instrument: bool,
}
impl Found {
    pub fn make(&self) -> PluginRef {
        PluginRef {
            edits: 0,
            id: new_id(),
            name: self.name.clone(),
            path: self.path.clone(),
            class_id: self.class_id.clone(),
            state: Blob::default(),
        }
    }
}

const MARK: &str = "FERROBEAT-SCAN ";

/// `ferrobeat --scan-plugin file`: describes one plugin file. Runs in its own process, so a plugin
/// that crashes or hangs while loading cannot take the app with it.
pub fn scan_one(path: &Path) -> Result<(), String> {
    let f = vst3_host::list_plugin_classes(path).map_err(|e| e.to_string())?;
    let list: Vec<Found> = f
        .classes
        .into_iter()
        .filter(|c| c.category == "Audio Module Class")
        .map(|c| Found {
            instrument: c.sub_categories.iter().any(|s| s == "Instrument"),
            vendor: if c.vendor.is_empty() { f.factory.vendor.clone() } else { c.vendor },
            name: c.name,
            path: path.to_string_lossy().into_owned(),
            class_id: c.class_id,
        })
        .collect();
    println!("\n{MARK}{}", serde_json::to_string(&list).map_err(|e| e.to_string())?);
    Ok(())
}

fn scan_in_child(path: &Path) -> Result<Vec<Found>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(exe)
        .arg("--scan-plugin")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut pipe = child.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = pipe.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let end = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return Err("took too long to load".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let text = reader.join().map_err(|_| "no output")?;
    // Trust the list even if the plugin crashed afterwards, while unloading.
    match text.lines().find_map(|l| l.strip_prefix(MARK)) {
        Some(l) => serde_json::from_str(l).map_err(|e| e.to_string()),
        None => Err(if status.success() { "gave no answer".into() } else { "failed to load".into() }),
    }
}

fn installed() -> Vec<PathBuf> {
    Vst3Host::builder().scan_default_paths().build().map(|h| h.scan_plugin_paths()).unwrap_or_default()
}

/// Finds a song's plugin on this computer.
///
/// A plugin is a program, and a song may come from a stranger, so a path inside a song is never
/// opened as such: only files in the standard plugin folders are.
fn locate(r: &PluginRef) -> Result<(PathBuf, String), String> {
    // Songs move between Windows and the others, so split on both kinds of slash.
    let file = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    let all = installed();
    if let Some(p) = all.iter().find(|p| p.to_string_lossy() == r.path) {
        return Ok((p.clone(), r.class_id.clone()));
    }
    for p in all.iter().filter(|p| file(&p.to_string_lossy()) == file(&r.path)) {
        let list = scan_in_child(p).unwrap_or_default();
        if let Some(f) = list.iter().find(|f| f.class_id == r.class_id).or(list.iter().find(|f| f.name == r.name)) {
            return Ok((p.clone(), f.class_id.clone()));
        }
    }
    Err(format!("The plugin {} is not installed on this computer.", r.name))
}

/// Scans the standard folders. Returns what works and a line about each file that does not.
pub fn scan() -> (Vec<Found>, Vec<String>) {
    let (mut found, mut bad) = (vec![], vec![]);
    for p in installed() {
        match scan_in_child(&p) {
            Ok(v) => found.extend(v),
            Err(e) => bad.push(format!("{}: {e}", p.file_name().unwrap_or_default().to_string_lossy())),
        }
    }
    found.sort_by_key(|f| f.name.to_lowercase());
    (found, bad)
}

// ---- running ----

#[derive(Clone, Copy)]
pub struct Moment {
    pub playing: bool,
    pub bpm: f64,
    pub meter: Meter,
    pub ticks: f64,
    pub secs: f64,
    pub rate: f64,
}

/// A loaded plugin, shared by the main thread and the engine.
pub struct Node {
    plugin: Arc<Mutex<Plugin>>,
    buses: Mutex<BusAudioBuffers>,
    /// Parameter moves waiting for the audio thread.
    moves: Mutex<Vec<(u32, f64)>>,
    /// An export is using this plugin, so live playback leaves it alone.
    pub exporting: AtomicBool,
    /// How many frames late its sound comes out, as the plugin reports it.
    pub late: AtomicU32,
}

fn lock<T>(m: &Mutex<T>, wait: bool) -> Option<MutexGuard<'_, T>> {
    use std::sync::TryLockError::*;
    if wait {
        return Some(m.lock().unwrap_or_else(|p| p.into_inner()));
    }
    match m.try_lock() {
        Ok(g) => Some(g),
        Err(Poisoned(p)) => Some(p.into_inner()),
        Err(WouldBlock) => None,
    }
}

impl Node {
    fn run(
        &self,
        wait: bool,
        buf: &mut [[f32; 2]],
        now: Moment,
        feed: bool,
        notes: impl FnOnce(&mut Plugin),
        reset: bool,
    ) -> bool {
        if !wait && self.exporting.load(Relaxed) {
            return false;
        }
        let (Some(mut p), Some(mut b)) = (lock(&self.plugin, wait), lock(&self.buses, wait)) else { return false };
        if reset {
            let _ = p.reset_processing();
        }
        if let Some(mut m) = lock(&self.moves, wait) {
            for (id, v) in m.drain(..) {
                let _ = p.set_parameter_at(id, v, 0);
            }
        }
        let quarters = now.ticks / PPQ as f64;
        let _ = p.set_tempo(now.bpm);
        let _ = p.set_time_signature(now.meter.beats() as i32, now.meter.unit() as i32);
        let _ = p.set_playing(now.playing);
        let _ = p.set_transport_position(vst3_host::plugin::TransportPosition {
            samples: (now.secs * now.rate) as i64,
            quarter_notes: quarters,
        });
        notes(&mut p);
        let b = &mut *b;
        // Shrinks and regrows inside the space set aside at load, so nothing is allocated here.
        for c in b.inputs.iter_mut().chain(&mut b.outputs).flat_map(|b| &mut b.channels) {
            c.resize(buf.len(), 0.0);
            c.fill(0.0);
        }
        if feed && let Some(main) = b.inputs.first_mut() {
            let mono = main.channels.len() == 1;
            for (side, c) in main.channels.iter_mut().take(2).enumerate() {
                for (o, f) in c.iter_mut().zip(buf.iter()) {
                    *o = if mono { (f[0] + f[1]) * 0.5 } else { f[side] };
                }
            }
        }
        if p.process_bus_audio(b).is_err() {
            return false;
        }
        let Some(main) = b.outputs.first().filter(|o| !o.channels.is_empty()) else { return false };
        // One bad number would stay in every echo and reverb after it, so drop the whole block. An
        // effect then lets the sound through as it was instead of silencing the track.
        if main.channels.iter().take(2).flatten().any(|v| !v.is_finite()) {
            return false;
        }
        let right = main.channels.len().min(2) - 1;
        for (i, f) in buf.iter_mut().enumerate() {
            for (side, c) in [0, right].into_iter().enumerate() {
                f[side] = main.channels[c][i].clamp(-8.0, 8.0);
            }
        }
        true
    }

    /// Queues a parameter change for the next block. False if the queue is busy or full.
    pub fn turn(&self, id: u32, v: f64, wait: bool) -> bool {
        let Some(mut m) = lock(&self.moves, wait) else { return false };
        m.retain(|x| x.0 != id);
        let room = m.len() < m.capacity();
        if room {
            m.push((id, v));
        }
        room
    }

    /// Fills `buf` with the instrument's sound. Leaves the notes waiting if the plugin is busy.
    pub fn play<'a>(
        &self,
        wait: bool,
        buf: &mut [[f32; 2]],
        now: Moment,
        ticks: f64,
        voices: impl Iterator<Item = &'a mut Voice>,
        bend: Option<f32>,
        reset: bool,
    ) {
        let n = buf.len();
        let notes = |p: &mut Plugin| {
            if let Some(b) = bend {
                // Plugins bend by two semitones each way unless told otherwise.
                let value = (8192.0 + b / 2.0 * 8192.0).round().clamp(0.0, 16383.0) as u16;
                let _ = p.send_midi_event(vst3_host::midi::MidiEvent::PitchBend { channel: vst3_host::midi::MidiChannel::Ch1, value });
            }
            voices.for_each(|v| v.drive(p, n, ticks));
        };
        if !self.run(wait, buf, now, false, notes, reset) {
            buf.fill([0.0; 2]);
        }
    }

    /// Runs the effect over `buf`, or leaves the sound as it is if the plugin is busy.
    pub fn effect(&self, wait: bool, buf: &mut [[f32; 2]], now: Moment, reset: bool) {
        self.run(wait, buf, now, true, |_| {}, reset);
    }

    fn waiting(&self) -> bool {
        lock(&self.moves, true).is_some_and(|m| !m.is_empty())
    }
}

/// The main thread's side of a loaded plugin.
pub struct Live {
    pub node: Arc<Node>,
    link: ControlLink,
    window: Option<PluginWindow>,
    pub name: String,
    pub params: Vec<Parameter>,
    pub has_window: bool,
    path: String,
    /// For how many frames in a row a turned knob has waited for the plugin.
    stuck: u8,
}

fn shown(p: &Parameter) -> bool {
    // Many plugins also list every MIDI controller of every channel, thousands of rows in all.
    !p.is_read_only && p.can_automate && !p.name.starts_with("MIDI C")
}

impl Live {
    pub fn load(r: &PluginRef, rate: f64) -> Result<Live, String> {
        let fail = |e: vst3_host::Error| format!("Could not load the plugin {}: {e}", r.name);
        let (path, class_id) = locate(r)?;
        let mut host = Vst3Host::builder().sample_rate(rate).block_size(BLOCK).build().map_err(fail)?;
        let mut p = host.load_plugin_class(&path, &class_id).map_err(fail)?;
        if !r.state.0.is_empty() {
            p.load_state(&r.state.0).map_err(fail)?;
        }
        let link = p.control_link().ok_or_else(|| format!("Could not control the plugin {}.", r.name))?;
        let params = p.get_parameters().unwrap_or_default();
        let has_window = p.has_editor();
        let buses = p.create_bus_audio_buffers(BLOCK).map_err(fail)?;
        p.start_processing().map_err(fail)?;
        let late = p.latency_samples();
        Ok(Live {
            node: Arc::new(Node {
                plugin: Arc::new(Mutex::new(p)),
                buses: Mutex::new(buses),
                moves: Mutex::new(Vec::with_capacity(256)),
                exporting: AtomicBool::new(false),
                late: AtomicU32::new(late),
            }),
            link,
            window: None,
            name: r.name.clone(),
            params: params.into_iter().filter(shown).collect(),
            has_window,
            path: r.path.clone(),
            stuck: 0,
        })
    }

    pub fn matches(&self, r: &PluginRef) -> bool {
        self.path == r.path
    }

    pub fn set_rate(&self, rate: f64) -> Result<(), String> {
        let mut p = lock(&self.node.plugin, true).ok_or("busy")?;
        if p.sample_rate() == rate {
            return Ok(());
        }
        let r = p.stop_processing().and_then(|_| p.reconfigure(rate, BLOCK)).and_then(|_| p.start_processing());
        self.node.late.store(p.latency_samples(), Relaxed);
        r.map_err(|e| format!("{} does not work at {rate} Hz: {e}", self.name))
    }

    /// The plugin's current settings, for saving.
    pub fn state(&self) -> Option<Blob> {
        // A plugin built as one piece can only be saved between audio blocks, so take the lock for it.
        let r = if self.link.is_single_component() {
            lock(&self.node.plugin, true)?.save_state()
        } else {
            self.link.save_state()
        };
        r.ok().map(|v| Blob(Arc::new(v)))
    }

    pub fn param(&self, id: u32) -> f64 {
        self.link.get_parameter(id).unwrap_or(0.0)
    }
    pub fn param_text(&self, id: u32, v: f64) -> String {
        self.link.format_parameter(id, v).unwrap_or_else(|_| format!("{v:.2}"))
    }
    pub fn set_param(&self, id: u32, v: f64) {
        self.node.turn(id, v, true);
    }
    /// Plugins take changes in with a block of sound. When none comes, because there is no sound
    /// device or the plugin is off, this gives it a silent one.
    pub fn settle(&self) {
        if self.node.waiting() {
            let now = Moment { playing: false, bpm: 120.0, meter: Meter::default(), ticks: 0.0, secs: 0.0, rate: self.rate() };
            self.node.effect(true, &mut [[0.0; 2]; 64], now, false);
        }
    }
    fn rate(&self) -> f64 {
        lock(&self.node.plugin, true).map_or(48_000.0, |p| p.sample_rate())
    }

    pub fn window_open(&self) -> bool {
        self.window.is_some()
    }
    pub fn toggle_window(&mut self) -> Result<(), String> {
        if self.window.take().is_some() {
            return Ok(());
        }
        let mut w = PluginWindow::with_link(self.node.plugin.clone(), Some((self.link.clone(), self.name.clone())));
        w.open().map_err(|e| format!("Could not open the window of {}: {e}", self.name))?;
        self.window = Some(w);
        Ok(())
    }
    pub fn close_window(&mut self) {
        self.window = None;
    }

    /// Regular upkeep, once per frame. True if the plugin now delays the sound by a different amount.
    pub fn service(&mut self) -> bool {
        self.stuck = if self.node.waiting() { self.stuck + 1 } else { 0 };
        if self.stuck > 9 {
            self.stuck = 0;
            self.settle();
        }
        let before = self.node.late.load(Relaxed);
        let asked = self.link.take_restart_flags();
        if (asked.latency_changed() || asked.io_changed())
            && let Some(mut p) = lock(&self.node.plugin, true)
        {
            let _ = p.service_host_requests();
            self.node.late.store(p.latency_samples(), Relaxed);
        }
        self.link.service();
        let _ = self.link.take_host_notifications();
        if let Some(w) = &self.window {
            self.link.service_run_loop();
            let _ = w.service_platform_events();
            if w.closed_by_user() || !w.is_open() {
                self.window = None;
            }
        }
        self.node.late.load(Relaxed) != before
    }
    pub fn take_dirty(&self) -> bool {
        self.link.take_dirty()
    }
    /// Whether the engine has let go, so the plugin can be destroyed here on the main thread.
    pub fn unused(&self) -> bool {
        Arc::strong_count(&self.node) == 1
    }
}

pub type Nodes = HashMap<u64, Arc<Node>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_cannot_name_any_file_as_a_plugin() {
        let mut r = PluginRef {
            edits: 0,
            id: 1,
            name: "Evil".into(),
            path: "/tmp/evil.vst3".into(),
            class_id: "0".repeat(32),
            state: Blob::default(),
        };
        assert!(locate(&r).unwrap_err().contains("not installed"));
        r.path = "\\\\server\\share\\evil.vst3".into();
        assert!(locate(&r).is_err());
    }

    /// Finds a plugin from the Ubuntu package dpf-plugins-vst3. Tests that need one check nothing without it.
    fn real(file: &str) -> Option<PluginRef> {
        let Some(path) = installed().into_iter().find(|p| p.ends_with(file)) else {
            eprintln!("{file} is not installed, nothing checked");
            return None;
        };
        let class_id = vst3_host::list_plugin_classes(&path).unwrap().classes[0].class_id.clone();
        Some(PluginRef {
            edits: 0,
            id: 7,
            name: file.into(),
            path: path.to_string_lossy().into(),
            class_id,
            state: Blob::default(),
        })
    }

    /// This one answers with "not a number" for every sample until its knobs are turned.
    #[test]
    fn a_broken_effect_lets_the_sound_through() {
        let Some(r) = real("ZamEQ2.vst3") else { return };
        let live = Live::load(&r, 48000.0).unwrap();
        let mut buf = [[0.25, -0.5]; 128];
        live.node.effect(
            true,
            &mut buf,
            Moment { playing: true, bpm: 120.0, meter: Meter::default(), ticks: 0.0, secs: 0.0, rate: 48000.0 },
            false,
        );
        assert_eq!(buf, [[0.25, -0.5]; 128]);
    }

    #[test]
    fn plugin_notes_start_and_stop() {
        let Some(r) = real("Kars.vst3") else { return };
        let live = Live::load(&r, 48000.0).unwrap();
        let mut p = Project::demo();
        p.channels.truncate(1);
        p.channels[0].instrument = Instrument::Plugin(r);
        p.patterns = vec![Pattern::new("P".into(), 1)];
        p.patterns[0].notes[0].push(Note::new(0, PPQ, 69, 1.0));
        p.clips.clear();
        p.sanitize();
        p.bpm = 120.0;
        let nodes = HashMap::from([(7, live.node.clone())]);
        let samples = vec![None; p.channels.len()];
        let out =
            crate::engine::render(crate::engine::Song::compile(&p, samples, 0).with_plugins(&nodes), false, 48000);
        let loud = |a: usize, b: usize| out[a..b].iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(loud(0, 12000) > 0.02);
        assert!(loud(30000, 40000) < 0.001, "the note never stopped");
        assert!(live.state().is_some());
    }
}
