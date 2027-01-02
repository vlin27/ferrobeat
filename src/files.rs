//! Project files, sample loading and sound export.

use crate::dsp::Sample;
use crate::model::*;
use std::path::Path;

pub const EXT: &str = "fbeat";

/// A folder for things that can be made again.
pub fn cache_dir() -> Option<std::path::PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?
    };
    let dir = base.join("ferrobeat");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Writes beside the target first, so a crash mid-save cannot destroy the old file.
pub fn save(project: &Project, path: &Path) -> Result<(), String> {
    let text = serde_json::to_string_pretty(project).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("fbeat-tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("Could not save: {e}"))
}

/// Opens a song, and tells what it says that has no effect.
pub fn load_checked(path: &Path) -> Result<(Project, Vec<String>), String> {
    let p = load(path)?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not open: {e}"))?;
    let strange = serde_json::from_str(&text).map_or(vec![], |v| crate::strangers::find(&v, &p));
    Ok((p, strange))
}

pub fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not open: {e}"))?;
    let mut p: Project = serde_json::from_str(&text).map_err(|e| format!("Not a valid project file: {e}"))?;
    if p.version > FORMAT_VERSION {
        return Err("This project was made with a newer version of the app.".into());
    }
    p.sanitize();
    Ok(p)
}

pub const AUDIO: [&str; 4] = ["wav", "flac", "mp3", "ogg"];
pub fn is_audio(p: &Path) -> bool {
    p.extension().is_some_and(|e| AUDIO.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

pub fn load_audio(path: &Path) -> Result<Sample, String> {
    if let Some(p) = path.to_str().filter(|p| p.starts_with(crate::made::HEAD)) {
        return crate::made::load(p);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some((file, left, right)) = path.to_str().and_then(crate::banks::in_font) {
        return crate::banks::font_sound(file, left, right).map_err(|e| format!("Could not read {name}: {e}"));
    }
    let r = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) { load_wav(path) } else { decode(path) };
    r.map_err(|e| format!("Could not read {name}: {e}"))
}

fn load_wav(path: &Path) -> Result<Sample, String> {
    let err = |e: hound::Error| e.to_string();
    let mut r = hound::WavReader::open(path).map_err(err)?;
    let spec = r.spec();
    let data: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>().map_err(err)?,
        hound::SampleFormat::Int => {
            let k = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|s| s as f32 * k)).collect::<Result<_, _>>().map_err(err)?
        }
    };
    stereo(&data, spec.channels as usize, spec.sample_rate)
}

fn stereo(data: &[f32], channels: usize, rate: u32) -> Result<Sample, String> {
    if channels == 0 || rate == 0 {
        return Err("it holds no sound".into());
    }
    let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
    let frames = data.chunks_exact(channels).map(|f| [ok(f[0]), ok(f[(channels > 1) as usize])]).collect();
    Ok(Sample { rate: rate as f32, frames })
}

/// FLAC, MP3 and OGG Vorbis.
fn decode(path: &Path) -> Result<Sample, String> {
    use symphonia::core::errors::Error;
    use symphonia::core::formats::{TrackType, probe::Hint};
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let stream = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("it holds no sound")?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("it holds no sound")?;
    let mut decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default()).map_err(|e| e.to_string())?;
    let id = track.id;
    let (mut all, mut part): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
    let (mut channels, mut rate) = (0, 0);
    // A damaged or cut-off file still gives what could be read before that point.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(b) => {
                (channels, rate) = (b.spec().channels().count(), b.spec().rate());
                part.resize(b.samples_interleaved(), 0.0);
                b.copy_to_slice_interleaved(&mut part);
                all.extend_from_slice(&part);
            }
            Err(Error::DecodeError(_)) => {}
            Err(_) => break,
        }
    }
    stereo(&all, channels, rate)
}

