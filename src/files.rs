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

pub fn load_wav(path: &Path) -> Result<Sample, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let err = |e: hound::Error| format!("Could not read {name}: {e}");
    let mut r = hound::WavReader::open(path).map_err(err)?;
    let spec = r.spec();
    let data: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>().map_err(err)?,
        hound::SampleFormat::Int => {
            let k = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|s| s as f32 * k)).collect::<Result<_, _>>().map_err(err)?
        }
    };
    let n = spec.channels.max(1) as usize;
    let frames = data.chunks_exact(n).map(|f| [f[0], f[if n > 1 { 1 } else { 0 }]]).collect();
    Ok(Sample { rate: spec.sample_rate as f32, frames })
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
        let s = load_wav(&path).unwrap();
        assert_eq!(s.rate, 48000.0);
        assert!((s.frames[0][0] - 0.5).abs() < 1e-5 && (s.frames[1][1] + 1.0).abs() < 1e-5);
        std::fs::remove_file(path).unwrap();
    }
}
