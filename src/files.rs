//! Project files, sample loading and WAV export.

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
    let name = path.file_name().unwrap_or_default().to_string_lossy();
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

pub fn write_wav(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    let spec =
        hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let run = || -> hound::Result<()> {
        let mut w = hound::WavWriter::create(path, spec)?;
        for s in frames.iter().flatten() {
            w.write_sample((s * 8_388_607.0) as i32)?;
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
    fn wav_round_trip() {
        let path = std::env::temp_dir().join(format!("fb-{}.wav", std::process::id()));
        write_wav(&path, &[[0.5, -0.5], [1.0, -1.0]], 48000).unwrap();
        let s = load_audio(&path).unwrap();
        assert_eq!(s.rate, 48000.0);
        assert!((s.frames[0][0] - 0.5).abs() < 1e-5 && (s.frames[1][1] + 1.0).abs() < 1e-5);
        std::fs::remove_file(path).unwrap();
    }
}