/// Choices that stay from one start to the next.
#[derive(Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sample_folders: Vec<std::path::PathBuf>,
    /// Empty means the system default.
    pub output: String,
    pub input: String,
    pub buffer: Option<u32>,
    /// Low, medium or tall tracks: -1, 0 or 1.
    pub track_size: i32,
    /// How wide or high the person made the panels, by name.
    pub panels: std::collections::BTreeMap<String, f32>,
    /// Sounds the person saved.
    pub presets: Vec<crate::presets::Preset>,
}
fn settings_file() -> Option<std::path::PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(base.join("ferrobeat").join("settings.json"))
}
impl Settings {
    pub fn load() -> Settings {
        let text = settings_file().and_then(|p| std::fs::read_to_string(p).ok());
        text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let p = settings_file().ok_or("Could not find a place for settings.")?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let r = std::fs::create_dir_all(p.parent().unwrap_or(&p)).and_then(|_| std::fs::write(&p, text));
        r.map_err(|e| format!("Could not save settings: {e}"))
    }
}

/// Writes a sound file in the format its name asks for.
pub fn write_audio(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("flac")) {
        write_flac(path, frames, rate)
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        write_mp3(path, frames, rate)
    } else {
        write_wav(path, frames, rate)
    }
}

fn write_flac(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    let whole = |s: f32| (s.clamp(-1.0, 1.0) * 8_388_607.0) as i32;
    let frames: Vec<[i32; 2]> = frames.iter().map(|f| f.map(whole)).collect();
    std::fs::write(path, crate::flac::encode(&frames, rate)).map_err(|e| format!("Could not export: {e}"))
}

/// At 320 kbps, the most that MP3 has, so that it is hard to tell from the WAV.
fn write_mp3(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    // MP3 ends at 48 kHz, and a song with plugins comes at the sound card's rate.
    let (mut thin, mut rate) = (None, rate);
    while rate > 48000 && rate.is_multiple_of(2) {
        thin = Some(halve(thin.as_deref().unwrap_or(frames)));
        rate /= 2;
    }
    let data: Vec<f32> =
        thin.as_deref().unwrap_or(frames).iter().flatten().map(|s| s.clamp(-1.0, 1.0)).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let set = rusty_mp3::Mp3EncoderConfig { bitrate_kbps: 320, vbr_quality: None };
    let r = rusty_mp3::Mp3Encoder::new(set).encode_f32_parallel(&data, 2, rate, threads);
    let b = r.map_err(|e| format!("Could not export: {e}"))?;
    std::fs::write(path, b).map_err(|e| format!("Could not export: {e}"))
}

/// Half the sample rate, without what the lower rate cannot hold.
fn halve(x: &[[f32; 2]]) -> Vec<[f32; 2]> {
    const SIDE: i64 = 64;
    let weight = |k: i64| {
        let t = k as f32 * std::f32::consts::PI;
        let sinc = if k == 0 { 0.46 } else { (t * 0.46).sin() / t };
        let w = t / (SIDE + 1) as f32;
        sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
    };
    let w: Vec<f32> = (-SIDE..=SIDE).map(weight).collect();
    let at = |i: i64| usize::try_from(i).ok().and_then(|i| x.get(i)).copied().unwrap_or_default();
    (0..x.len().div_ceil(2) as i64)
        .map(|i| {
            let parts = w.iter().zip(i * 2 - SIDE..).map(|(w, j)| at(j).map(|s| s * w));
            parts.fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]])
        })
        .collect()
}

/// Writes the song, and with `tracks` each mixer insert beside it, as "name - 3 Bass.wav".
/// Returns how many files it wrote.
pub fn write_song(
    path: &Path,
    r: &crate::engine::Rendered,
    p: &Project,
    rate: u32,
    tracks: bool,
) -> Result<usize, String> {
    write_audio(path, &r.master, rate)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let mut n = 1;
    for (i, v) in r.taps.inserts.iter().enumerate().filter(|_| tracks) {
        if v.iter().flatten().all(|s| s.abs() < 1e-6) {
            continue;
        }
        let safe = |c: char| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' };
        let name: String = p.inserts[i].name.chars().map(safe).collect();
        let to = path.with_file_name(format!("{stem} - {i} {}.{ext}", name.trim()));
        if to.exists() {
            return Err(format!("{} exists already, so not every track was written.", to.display()));
        }
        write_audio(&to, v, rate)?;
        n += 1;
    }
    Ok(n)
}

