# Ferrobeat

A pattern-based music studio for Linux, Windows and macOS, written in Rust.


![A song in Ferrobeat](docs/ferrobeat.png)

## Run it

    cargo run --release

On Debian or Ubuntu, install the build dependencies first:

    sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libxcb1-dev

On Linux, the file windows need `xdg-desktop-portal` or `zenity`. Most desktops include one of them.

### On a Mac

It works on Macs with Apple silicon (M1 and later) and with Intel. Open the app called Terminal and paste these lines
one at a time:

1. Apple's build tools. A window asks to install them. Wait until it says it is done.

        xcode-select --install

2. Rust. Press Return when it asks how to install.

        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

3. Close Terminal and open it again, so that it finds Rust. Then build Ferrobeat, which takes some minutes:

        cargo install --locked --git https://github.com/vlin27/ferrobeat

4. Start it. Leave Terminal open while you use it.

        ferrobeat

To get a newer version, do step 3 again. If it says that Rust is too old, run `rustup update` first.
The first time you record, macOS asks whether Terminal may use the microphone. Without a yes, recordings are silent.

### Other ways to use it

Build for Windows from Linux with `mingw-w64` installed:

    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

Export without opening the window: `ferrobeat --render song.fbeat out.wav` (or `.flac`, `.mp3`)

Measure how hard a song is on the processor: `ferrobeat --bench song.fbeat`

List the built-in sounds, or write one note of a sound to a file:

    ferrobeat --sound
    ferrobeat --sound "Grand piano" 60 0.8 1.5 3 note.wav   # key, velocity, seconds held, seconds in all

Press F1 in the app for the shortcuts. On a Mac, use Cmd where this page says Ctrl, and hold Fn for the F keys.

## What works

**The whole song on one screen**

- A timeline where each track has its own volume, pan and effects beside it, and the notes, effects and sound of the
  chosen track are below. Drag a track, a section or a panel by its edge to resize it
- Right-click a section to copy, clear or fill what the chosen track plays in it, or to give it notes of its own there
- By section sets the volume, pan, brightness or reverb of a track with one slider for each section
- Give tracks and sections your own name, icon and color, put them in any order, and hide or copy tracks

**Sounds**

- 224 real instruments: pianos, organs, mallets, guitars, basses, strings, brass, woodwinds, choirs, instruments from
  around the world, drums and percussion. All generated as you play, from measurements of real ones. No recordings inside
- 64 synth sounds and drum machines, and 17 drum kits, from trap and drill to house, amapiano, rock and jazz. Save your own
- Pick a family and a sound. The few knobs that matter most come first, and every other setting below them
- Synth with unison, sub, noise, pitch drop, filter and wobble; FM synth; plucked strings; 14 synthesised drums; sampler
- Samples have a filter, and an envelope and wobble each for volume, pan, filter and pitch
- 808s with slide notes, mono channels with glide, cut groups for hats
- Bass: a clean low layer under a body of two tones, an acid tone, FM or a bass guitar, with six filters, distortion, its
  own effects, step patterns and an arpeggiator. A Character switch (Clean, Warm, Vintage, Aggressive) changes how it is
  worked out, not what the knobs mean. Wobbles, envelopes, eight macro knobs and a pad can turn any other knob. 40 sounds
  and 24 patterns come with it
- Synth: six tones that can bend each other (FM), sounds drawn or copied from a recording or a picture as up to 256
  overtones, two filters, a rhythm gate, step patterns and an arpeggiator, up to four layers, and the same Character
  switch. It can roll a new sound by chance and keep the parts you like. 40 sounds, 16 patterns and 12 gate rhythms come
  with it
- Drums: 32 pads, each made of a sliding tone, a second tone, a click, noise or metal, a worked-out drum skin, a real
  drum's measurements and your own sound files, in any mix. A filter, drive, repeats, cut groups and a mixer track for each
  pad, 16 step patterns, and the same Character switch and movement as Bass. 42 drums, 12 kits and 25 beats come with it
- Strings, guitar and keys: any measured instrument, an organ, or a string worked out from scratch, played as a person
  plays it. It lays chords over the strings of 14 tunings and strums or picks them in a rhythm, with twelve ways to play a
  note, from palm-muted to harmonics, and the noises of the hands. Then a pickup, a wooden body, strings that ring along, a
  wah, nine amplifiers with eight loudspeakers, a turning speaker, and the same Character switch and movement as Bass. 44
  sounds and 12 rhythms come with it
