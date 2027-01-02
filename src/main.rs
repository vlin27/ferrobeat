#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![recursion_limit = "256"]

mod audio;
mod auto;
mod banks;
mod bass;
mod basses;
mod drumkits;
mod drums;
mod distortion;
mod dsp;
mod editing;
mod echoroom;
mod effects;
mod engine;
mod eqfilter;
mod files;
mod flac;
#[cfg(test)]
mod fuzz;
mod genre_sounds;
mod instruments;
mod listen;
mod loudness;
#[cfg(target_os = "macos")]
mod mac;
mod made;
mod mcp;
mod measured;
mod midi;
mod model;
mod motion;
mod movement;
mod moves;
mod notes;
mod overtones;
mod parts;
mod plugins;
mod presets;
mod record;
mod recordings;
mod roll;
mod sampling;
mod sections;
mod skills;
mod sounds;
mod stereo;
mod voice;
mod stretch;
mod styles;
mod strings_keys;
mod strings_keys_presets;
mod strangers;
mod super_sampler;
mod super_samplers;
mod super_synth;
mod super_synths;
mod tools;
mod tracks;
mod ui;

use eframe::egui;
use std::path::{Path, PathBuf};

/// Loads a song with everything it uses. The plugins must outlive the song.
fn ready(project: &Path) -> Result<(engine::Song, Vec<plugins::Live>), String> {
    let (p, strange) = files::load_checked(project)?;
    strange.iter().for_each(|s| eprintln!("Warning: {s}"));
    let mut samples = vec![];
    let recs = dsp::super_sampler::load_all(&p)?;
    for c in &p.channels {
        samples.push(match &c.instrument {
            model::Instrument::Sampler(s) if !s.path.is_empty() => {
                let x = files::load_audio(Path::new(&s.path))?;
                let made = stretch::Plan::sampler(s, &x, p.bpm).map(|plan| plan.run(&x));
                Some(made.unwrap_or(x).into())
            }
            _ => None,
        });
    }
    let mut layers = vec![];
    for c in &p.channels {
        let mut mine = vec![];
        for f in c.instrument.pad_files() {
            mine.push(if f.is_empty() { None } else { Some(files::load_audio(Path::new(f))?.into()) });
        }
        layers.push(mine);
    }
    let mut loaded = vec![];
    let mut nodes = plugins::Nodes::new();
    for r in p.plugins() {
        let l = plugins::Live::load(r, 48000.0)?;
        nodes.insert(r.id, l.node.clone());
        loaded.push(l);
    }
    let tempo = auto::Tempo::new(&p);
    let audio = p.audio.iter().map(|c| {
        let s = files::load_audio(Path::new(&c.path))?;
        Ok(Some(if c.is_made() { stretch::Plan::new(c, &tempo).run(&s) } else { s }.into()))
    });
    let audio = audio.collect::<Result<_, String>>()?;
    let t = std::time::Instant::now();
    let song = engine::Song::compile(&p, samples, 0).with_layers(layers).with_recs(recs).with_plugins(&nodes).with_audio(audio);
    if std::env::args().any(|a| a == "--bench") {
        println!("Preparing the song after an edit: {:.2} ms", t.elapsed().as_secs_f32() * 1000.0);
    }
    Ok((song, loaded))
}