pub fn write_wav(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    let spec =
        hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let run = || -> hound::Result<()> {
        let mut w = hound::WavWriter::create(path, spec)?;
        for s in frames.iter().flatten() {
            w.write_sample((s.clamp(-1.0, 1.0) * 8_388_607.0) as i32)?;
        }
        w.finalize()
    };
    run().map_err(|e| format!("Could not export: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trip() {
        let path = std::env::temp_dir().join(format!("fb-{}.fbeat", std::process::id()));
        let p = Project::demo();
        save(&p, &path).unwrap();
        save(&p, &path).unwrap(); // overwriting must work too
        assert_eq!(load(&path).unwrap(), p);
        std::fs::write(&path, "{").unwrap();
        assert!(load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn an_older_song_is_saved_in_the_current_format() {
        let path = std::env::temp_dir().join(format!("fb-old-{}.fbeat", std::process::id()));
        let number = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap()).unwrap()["version"].clone();
        let mut old = serde_json::to_value(Project::demo()).unwrap();
        old["version"] = 8.into();
        std::fs::write(&path, old.to_string()).unwrap();
        let (p, strange) = load_checked(&path).unwrap();
        assert!(strange.is_empty(), "{strange:?}");
        assert_eq!(number(), 8, "opening alone leaves the file as it is");
        save(&p, &path).unwrap();
        assert_eq!(number(), FORMAT_VERSION);
        // So an app that only knows older formats refuses it, just as this one refuses a newer one.
        old["version"] = (FORMAT_VERSION + 1).into();
        std::fs::write(&path, old.to_string()).unwrap();
        assert!(load(&path).unwrap_err().contains("newer version"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn wav_round_trip() {
        let path = std::env::temp_dir().join(format!("fb-{}.wav", std::process::id()));
        write_wav(&path, &[[0.5, -0.5], [1.0, -1.0]], 48000).unwrap();
        let s = load_audio(&path).unwrap();
        assert_eq!(s.rate, 48000.0);
        assert!((s.frames[0][0] - 0.5).abs() < 1e-5 && (s.frames[1][1] + 1.0).abs() < 1e-5);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mp3_comes_back_close_and_in_place() {
        let p = std::env::temp_dir().join(format!("fb-{}.mp3", std::process::id()));
        for (rate, out) in [(44100, 44100), (48000, 48000), (96000, 48000), (176400, 44100)] {
            let wave = |hz: f32, i: usize, r: u32| (i as f32 * hz * std::f32::consts::TAU / r as f32).sin() * 0.5;
            // At the higher rates, a tone that the file cannot hold must go instead of folding down.
            let high = |i| if rate > 48000 { wave(30000.0, i, rate) * 0.5 } else { 0.0 };
            let n = rate as usize;
            let x: Vec<[f32; 2]> = (0..n).map(|i| [wave(440.0, i, rate) + high(i), wave(1000.0, i, rate)]).collect();
            write_audio(&p, &x, rate).unwrap();
            let s = load_audio(&p).unwrap();
            assert_eq!(s.rate, out as f32);
            // The length is kept, and so is the place in time: this is what a loop needs.
            assert_eq!(s.frames.len(), out as usize, "at {rate}");
            let off = |i: usize| (s.frames[i][0] - wave(440.0, i, out)).abs() + (s.frames[i][1] - wave(1000.0, i, out)).abs();
            let worst = (2000..out as usize - 2000).map(off).fold(0.0, f32::max);
            assert!(worst < 0.01, "{worst} at {rate}");
        }
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn flac_comes_back_as_it_was() {
        let x: Vec<[f32; 2]> =
            (0..30_000).map(|i| [(i as f32 * 0.05).sin() * 0.5, (i as f32 * 0.31).sin() * 0.9]).collect();
        let dir = std::env::temp_dir();
        let p = dir.join(format!("fb-{}.flac", std::process::id()));
        write_audio(&p, &x, 48000).unwrap();
        let s = load_audio(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!((s.rate, s.frames.len()), (48000.0, x.len()));
        assert!(s.frames.iter().zip(&x).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6));
    }
}