- Sampler: up to 256 recordings, spread over the keys and over how hard you play, from sound files, SoundFonts (SF2) or
  SFZ instruments. It plays them whole, in slices, as a cloud of grains, or like a record under a hand along paths you
  draw. It loops, stretches to the tempo, follows playing that speeds up and slows down, and has an editor to cut, clean,
  fade and stretch the recording itself. Two filters, movement, effects and the same Character switch. 37 sounds, 18
  recordings that the app makes by itself, and 12 scratching movements come with it
- Simple sampler: record or load one sound, trim it, loop it, and play it in tune from the keys. It can become a Sampler
- Slice a recording at every hit, by beats or by hand, and give each slice its own loudness, panning, pitch and direction
- Stretch a sample to the song's tempo, or move its pitch and leave its speed alone
- Resample: turn a note, a pattern or part of the song into a new sample. Files go to `Music/Ferrobeat/Samples`
- VST3 instruments and effects, with their own windows

**Writing**

- Time signatures such as 3/4, 6/8 and 7/8, for the whole song
- Step buttons for drums, patterns of up to 256 steps, swing per channel
- Notes on a grid with chords, scales, slides, ghost notes, quantize, strum, arpeggio, humanize, chop and more
- Velocity, pan, fine tuning, filter and release for each note, drawn below the notes
- Live playing and recording from the computer keyboard or a MIDI keyboard, with its sustain pedal and pitch bend wheel
- 24 tracks: select, copy, repeat and cut parts
- Sections such as Verse and Chorus, which move, copy and stretch with all their music
- Automation: right-click a knob, fader, plugin setting or the tempo, choose Automate, then draw its curve
- MIDI controllers: right-click a knob, fader, plugin setting or the tempo, choose Link to a MIDI knob, then turn a knob
  on the controller. Knobs with end stops and endless ones both work. Links are saved with the song
- Undo for everything

**Recordings**

- Audio clips from WAV, FLAC, MP3 and OGG files. Fit tempo stretches one to the song without changing its pitch
- Change a clip's pitch with or without its speed, play it backwards, and fade it in and out
- Recording from a microphone or instrument onto the timeline, lined up with the song. Files go to `Music/Ferrobeat`
- Hear the microphone through the mixer and its effects
- Sample browser: click to listen, drag to the timeline, double-click to play it with notes

**Mixing**

- 32 inserts and a master. Send any insert to others, to group tracks or share a reverb
- Up to 32 effects on each track, in any order, the same one more than once if you like. Drag to reorder
- Filter, three-band EQ and a seven-band one with a curve to drag, compressor, multiband compressor, transient shaper,
  limiter, soft clipper, drive, bit crusher, chorus, phaser, tremolo, delay, reverb, width and ducking (sidechain)
- Pitch shifter that takes whole chords and mixes, with a size for the throat or body and a sharp way for drums; octave
  below for bass and kicks; and a multiband delay, where eight bands from bass to treble each have echoes of their own
- EQ and filters, one effect for all shaping of tone: eight exact bands, a tone curve drawn by hand with eight versions to
  blend between, eight filters in a row or side by side with distortion, comb and vowel sounds, and movements, drawn
  patterns, a follower, macro knobs and a pad that turn any of it. With a Character switch, 27 ready-made sounds, a view
  of the sound as it plays, and two versions to compare
- Distortion, one effect for everything from warmth to destruction: three stages with nine curves and one to draw, three
  bands, digital damage, five pedals, and an amplifier with a speaker box. It keeps the volume even, so more is not louder
- Movement, one effect for all that moves: chorus, flanger, phaser and frequency shifter, chops and pumps along drawn
  volume patterns, half speed, stops, rewinds and scratches along drawn time patterns, stutters, and a pad to play by hand
- Stereo and volume: place, width for bass, middle and treble apart, a spread that is still whole in mono, mixing,
  delaying and turning each side, a guard against sound that vanishes in mono, and a view of left and right
- Voice, for singing, speech and anything that plays one note at a time: puts it in tune with a scale or with notes from
  the piano roll, up to four voices of harmony, the size of the throat, a vocoder with 4 to 128 bands and a synth of its
  own, and a view of what is sung. An assistant can write a sung melody down as notes
- Echo and room, one effect for all echoes and rooms: eight echoes with exact times, each with its own filter, distortion,
  blur and way of moving between left and right; a room, hall, plate, spring or slow bloom that fades in the time you
  set; and a space made from any sound file or from five built-in shapes. It can step back while the sound plays, or hold
  it for ever. The same Character switch and movements, and 23 ready-made sounds