/// `ferrobeat --sound "Grand piano" 60 0.8 2 4 note.wav` writes one note of a sound: key, velocity, seconds held and
/// seconds in all. Without anything more it lists the sounds. Also takes the name of a measured instrument, to compare it with the real one.
fn sound(words: &[std::borrow::Cow<str>]) -> Result<(), String> {
    if words.is_empty() {
        for p in presets::all() {
            let (lo, hi) = p.instrument.range().unwrap_or((0, 0));
            println!("{}\t{}\t{lo}\t{hi}", p.name, p.group);
        }
        return Ok(());
    }
    let [name, numbers @ .., out] = words else {
        return Err("Usage: --sound name key velocity held total out.wav".into());
    };
    let n: Vec<f32> = numbers.iter().filter_map(|w| w.parse().ok()).collect();
    let [key, vel, held, total] = n[..] else { return Err("Give four numbers: key, velocity, held, total".into()) };
    let ins = if let Some(body) = measured::Body::new(name) {
        model::Instrument::Struck(sounds::Struck { body, human: 0.0, ..Default::default() })
    } else if let Some(body) = measured::Breath::new(name) {
        let vibrato = 0.0;
        model::Instrument::Held(sounds::Held { body, vibrato, ..Default::default() })
    } else if let Some(p) = presets::find(name, &[]) {
        p.instrument
    } else {
        return Err(format!("No sound is called {name}."));
    };
    if let model::Instrument::Held(s) = &ins {
        s.body.prepare();
    }
    let rate = 48000.0;
    let mut frames = vec![[0.0; 2]; (total * rate) as usize];
    let mut v = dsp::Voice::ready();
    v.start(0, key as u8, vel, (held * rate) as f64, 0, 1);
    for part in frames.chunks_mut(512) {
        if !v.active {
            break;
        }
        v.render(part, &dsp::Play { ins: &ins, sample: None, rate, ticks: 1.0, pitch: 0.0 });
    }
    files::write_wav(Path::new(out.as_ref()), &frames, 48000)
}

/// `ferrobeat --bench song.fbeat` measures how hard a song is to play in real time.
fn bench(project: &Path) -> Result<(), String> {
    const BLOCK: usize = 512;
    let (song, _plugins) = ready(project)?;
    println!("Plugins delay the sound by {} frames", song.late());
    let (mut times, voices) = engine::bench(song, 48000, BLOCK);
    if times.is_empty() {
        return Err("The song's playlist is empty.".into());
    }
    let share = |t: f32| t * 48000.0 / BLOCK as f32 * 100.0;
    println!("Most notes at once: {voices}");
    println!("Average load: {:.1}% of one core", share(times.iter().sum::<f32>() / times.len() as f32));
    times.sort_by(f32::total_cmp);
    println!("Slowest 1 in 1000 blocks: {:.1}%", share(times[times.len() - 1 - times.len() / 1000]));
    println!("Slowest block: {:.1}%", share(times[times.len() - 1]));
    let late = times.iter().filter(|t| share(**t) > 100.0).count();
    println!("Blocks that would be late: {late} of {}", times.len());
    Ok(())
}

/// `ferrobeat --render song.fbeat out.wav` exports without opening a window. Also to .flac and .mp3.
fn render(project: &Path, out: &Path) -> Result<(), String> {
    let (song, _plugins) = ready(project)?;
    files::write_audio(out, &engine::render(song, true, 48000), 48000)
}

fn main() -> eframe::Result {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    if args.first().is_some_and(|a| a.as_os_str() == "--mcp") {
        mcp::run_stdio();
        return Ok(());
    }
    if let [flag, path] = &args[..]
        && flag.as_os_str() == "--scan-plugin"
    {
        if let Err(e) = plugins::scan_one(path) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.first().is_some_and(|a| a.as_os_str() == "--render") {
        let r = match &args[1..] {
            [p, o] => render(p, o),
            _ => Err("Usage: ferrobeat --render song.fbeat out.wav, or out.flac or out.mp3".into()),
        };
        if let Err(e) = r {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.first().is_some_and(|a| a.as_os_str() == "--sound") {
        let words: Vec<_> = args[1..].iter().map(|a| a.to_string_lossy()).collect();
        if let Err(e) = sound(&words) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if let [flag, path] = &args[..]
        && flag.as_os_str() == "--bench"
    {
        if let Err(e) = bench(path) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_app_id("ferrobeat"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Ferrobeat", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc, args.into_iter().next())))))
}
