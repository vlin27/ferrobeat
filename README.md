# Ferrobeat

A pattern-based music studio for Linux and Windows, written in Rust.

![The demo song playing](docs/screenshot.png)

## Run it

    cargo run --release

On Debian or Ubuntu, install the build dependencies first:

    sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libxcb1-dev

On Linux, the file windows need `xdg-desktop-portal` or `zenity`. Most desktops include one of them.

Build for Windows from Linux with `mingw-w64` installed:

    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

Export without opening the window: `ferrobeat --render song.fbeat out.wav`

Measure how hard a song is on the processor: `ferrobeat --bench song.fbeat`

Press F1 in the app for the shortcuts.

## What works

- Channel rack with step buttons, any pattern length up to 256 steps, swing
- Two-oscillator synth, four synthesised drums, sampler
- Fit tempo: stretches a recording to the song's tempo without changing its pitch
- Tracks stay in time when a plugin delays its sound
- Piano roll with move, resize, select, copy and paste, velocity
- Playlist with 12 lanes
- Mixer with 8 inserts and a master: drive, EQ, compressor, delay, reverb
- Live playing and recording from the computer keyboard or a MIDI keyboard
- VST3 instruments and effects, with their own windows
- Automation: right-click a knob, fader, plugin setting or the tempo, choose Automate, then draw its curve
- Audio clips on the playlist, from WAV, FLAC, MP3 and OGG files
- Recording from a microphone or instrument onto the playlist, lined up with the song. Files go to `Music/Ferrobeat`
- Sample browser: click to listen, drag to the playlist, double-click for a sampler channel
- Undo, project files, 24-bit WAV export, MIDI file import and export

## Let an AI assistant edit the song

Ferrobeat has an MCP server. Turn it on under Options, AI control. That window also shows the setup command, such as:

    claude mcp add ferrobeat -- /path/to/ferrobeat --mcp

It only listens on this computer, starts switched off every time, and each edit is one undo step. The assistant can
edit, play and export to new WAV files. It cannot open project files or save over them.

## Add singing

[Ferrovox](singer/README.md), in `singer/`, is a second MCP server that sings. The assistant writes lyrics and a melody
for the open song, Ferrovox turns them into a vocal, and Ferrobeat places it on the playlist.

## Use VST3 plugins

Install plugins in the usual folder: `C:\Program Files\Common Files\VST3` on Windows, `~/.vst3` or `/usr/lib/vst3` on
Linux. Then use Add channel, VST3 instrument, or "+ VST3 effect" in the mixer.

- Plugins must match your system: Windows plugins run on Windows, Linux plugins on Linux.
- A plugin runs inside Ferrobeat, so one that crashes closes the app. Unsaved work is copied every minute and before
  a plugin loads, and offered back at the next start.
- A song can only load plugins from the standard folders, never from a path hidden in the file.
- Plugins that delay the sound, such as look-ahead limiters, are not lined up with the other tracks yet.
- On Wayland, plugin windows need XWayland.

## Not there yet

VST2 and CLAP plugins, hearing the microphone through the app, ASIO.

## How the code is laid out

| File | Job |
| --- | --- |
| `src/model.rs` | The song document. Plain data, saved as JSON |
| `src/dsp.rs` | Voices and effects |
| `src/engine.rs` | Real-time engine: scheduling, mixing, offline render |
| `src/auto.rs` | Automation curves and what they can control |
| `src/plugins.rs` | Finding, loading and running VST3 plugins |
| `src/record.rs` | Recording from a microphone or instrument |
| `src/audio.rs` | Sound card and MIDI input |
| `src/files.rs` | Projects, WAV reading and writing |
| `src/midi.rs` | MIDI files |
| `src/stretch.rs` | Fitting recordings to the tempo |
| `src/tools.rs` | The edits an AI assistant can make |
| `src/mcp.rs` | The MCP server and its link to the open app |
| `src/ui/` | The window |
| `singer/` | Ferrovox, the singer. Python, on its own |

The one rule to keep: `Engine::process` runs on the audio thread and must never allocate, free, wait for a
lock or touch files. The UI edits its own `Project`, compiles it into an immutable `Song`, and sends that
over a lock-free ring. The engine sends the old one back so the UI thread frees it.