- Loudness, one effect for everything about loud and quiet: a gate, the starts and tails of hits, bass, middle and treble
  each with a compressor, one for the whole, a soft clipper, a limiter that also catches peaks between the samples, and a
  loudness to reach by itself. A compressor can follow a drawn curve or another track. The same Character switch and
  movements, and 23 ready-made sounds
- Tracks stay in time when a plugin delays its sound

**Files**

- Export to 24-bit WAV, FLAC or 320 kbps MP3, with every track in a file of its own if you like. MIDI file import and export

## Let an AI assistant edit the song

Ferrobeat has an MCP server. Turn it on under Options, AI control. That window also shows the setup command, such as:

    claude mcp add ferrobeat -- /path/to/ferrobeat --mcp

Then ask for anything, exact or loose:

- "Make the snare 2 dB quieter" or "cut the pad above 3 kHz" changes that one setting and nothing else.
- "Make me a drum and bass song" starts with a few questions about mood, energy, main sound and length, so the track
  fits you. The less you say, the more typical it gets. Say "just make it" to skip the questions.

An assistant that has never seen Ferrobeat can start right away, because the app teaches it. The knowledge is in
skills: short guides for making a song, changing one and mixing, five that say what a mood, a tone, a groove, an era or a form means in settings, and one for each of 48 genres, from footwork to bossa
nova. Each genre guide says what defines the style, its song types, what to ask you, what to avoid and how to check the
result. A song type such as "neurofunk", or a word such as "darker" or "too muddy", turns the right knobs in one go.
Skills reach every kind of client: through the tool `get_skill`, as MCP resources, and through the MCP skills extension.
The prompts `make_song` and `change_song` start things off in clients with a prompt menu.

A new song comes out different every time. The assistant can then change every part of it, and its `listen` and `balance` tools measure the
result and set the levels.

It can sample too. "Chop up the piano" makes a recording of the song's own piano, cuts it and plays the pieces in a new
order. It measures a recording to know its note, tempo and hits.

The server only listens on this computer and starts switched off every time. Each edit to the song is one undo step.
The assistant can also save and open songs when you ask. It never opens one while you have unsaved changes, never
saves over another file, and before it first saves over your file it keeps your version next to it. It cannot record.

## Use VST3 plugins

Install plugins in the usual folder: `C:\Program Files\Common Files\VST3` on Windows, `/Library/Audio/Plug-Ins/VST3`
on a Mac, `~/.vst3` or `/usr/lib/vst3` on Linux. Then use Add track, VST3 instrument, or "+ VST3 effect" among a track's effects.

- Plugins must match your system: Windows plugins run on Windows, Mac plugins on a Mac, Linux plugins on Linux.
  On a Mac with Apple silicon they must be made for Apple silicon, or for both kinds.
- A plugin runs inside Ferrobeat, so one that crashes closes the app. Unsaved work is copied every minute and before
  a plugin loads, and offered back at the next start.
- A song can only load plugins from the standard folders, never from a path hidden in the file.
- On Wayland, plugin windows need XWayland.

## Where the instruments come from

Each real instrument is a small table of numbers: how loud each overtone is, how fast it fades, how much breath or
hammer noise there is. The scripts in `measure/` worked them out from free recordings. No recording is in this
repository or in the app. Thanks to the people who made them:

