#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auto;
mod dsp;
mod engine;
mod files;
mod flac;
mod listen;
mod mcp;
mod midi;
mod model;
mod notes;
mod plugins;
mod presets;
mod record;
mod sections;
mod sounds;
mod stretch;
mod tools;
mod ui;

use eframe::egui;
use std::path::{Path, PathBuf};

/// Loads a song with everything it uses. The plugins must outlive the song.
fn ready(project: &Path) -> Result<(engine::Song, Vec<plugins::Live>), String> {
    let p = files::load(project)?;
    let mut samples = vec![];
    for c in &p.channels {
        samples.push(match &c.instrument {
            model::Instrument::Sampler(s) if !s.path.is_empty() => Some(files::load_audio(Path::new(&s.path))?.into()),
            _ => None,
        });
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
    let song = engine::Song::compile(&p, samples, 0).with_plugins(&nodes).with_audio(audio);
    if std::env::args().any(|a| a == "--bench") {
        println!("Preparing the song after an edit: {:.2} ms", t.elapsed().as_secs_f32() * 1000.0);
    }
    Ok((song, loaded))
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

/// `ferrobeat --render song.fbeat out.wav` exports without opening a window.
fn render(project: &Path, out: &Path) -> Result<(), String> {
    let (song, _plugins) = ready(project)?;
    files::write_wav(out, &engine::render(song, true, 48000), 48000)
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
            _ => Err("Usage: ferrobeat --render song.fbeat out.wav".into()),
        };
        if let Err(e) = r {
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
