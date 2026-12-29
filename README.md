# Ferrobeat

A pattern-based music studio for Linux and Windows, written in Rust.

![The demo song playing](docs/screenshot.png)

## Run it

    cargo run --release

On Debian or Ubuntu, install the build dependencies first:

    sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libwayland-dev

On Linux, the file windows need `xdg-desktop-portal` or `zenity`. Most desktops include one of them.

Build for Windows from Linux with `mingw-w64` installed:

    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

Export without opening the window: `ferrobeat --render song.fbeat out.wav`

Press F1 in the app for the shortcuts.

## What works

- Channel rack with step buttons, any pattern length up to 256 steps, swing
- Two-oscillator synth, four synthesised drums, WAV sampler
- Piano roll with move, resize, select, copy and paste, velocity
- Playlist with 12 lanes
- Mixer with 8 inserts and a master: drive, EQ, compressor, delay, reverb
- Live playing and recording from the computer keyboard or a MIDI keyboard
- Undo, project files, 24-bit WAV export

## Not there yet

VST3 and CLAP plugins, automation, audio clips and audio recording, MIDI file import and export, ASIO.

## How the code is laid out

| File | Job |
| --- | --- |
| `src/model.rs` | The song document. Plain data, saved as JSON |
| `src/dsp.rs` | Voices and effects |
| `src/engine.rs` | Real-time engine: scheduling, mixing, offline render |
| `src/audio.rs` | Sound card and MIDI input |
| `src/files.rs` | Projects, WAV reading and writing |
| `src/ui/` | The window |

The one rule to keep: `Engine::process` runs on the audio thread and must never allocate, free, lock
or touch files. The UI edits its own `Project`, compiles it into an immutable `Song`, and sends that
over a lock-free ring. The engine sends the old one back so the UI thread frees it.