- Greg Sullivan, [E-Pianos](https://github.com/sfzinstruments/GregSullivan.E-Pianos) (CC BY 3.0)
- Jeff Learman, [jRhodes3c](https://github.com/sfzinstruments/jlearman.jRhodes3c) (CC BY 4.0) and SteelDrum (public domain)
- Lars Muldjord, [MuldjordKit](https://github.com/freepats/muldjordkit) (CC BY 4.0)
- Public domain (CC0): Versilian Studios' VCSL and VSCO 2 Community Edition, the FreePats project, karoryfer's saxophones,
  Virtuosity Drums and others listed in `measure/sources.py`

The koto, oud, duduk, tabla, taiko, choirs and distorted guitars, among others, are shaped by hand from related
measurements, so they are further from the real thing.

The type is [Hanken Grotesk](https://github.com/marcologous/hanken-grotesk), under the SIL Open Font License in `assets/fonts/OFL.txt`.

## Not there yet

VST2 and CLAP plugins, ASIO, a time signature that changes within a song. Pan, fine tuning, filter and release for each
note only reach the built-in instruments, not VST3 ones. VST3 effects always come after the built-in ones on a track.

## How the code is laid out

| File | Job |
| --- | --- |
| `src/model.rs` | The song document. Plain data, saved as JSON |
| `src/sounds.rs` | Every setting of the instruments and effects, with its range |
| `src/presets.rs` | Ready-made synth sounds and drum machines |
| `src/instruments.rs` | Ready-made real instruments and kits |
| `src/measured.rs` | What was measured on the real instruments: `struck.bin`, `held.bin` |
| `src/notes.rs` | Chords, scales and tools that change notes |
| `src/dsp.rs` | Voices and effects |
| `src/dsp/extras.rs` | Multiband delay, pitch shifter and octave below |
| `src/eqfilter.rs`, `src/dsp/eqfilter.rs` | EQ and filters: its settings, and its sound |
| `src/distortion.rs`, `src/dsp/distortion.rs` | Distortion |
| `src/movement.rs`, `src/movement.json`, `src/dsp/movement.rs` | Movement, and its drawn patterns |
| `src/stereo.rs`, `src/dsp/stereo.rs` | Stereo and volume |
| `src/loudness.rs`, `src/dsp/loudness.rs` | Loudness: its settings, and its sound |
| `src/voice.rs`, `src/dsp/voice.rs`, `src/dsp/vocoder.rs` | Voice: its settings, tuning and harmony, and the vocoder |
| `src/parts.rs` | Makes the settings of a large effect out of parts |
| `src/echoroom.rs`, `src/dsp/echoroom.rs`, `src/dsp/space.rs` | Echo and room: its settings, its sound, and the space made from a sound file |
| `src/moves.rs`, `src/dsp/moves.rs` | What turns the knobs of a large effect by itself |
| `src/effects.rs`, `src/effects.json` | Ready-made sounds and patterns for the large effects |
| `src/dsp/acoustic.rs` | Struck, plucked, bowed, blown and sung sounds, and the organ |
| `src/strings_keys.rs`, `src/dsp/strings_keys.rs`, `src/dsp/strings_keys/` | Strings, guitar and keys: its settings, and its sound |
| `src/strings_keys_presets.rs`, `src/strings_keys_presets.json` | Its ready-made sounds and rhythms |
| `src/engine.rs` | Real-time engine: scheduling, mixing, offline render |
| `src/auto.rs` | Automation curves and what they can control |
| `src/plugins.rs` | Finding, loading and running VST3 plugins |
| `src/record.rs` | Recording from a microphone or instrument |
| `src/audio.rs` | Sound card and MIDI input |
| `src/controller.rs`, `src/ui/links.rs` | MIDI controllers: keys, pedal and wheel, and linking knobs to settings |
| `src/mac.rs` | What a Mac needs: asking about unsaved changes before quitting, and drawing beside plugin windows |
| `src/files.rs` | Projects, reading and writing sound files |
| `src/midi.rs` | MIDI files |
| `src/stretch.rs` | Fitting recordings to the tempo, and slicing them |
| `src/super_sampler.rs`, `src/dsp/super_sampler.rs` | The Sampler: its settings, and its sound |
| `src/super_samplers.rs`, `src/super_samplers.json` | Its ready-made sounds and scratching movements |
| `src/recordings.rs`, `src/editing.rs` | Spreading recordings over the keys, cutting them and finding their beats; the editor |
| `src/banks.rs` | Reading SoundFonts and SFZ instruments |
| `src/made.rs` | The recordings the app makes by itself |
| `src/sampling.rs` | What is in a recording, and making samples of the song's own sounds |
| `src/listen.rs` | Measuring a mix |
| `src/sections.rs` | Song sections, and moving the music along with them |
| `src/tracks.rs` | A track's name, icon, color and place |
| `src/tools.rs` | The edits an AI assistant can make |
| `src/styles.rs`, `src/styles.json` | How styles of music are made, and the first version of a song |
| `src/skills.rs`, `src/skills/` | The skills an AI assistant reads, and the knobs a song type or a word turns |
| `src/genres.json` | Song types and words, as data. A new one needs no code; the tests check every knob |
| `src/mcp.rs` | The MCP server and its link to the open app |
| `src/ui/` | The window. `panels.rs`, `heads.rs` and `playlist.rs` are the main screen; `song.rs` what works by section; `sampler.rs` the sampler |
| `measure/` | Python that measured the real instruments. Not needed to build |

The one rule to keep: `Engine::process` runs on the audio thread and must never allocate, free, wait for a
lock or touch files. The UI edits its own `Project`, compiles it into an immutable `Song`, and sends that
over a lock-free ring. The engine sends the old one back so the UI thread frees it.
