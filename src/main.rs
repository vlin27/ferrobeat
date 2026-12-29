#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auto;
mod dsp;
mod engine;
mod files;
mod mcp;
mod midi;
mod model;
mod plugins;
mod record;
mod tools;
mod ui;

use eframe::egui;
use std::path::{Path, PathBuf};

/// `ferrobeat --render song.fbeat out.wav` exports without opening a window.
fn render(project: &Path, out: &Path) -> Result<(), String> {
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
    let audio = p.audio.iter().map(|c| Ok(Some(files::load_audio(Path::new(&c.path))?.into())));
    let audio = audio.collect::<Result<_, String>>()?;
    let song = engine::Song::compile(&p, samples, 0).with_plugins(&nodes).with_audio(audio);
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
